# Only run on a disposable GitHub-hosted Windows runner, never on a developer PC.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:QA_RUNNER -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_EVENT_NAME -ne 'push' -or
    $env:GITHUB_REF -ne 'refs/heads/develop/v0.8' -or $env:GITHUB_SHA -notmatch '^[0-9a-f]{40}$' -or
    $env:VERSION -ne "dev-$env:GITHUB_SHA") {
    throw 'Requires the development branch hosted Windows job.'
}
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$setup = Get-Item -LiteralPath "$root\artifacts\MusicOverlaySetup-$env:VERSION-win-x64.exe"
$original = Get-FileHash -LiteralPath "$root\dist\native\MusicSkinOverlay.exe"
$licenseHash = (Get-FileHash -LiteralPath "$root\LICENSE").Hash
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
function Test-OverlayRemoval([switch]$KeepFiles) {
    Invoke-OverlayProcess (Join-Path $target 'unins000.exe') $silent
    for ($attempt = 0; $attempt -lt 30 -and (Test-Path -LiteralPath "$target\unins000.exe"); $attempt++) {
        Start-Sleep -Milliseconds 500
    }
    if ((Test-Path -LiteralPath $reg) -or (Test-Path -LiteralPath $app) -or
        (Test-Path -LiteralPath "$target\unins000.exe") -or (Test-Path -LiteralPath "$target\unins000.dat")) {
        throw 'Uninstall incomplete'
    }
    if (!$KeepFiles -and (Test-Path -LiteralPath $target) -and (Get-ChildItem -LiteralPath $target -Force)) {
        throw 'Unexpected files after uninstall'
    }
}

function Assert-PreservedFiles([hashtable]$Expected) {
    foreach ($path in $Expected.Keys) {
        if ((Get-FileHash -LiteralPath $path).Hash -ne $Expected[$path]) {
            throw "Unexpected change to test file: $path"
        }
    }
}

$license = Join-Path $target 'LICENSE'
Invoke-OverlayProcess $setup.FullName $install
Test-InstalledOverlay
Assert-PreservedFiles @{ $license = $licenseHash }
Invoke-OverlayProcess $setup.FullName $silent
Assert-PreservedFiles @{ $license = $licenseHash }
Test-OverlayRemoval
Write-Host 'New install, installed EXE probe, repair and removal of original LICENSE passed'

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
if ($oldFiles.Count -ne 221 -or ($oldFiles | Measure-Object Length -Sum).Sum -ne 164001937) {
    throw 'Unexpected v0.3.0 inventory'
}
$internal = Join-Path $target '_internal'
$samples = New-Item -ItemType Directory -Path (Join-Path $work.FullName 'samples')
foreach ($file in 'base_library.zip', 'python312.dll', 'assets\app_icon.svg') {
    Copy-Item -LiteralPath "$internal\$file" -Destination $samples.FullName
}
$profileDir = New-Item -ItemType Directory -Path (Join-Path $env:LOCALAPPDATA 'Music Skin Overlay')
$legacy = Join-Path $profileDir.FullName 'settings.json'
Copy-Item -LiteralPath "$root\native\tests\fixtures\v0.3.0-settings.json" -Destination $legacy
$before = (Get-FileHash -LiteralPath $legacy).Hash
$native = Join-Path $profileDir.FullName 'native.json'
Copy-Item -LiteralPath "$root\native\tests\fixtures\v0.7.1-native.json" -Destination $native
$keep = @{}
$keep[$native] = (Get-FileHash -LiteralPath $native).Hash
$keep[$legacy] = $before
# No /DIR on upgrade. The setup must find the previous AppId and directory.
Invoke-OverlayProcess $setup.FullName $silent
Test-InstalledOverlay
Invoke-OverlayProcess $app @('--dummy', '--exit-after', '2')
Assert-PreservedFiles $keep
$left = @($oldFiles | Where-Object { Test-Path -LiteralPath $_.FullName })
$bytes = ($left | Measure-Object -Property Length -Sum).Sum
Write-Host "Legacy files after upgrade: $($left.Count) of $($oldFiles.Count), $([long]$bytes) bytes"
if ($left.Count -or (Test-Path -LiteralPath $internal)) {
    throw "Clean upgrade left legacy files or directories. First files: $($left.Name | Select-Object -First 4)"
}
$env:MUSIC_OVERLAY_EXE = $app
cargo test --locked --manifest-path "$root\native\Cargo.toml" --test lifecycle packaged_v030 -- --ignored --test-threads=1
if ($LASTEXITCODE) { throw 'Migration test failed' }
Test-OverlayRemoval
Assert-PreservedFiles $keep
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
Write-Host 'Remove v0.3.0 first and install current build: original settings retained, zero legacy files'

