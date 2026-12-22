param(
    [ValidateSet('build', 'verify')][string]$Action,
    [string]$Version,
    [string]$Msi,
    [string]$Binary,
    [string]$Python
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Test-MoguExecutable([string]$Path) {
    $file = Get-Item -LiteralPath $Path
    $info = $file.VersionInfo
    $numeric = $info.FileMajorPart, $info.FileMinorPart, $info.FileBuildPart, $info.FilePrivatePart -join '.'
    if ($info.FileVersion -ne $Version -or $info.ProductVersion -ne $Version -or
        $info.ProductName -ne 'Mogu' -or $numeric -ne "$Version.0") {
        throw "Invalid Mogu version resource in $Path"
    }
    $reader = [IO.BinaryReader]::new($file.OpenRead())
    try {
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "Expected an AMD64 PE file"
        }
    } finally {
        $reader.Dispose()
    }
    & $Python "$PSScriptRoot\windows_icon.py" $Path
    if ($LASTEXITCODE -ne 0) { throw "Mogu icon verification failed" }
}

if ($Action -eq 'build') {
    Test-MoguExecutable $Binary
    $bin = Join-Path $env:WIX 'bin'
    $candle = Join-Path $bin 'candle.exe'
    $light = Join-Path $bin 'light.exe'
    foreach ($tool in $candle, $light) {
        if ((Get-Item -LiteralPath $tool).VersionInfo.FileMajorPart -ne 3) {
            throw "Expected WiX 3 at $tool"
        }
    }
    & $candle -nologo -arch x64 "-dVersion=$Version" "-dBinary=$Binary" `
        "-dIcon=$PSScriptRoot\Mogu.ico" -out Mogu.wixobj "$PSScriptRoot\Mogu.wxs"
    if ($LASTEXITCODE -ne 0) { throw "candle failed ($LASTEXITCODE)" }
    & $light -nologo -spdb -out $Msi Mogu.wixobj
    if ($LASTEXITCODE -ne 0) { throw "light failed ($LASTEXITCODE)" }
    exit 0
}

function Write-MoguProgress([string]$Message) {
    Write-Host "$([DateTime]::UtcNow.ToString('o')) $Message"
}

function Invoke-MoguInstaller([string]$Operation) {
    Write-MoguProgress "Starting msiexec $Operation"
    # Wait for the installer client, without waiting on descendant services.
    $start = [System.Diagnostics.ProcessStartInfo]::new('msiexec.exe')
    foreach ($arg in $Operation, $Msi, '/qn', '/norestart') {
        $start.ArgumentList.Add($arg)
    }
    $process = [System.Diagnostics.Process]::Start($start)
    try {
        if (-not $process.WaitForExit(120000)) {
            throw "msiexec $Operation exceeded 120 seconds"
        }
        if ($process.ExitCode -ne 0) { throw "msiexec $Operation failed ($($process.ExitCode))" }
    } finally {
        $process.Dispose()
    }
    Write-MoguProgress "Finished msiexec $Operation"
}

function Test-MoguStartup([string]$Path) {
    foreach ($attempt in 1, 2) {
        $process = Start-Process -FilePath $Path -PassThru
        try {
            $timer = [System.Diagnostics.Stopwatch]::StartNew()
            while (-not $process.HasExited -and $process.MainWindowHandle -eq 0 -and
                   $timer.Elapsed.TotalSeconds -lt 25) {
                Start-Sleep -Milliseconds 100
                $process.Refresh()
            }
            Start-Sleep -Seconds 1
            $process.Refresh()
            if ($process.HasExited -or $process.MainWindowHandle -eq 0 -or
                $process.MainWindowTitle -ne 'Mogu' -or -not $process.CloseMainWindow()) {
                throw "Installed Mogu did not open its window or accept close"
            }
            if (-not $process.WaitForExit(15000) -or $process.ExitCode -ne 0) {
                throw "Installed Mogu did not exit normally"
            }
            Write-MoguProgress "Mogu normal launch $attempt showed a window and quit"
        } finally {
            if (-not $process.HasExited) {
                $process.Kill()
                $null = $process.WaitForExit(5000)
            }
            $process.Dispose()
        }
    }
}

$exe = Join-Path $env:ProgramFiles 'Mogu\mogu.exe'
$programs = [Environment]::GetFolderPath('CommonPrograms')
$shortcut = Join-Path $programs 'Mogu.lnk'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    (Test-Path -LiteralPath $shortcut) -or
    (Test-Path -LiteralPath (Split-Path -Parent $exe))) {
    throw "MSI verification requires a clean GitHub runner"
}
# A previous version may have been installed to a custom directory.
Add-Type -Name Installer -Namespace Mogu -MemberDefinition @'
    [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern uint MsiEnumRelatedProducts(string code, uint reserved, uint index,
        System.Text.StringBuilder product);

    [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern uint MsiOpenDatabase(string path, System.IntPtr mode, out uint database);
    [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    private static extern uint MsiDatabaseOpenView(uint database, string query, out uint view);
    [System.Runtime.InteropServices.DllImport("msi.dll")]
    private static extern uint MsiViewExecute(uint view, uint parameters);
    [System.Runtime.InteropServices.DllImport("msi.dll")]
    private static extern uint MsiViewFetch(uint view, out uint record);
    [System.Runtime.InteropServices.DllImport("msi.dll")]
    private static extern int MsiRecordGetInteger(uint record, uint field);
    [System.Runtime.InteropServices.DllImport("msi.dll")]
    private static extern uint MsiCloseHandle(uint handle);

    private static int Sequence(uint database, string action) {
        uint view, record;
        string query = "SELECT `Sequence` FROM `InstallExecuteSequence` WHERE `Action` = '" + action + "'";
        if (MsiDatabaseOpenView(database, query, out view) != 0)
            throw new System.InvalidOperationException("Cannot read InstallExecuteSequence.");
        try {
            if (MsiViewExecute(view, 0) != 0 || MsiViewFetch(view, out record) != 0)
                throw new System.InvalidOperationException("Missing MSI action " + action);
            try { return MsiRecordGetInteger(record, 1); }
            finally { MsiCloseHandle(record); }
        } finally { MsiCloseHandle(view); }
    }

    public static void CheckUpgradeSequence(string path) {
        uint database;
        // MSIDBOPEN_READONLY. Inspect the linked package without executing any action.
        if (MsiOpenDatabase(path, System.IntPtr.Zero, out database) != 0)
            throw new System.InvalidOperationException("Cannot open the MSI database.");
        try {
            int begin = Sequence(database, "InstallInitialize");
            int remove = Sequence(database, "RemoveExistingProducts");
            int install = Sequence(database, "InstallFiles");
            if (!(0 < begin && begin < remove && remove < install))
                throw new System.InvalidOperationException("Expected InstallInitialize < RemoveExistingProducts < InstallFiles.");
        } finally { MsiCloseHandle(database); }
    }
'@
[xml]$source = Get-Content -LiteralPath "$PSScriptRoot\Mogu.wxs" -Raw
$upgrade = ([Guid]$source.Wix.Product.UpgradeCode).ToString('B').ToUpperInvariant()
$product = [System.Text.StringBuilder]::new(39)
if ([Mogu.Installer]::MsiEnumRelatedProducts($upgrade, 0, 0, $product) -ne 259) {
    throw "Cannot confirm the absence of existing Mogu installations"
}
[Mogu.Installer]::CheckUpgradeSequence($Msi)
Write-MoguProgress 'Upgrade removal scheduled inside the MSI transaction'
Invoke-MoguInstaller '/i'
try {
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf) -or
        @(Get-ChildItem -LiteralPath (Split-Path -Parent $exe) -Force).Count -ne 1) {
        throw "Unexpected Start Menu shortcut or installation contents"
    }
    Write-MoguProgress 'Checking installed version, architecture and icon'
    Test-MoguExecutable $exe
    Write-MoguProgress 'Resources verified. Launching installed Mogu twice'
    & $Python "$PSScriptRoot\..\tools\smoke.py" $exe
    if ($LASTEXITCODE -ne 0) { throw "Installed app failed smoke test ($LASTEXITCODE)" }
    Write-MoguProgress 'Both installed launches passed'
    Test-MoguStartup $exe
} finally {
    Invoke-MoguInstaller '/x'
}
if ((Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $shortcut)) {
    throw "Mogu or its shortcut still exists after removal"
}
Write-MoguProgress 'Removal verified'
