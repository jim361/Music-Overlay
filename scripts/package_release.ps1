param(
    [string]$Version,
    [switch]$Build
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ($Build) { & (Join-Path $PSScriptRoot "build_exe.ps1") }
$exe = Get-Item -LiteralPath (Join-Path $root 'dist\native\MusicSkinOverlay.exe')
& (Join-Path $root 'scripts\check_native.ps1') -Path $exe.FullName
$nativeVersion = "v$($exe.VersionInfo.ProductVersion)"
if (!$Version) { $Version = $nativeVersion }
if ($Version -ne $nativeVersion -and $Version -notmatch '^dev-[a-f0-9]+$') {
    throw "Expected version $nativeVersion, got $Version"
}
$dir = Join-Path $root 'artifacts'
New-Item -ItemType Directory -Path $dir -Force | Out-Null
$zip = Join-Path $dir "MusicSkinOverlay-$Version-win-x64.zip"
$files = @($exe.FullName, (Join-Path $root "LICENSE"), (Join-Path $root "README.ko.md"), (Join-Path $root "README.en.md"))
Compress-Archive -LiteralPath $files -DestinationPath $zip -CompressionLevel Optimal -Force
Write-Host "Portable archive: $zip"
