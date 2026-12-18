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

$exe = Join-Path $env:ProgramFiles 'Mogu\mogu.exe'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    (Test-Path -LiteralPath (Split-Path -Parent $exe))) {
    throw "MSI verification requires a clean GitHub runner"
}
# A previous version may have been installed to a custom directory.
Add-Type -Name Installer -Namespace Mogu -MemberDefinition @'
    [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
    public static extern uint MsiEnumRelatedProducts(string code, uint reserved, uint index,
        System.Text.StringBuilder product);
'@
[xml]$source = Get-Content -LiteralPath "$PSScriptRoot\Mogu.wxs" -Raw
$upgrade = ([Guid]$source.Wix.Product.UpgradeCode).ToString('B').ToUpperInvariant()
$product = [System.Text.StringBuilder]::new(39)
if ([Mogu.Installer]::MsiEnumRelatedProducts($upgrade, 0, 0, $product) -ne 259) {
    throw "Cannot confirm the absence of existing Mogu installations"
}
Invoke-MoguInstaller '/i'
try {
    Write-MoguProgress 'Checking installed version, architecture and icon'
    Test-MoguExecutable $exe
    Write-MoguProgress 'Resources verified. Launching installed Mogu twice'
    & $Python "$PSScriptRoot\..\tools\smoke.py" $exe
    if ($LASTEXITCODE -ne 0) { throw "Installed app failed smoke test ($LASTEXITCODE)" }
    Write-MoguProgress 'Both installed launches passed'
} finally {
    Invoke-MoguInstaller '/x'
}
if (Test-Path -LiteralPath $exe) { throw "Mogu still exists after removal" }
Write-MoguProgress 'Removal verified'
