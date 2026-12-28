param([switch]$Offline, [switch]$CheckOnly)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
. (Join-Path $PSScriptRoot 'native-env.ps1')

$target = 'x86_64-pc-windows-msvc'
$oldFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
Push-Location (Join-Path $root 'native')
try {
    # Link the VC runtime into the portable app. Keep host build tools unchanged.
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "$oldFlags -C target-feature=+crt-static".Trim()
    $options = @('build', '--release', '--locked', '--bin', 'music-overlay',
                 '--target', $target, '--target-dir', 'target')
    if ($Offline) { $options += '--offline' }
    & cargo @options
    if ($LASTEXITCODE -ne 0) { throw "Native build failed" }
    $built = Join-Path $PWD "target\$target\release\music-overlay.exe"
    & (Join-Path $root 'scripts\check_native.ps1') -Path $built
    if ($CheckOnly) { return }
    $dist = Join-Path $root 'dist\native'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $exe = Join-Path $dist 'MusicSkinOverlay.exe'
    Copy-Item -LiteralPath $built -Destination $exe -Force
    Write-Host "Native build complete: $exe"
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $oldFlags
    Pop-Location
}