# Modify a shipped theme without changing its length. Include new files whose
# names or contents resemble shipped ones, and an exclusively opened original.
Invoke-OverlayProcess $old $install
$edited = Join-Path $internal 'themes\default.json'
$themeBytes = [IO.File]::ReadAllBytes($edited)
$space = [Array]::IndexOf($themeBytes, [byte]32)
if ($space -lt 0) { throw 'Missing fixture whitespace' }
$themeBytes[$space] = 9
[IO.File]::WriteAllBytes($edited, $themeBytes)
$copy = Join-Path $internal 'themes\내 테마.json'
Copy-Item -LiteralPath "$internal\themes\minimal.json" -Destination $copy
$local = Join-Path $target 'settings.local.json'
Set-Content -LiteralPath $local -Value '{"custom":"local"}'
Set-Content -LiteralPath $license -Value 'Owner notes'
$extra = Join-Path $internal 'user data\app_icon.svg'
New-Item -ItemType Directory -Path (Split-Path -Parent $extra) | Out-Null
Copy-Item -LiteralPath "$samples\app_icon.svg" -Destination $extra
$locked = Join-Path $internal 'assets\app_icon.ico'
# Exercise a real manifest path while cleanup is active. Both the upgrade and
# the replacement uninstall log must leave the junction and its target alone.
$junction = Join-Path $internal 'PySide6\plugins\iconengines'
$external = Join-Path $work.FullName 'outside'
Move-Item -LiteralPath $junction -Destination $external
New-Item -ItemType Junction -Path $junction -Target $external | Out-Null
$outside = Join-Path $external 'qsvgicon.dll'
$linked = Join-Path $junction 'qsvgicon.dll'
foreach ($path in $edited, $copy, $local, $license, $extra, $locked, $outside, $linked) {
    $keep[$path] = (Get-FileHash -LiteralPath $path).Hash
}
$stream = [IO.File]::Open($locked, 'Open', 'Read', 'None')
try {
    Invoke-OverlayProcess $setup.FullName $silent
} finally {
    $stream.Dispose()
}
Test-InstalledOverlay
Assert-PreservedFiles $keep
$remaining = @($oldFiles | Where-Object { Test-Path -LiteralPath $_.FullName })
if ($remaining.Count -ne 3) { throw "Expected only the edited, locked and linked files, got $($remaining.Count)" }
Test-OverlayRemoval -KeepFiles
Assert-PreservedFiles $keep
if ((Get-Item -LiteralPath $junction).LinkType -ne 'Junction') { throw 'Lost legacy junction' }
Write-Host '218 unchanged files removed. Edited theme, locked file, junction, additions and both profiles preserved after upgrade and uninstall.'

# The real v0.3.0 hashes prove content, not ownership. A native reinstall
# must not claim the files that already existed before the first install.
$target = Join-Path $work.FullName 'second install'
$app = Join-Path $target 'MusicSkinOverlay.exe'
$internal = New-Item -ItemType Directory -Path (Join-Path $target '_internal') -Force
$license = Join-Path $target 'LICENSE'
Copy-Item -LiteralPath "$root\LICENSE" -Destination $license
$keep[$license] = $licenseHash
foreach ($name in 'python312.dll', 'base_library.zip') {
    $path = Join-Path $internal.FullName $name
    Copy-Item -LiteralPath "$samples\$name" -Destination $path
    $keep[$path] = (Get-FileHash -LiteralPath $path).Hash
}
Invoke-OverlayProcess $setup.FullName ($silent + ('/DIR="' + $target + '"'))
Test-InstalledOverlay
Assert-PreservedFiles $keep
Invoke-OverlayProcess $setup.FullName $silent
Test-InstalledOverlay
Assert-PreservedFiles $keep
Test-OverlayRemoval -KeepFiles
Assert-PreservedFiles $keep
Write-Host 'Pre-existing Python files and identical LICENSE preserved through install, repair and removal'

