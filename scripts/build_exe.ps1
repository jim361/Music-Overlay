param([switch]$Offline)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
. (Join-Path $PSScriptRoot 'native-env.ps1')

Push-Location (Join-Path $root 'native')
try {
    $options = @('build', '--release', '--locked', '--bin', 'music-overlay')
    if ($Offline) { $options += '--offline' }
    & cargo @options
    if ($LASTEXITCODE -ne 0) { throw "Native build failed" }
    $dist = Join-Path $root 'dist\native'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $exe = Join-Path $dist 'MusicSkinOverlay.exe'
    Copy-Item -LiteralPath 'target\release\music-overlay.exe' -Destination $exe -Force
    Write-Host "Native build complete: $exe"
} finally {
    Pop-Location
}
