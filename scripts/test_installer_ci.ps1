# Only run on a disposable GitHub-hosted Windows runner, never on a developer PC.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:QA_RUNNER -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REF -ne 'refs/heads/develop/v0.7' -or
    $env:VERSION -ne "dev-$env:GITHUB_SHA") {
    throw 'Requires the development branch hosted Windows job.'
}
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$setup = Get-Item -LiteralPath "$root\artifacts\MusicOverlaySetup-$env:VERSION-win-x64.exe"
$original = Get-FileHash -LiteralPath "$root\dist\native\MusicSkinOverlay.exe"
$work = New-Item -ItemType Directory -Path (Join-Path $env:RUNNER_TEMP ("overlay-" + [guid]::NewGuid()))
$target = Join-Path $work.FullName '테스트 Music Overlay'
$app = Join-Path $target 'MusicSkinOverlay.exe'
$reg = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{5F76C95B-502C-4D82-B76C-65D22E2E35A1}_is1'
if ((Test-Path -LiteralPath $reg) -or (Test-Path -LiteralPath $target)) { throw 'Nonempty test environment' }

function Invoke-OverlayProcess([string]$File, [string[]]$Options) {
    $process = Start-Process -WindowStyle Hidden -FilePath $File -ArgumentList $Options -PassThru
    if (!$process.WaitForExit(90000) -or $process.ExitCode -ne 0) { throw "Process failed: $File" }
}

$silent = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/NOCLOSEAPPLICATIONS', '/SP-')
$install = $silent + ('/DIR="' + $target + '"')
function Test-InstalledOverlay {
    if ((Get-FileHash -LiteralPath $app).Hash -ne $original.Hash) { throw 'Installed EXE differs' }
    if ((Get-ItemPropertyValue -LiteralPath $reg -Name 'InstallLocation').TrimEnd('\') -ne $target) {
        throw 'Unexpected install location'
    }
    if ((Get-ItemPropertyValue -LiteralPath $reg -Name 'DisplayVersion') -ne $env:VERSION) {
        throw 'Unexpected installed version'
    }
    Invoke-OverlayProcess $app @('--probe', '--dummy', '--exit-after', '2')
}
function Test-OverlayRemoval {
    Invoke-OverlayProcess (Join-Path $target 'unins000.exe') $silent
    for ($attempt = 0; $attempt -lt 30 -and (Test-Path -LiteralPath $target); $attempt++) {
        Start-Sleep -Milliseconds 500
    }
    if ((Test-Path -LiteralPath $reg) -or (Test-Path -LiteralPath $app)) { throw 'Uninstall incomplete' }
    if ((Test-Path -LiteralPath $target) -and (Get-ChildItem -LiteralPath $target -Force)) {
        throw 'Unexpected files after uninstall'
    }
}

Invoke-OverlayProcess $setup.FullName $install
Test-InstalledOverlay
Test-OverlayRemoval
Write-Host 'New install, installed EXE probe and removal passed'

# Pin the project's own published v0.3.0 installer and verify it before execution.
$old = Join-Path $work.FullName 'legacy.exe'
Invoke-WebRequest -Uri 'https://github.com/jim361/Music-Overlay/releases/download/v0.3.0/MusicOverlaySetup-v0.3.0-win-x64.exe' -OutFile $old
if ((Get-FileHash -LiteralPath $old).Hash -ne '25d62a7f1b1e0cdc5fb00f1907ff75189818007a24818b2991251d989e17f2cf') {
    throw 'Unexpected v0.3.0 installer digest'
}
Invoke-OverlayProcess $old $install
if (!(Test-Path -LiteralPath $app) -or !(Test-Path -LiteralPath $reg)) { throw 'Missing old installation' }
$oldFiles = @(Get-ChildItem -LiteralPath $target -Recurse -File | Where-Object {
    $_.Name -notlike 'unins*' -and $_.FullName -ne $app -and $_.FullName -ne (Join-Path $target 'LICENSE')
})
if (!$oldFiles.Count) { throw 'Expected Python support files' }
$profileDir = New-Item -ItemType Directory -Path (Join-Path $env:LOCALAPPDATA 'Music Skin Overlay')
$legacy = Join-Path $profileDir.FullName 'settings.json'
Copy-Item -LiteralPath "$root\native\tests\fixtures\v0.3.0-settings.json" -Destination $legacy
$before = (Get-FileHash -LiteralPath $legacy).Hash
# No /DIR on upgrade. The setup must find the previous AppId and directory.
Invoke-OverlayProcess $setup.FullName $silent
Test-InstalledOverlay
if ((Get-FileHash -LiteralPath $legacy).Hash -ne $before) { throw 'Upgrade changed settings' }
$left = @($oldFiles | Where-Object { Test-Path -LiteralPath $_.FullName })
$bytes = ($left | Measure-Object -Property Length -Sum).Sum
Write-Host "Legacy files after upgrade: $($left.Count) of $($oldFiles.Count), $([long]$bytes) bytes"
if ($left.Count) {
    Write-Host "::warning title=Old files remain after in-place upgrade::$($left.Count) support files ($([long]$bytes) bytes) remain from v0.3.0."
}
$env:MUSIC_OVERLAY_EXE = $app
cargo test --locked --manifest-path "$root\native\Cargo.toml" --test lifecycle packaged_v030 -- --ignored --test-threads=1
if ($LASTEXITCODE) { throw 'Migration test failed' }
Test-OverlayRemoval
if ((Get-FileHash -LiteralPath $legacy).Hash -ne $before) { throw 'Uninstall changed settings' }
Write-Host 'Upgrade, path reuse, installed EXE, settings migration and removal passed'

# Test the alternative upgrade sequence in the same disposable profile.
Invoke-OverlayProcess $old $install
if (!(Test-Path -LiteralPath $app) -or !(Test-Path -LiteralPath $reg)) { throw 'Old install missing' }
Test-OverlayRemoval
if ((Get-FileHash -LiteralPath $legacy).Hash -ne $before) { throw 'Legacy removal changed settings' }
Invoke-OverlayProcess $setup.FullName $install
Test-InstalledOverlay
if ($oldFiles | Where-Object { Test-Path -LiteralPath $_.FullName }) { throw 'Legacy files in fresh install' }
if ((Get-FileHash -LiteralPath $legacy).Hash -ne $before) { throw 'Reinstall changed settings' }
Test-OverlayRemoval
Write-Host 'Remove v0.3.0 first and install v0.7.1: original settings retained, zero legacy files'