# Change one byte after a fresh install so a size-only uninstall check fails.
$target = Join-Path $work.FullName 'edited license'
$app = Join-Path $target 'MusicSkinOverlay.exe'
$license = Join-Path $target 'LICENSE'
Invoke-OverlayProcess $setup.FullName ($silent + ('/DIR="' + $target + '"'))
Test-InstalledOverlay
Assert-PreservedFiles @{ $license = $licenseHash }
$licenseBytes = [IO.File]::ReadAllBytes($license)
$licenseBytes[0] = $licenseBytes[0] -bxor 1
[IO.File]::WriteAllBytes($license, $licenseBytes)
$keep[$license] = (Get-FileHash -LiteralPath $license).Hash
Test-OverlayRemoval -KeepFiles
Assert-PreservedFiles $keep
Write-Host 'Same-size edit to installed LICENSE preserved on removal'

# Verify the actual native-to-native path independently of the Python migration.
$previous = Join-Path $work.FullName 'v0.7.1.exe'
Invoke-WebRequest -Uri 'https://github.com/jim361/Music-Overlay/releases/download/v0.7.1/MusicOverlaySetup-v0.7.1-win-x64.exe' -OutFile $previous
if ((Get-FileHash -LiteralPath $previous).Hash -ne '9b80e00a182445d75770b2f4fadede29d072bf20ec7fffcbfca895c5e514183c') {
    throw 'Unexpected v0.7.1 installer digest'
}
$target = Join-Path $work.FullName '기존 설치 v0.7.1'
$app = Join-Path $target 'MusicSkinOverlay.exe'
$license = Join-Path $target 'LICENSE'
Invoke-OverlayProcess $previous ($silent + ('/DIR="' + $target + '"'))
if ((Get-ItemPropertyValue -LiteralPath $reg -Name 'DisplayVersion') -ne 'v0.7.1' -or
    (Get-FileHash -LiteralPath $app).Hash -ne 'e642fb30310d4a1bf8344e93c2a16a8f900d6154654159015cdfa8420efcf106') {
    throw 'Unexpected v0.7.1 installation'
}
$env:MUSIC_OVERLAY_071_EXE = Join-Path $work.FullName 'previous-overlay.exe'
Copy-Item -LiteralPath $app -Destination $env:MUSIC_OVERLAY_071_EXE
$notes = Join-Path $target '사용자 메모.txt'
$userPreset = Join-Path $target 'profiles\my preset.json'
New-Item -ItemType Directory -Path (Split-Path -Parent $userPreset) | Out-Null
Set-Content -LiteralPath $notes -Value 'Preserve local files'
Copy-Item -LiteralPath $native -Destination $userPreset
$keep[$notes] = (Get-FileHash -LiteralPath $notes).Hash
$keep[$userPreset] = (Get-FileHash -LiteralPath $userPreset).Hash
Invoke-OverlayProcess $app @('--dummy', '--exit-after', '2')
Assert-PreservedFiles $keep
# No /DIR. Both upgrades and repairs must reuse the previous registered directory.
foreach ($step in 'upgrade', 'repair') {
    Invoke-OverlayProcess $setup.FullName $silent
    Test-InstalledOverlay
    Invoke-OverlayProcess $app @('--dummy', '--exit-after', '2')
    Assert-PreservedFiles $keep
    Assert-PreservedFiles @{ $license = $licenseHash }
    Write-Host "v0.7.1 $step passed with previous directory, both settings files and user additions intact"
}
$env:MUSIC_OVERLAY_EXE = $app
cargo test --locked --manifest-path "$root\native\Cargo.toml" --test lifecycle packaged_v071 -- --ignored --test-threads=1
if ($LASTEXITCODE) { throw 'Native v0.7.1 settings round trip failed' }
Test-OverlayRemoval -KeepFiles
if (Test-Path -LiteralPath $license) { throw 'Original v0.7.1 LICENSE left behind' }
Assert-PreservedFiles $keep
Invoke-OverlayProcess $setup.FullName ($silent + ('/DIR="' + $target + '"'))
Test-InstalledOverlay
Assert-PreservedFiles $keep
Test-OverlayRemoval -KeepFiles
Assert-PreservedFiles $keep
Write-Host 'v0.7.1 settings round trip, uninstall and reinstall passed. User files retained.'
