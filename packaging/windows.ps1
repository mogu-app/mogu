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
    # ExtractIconEx with a negative index selects the exact icon resource ID.
    Add-Type -Name Icons -Namespace Mogu -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("shell32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        public static extern uint ExtractIconEx(string path, int index, out IntPtr large, IntPtr small, uint count);
        [System.Runtime.InteropServices.DllImport("user32.dll")]
        public static extern bool DestroyIcon(IntPtr icon);
'@
    $icon = [IntPtr]::Zero
    if ([Mogu.Icons]::ExtractIconEx($Path, -1, [ref]$icon, [IntPtr]::Zero, 1) -ne 1 -or
        $icon -eq [IntPtr]::Zero) { throw "Missing executable icon 1" }
    [void][Mogu.Icons]::DestroyIcon($icon)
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

function Invoke-MoguInstaller([string]$Operation) {
    $process = Start-Process msiexec.exe -ArgumentList "$Operation `"$Msi`" /qn /norestart" -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "msiexec $Operation failed ($($process.ExitCode))" }
}

$exe = Join-Path $env:ProgramFiles 'Mogu\mogu.exe'
if ($env:GITHUB_ACTIONS -ne 'true' -or (Test-Path -LiteralPath $exe)) {
    throw "MSI verification requires a clean GitHub runner"
}
Invoke-MoguInstaller '/i'
try {
    Test-MoguExecutable $exe
    & $Python "$PSScriptRoot\..\tools\smoke.py" $exe
    if ($LASTEXITCODE -ne 0) { throw "Installed app failed smoke test ($LASTEXITCODE)" }
} finally {
    Invoke-MoguInstaller '/x'
}
if (Test-Path -LiteralPath $exe) { throw "Mogu still exists after removal" }
