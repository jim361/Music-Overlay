param([Parameter(Mandatory=$true)][string]$Path)

$ErrorActionPreference = 'Stop'
$file = Get-Item -LiteralPath $Path
$manifest = Join-Path $PSScriptRoot '..\native\Cargo.toml'
$version = (Select-String -LiteralPath $manifest -Pattern '^version\s*=\s*"([^"]+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
if (!$version -or $file.VersionInfo.ProductVersion -ne $version) {
    throw "EXE version mismatch. Expected $version, got $($file.VersionInfo.ProductVersion)."
}
$dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
if (!$dumpbin) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' |
            Select-Object -First 1
    }
}
if (!$dumpbin) { throw 'Install MSVC x64 build tools or run from the VS Developer PowerShell.' }
$headers = & $dumpbin /NOLOGO /HEADERS /DEPENDENTS $file.FullName
if ($LASTEXITCODE -ne 0 -or !($headers -match '^\s*8664\s') -or !($headers -match '^\s*kernel32\.dll\s*$')) {
    throw "Could not verify the x64 PE headers and dependencies of $file"
}
$runtime = $headers -match '^\s*(vcruntime|msvcp|msvcr|concrt)\d+[\w.]*\.dll\s*$'
if ($runtime) { throw "External Visual C++ runtime dependency found: $runtime" }
Write-Host "Verified version $version, x64 and static VC runtime: $($file.Name)"
