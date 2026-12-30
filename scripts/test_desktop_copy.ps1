# Exercise the optional desktop copy in a disposable folder, never on the real desktop.
param([string]$Exe = (Join-Path $PSScriptRoot '..\dist\native\MusicSkinOverlay.exe'))
$ErrorActionPreference = 'Stop'
$dir = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("overlay-copy-" + [guid]::NewGuid()))
$dest = Join-Path $dir.FullName 'MusicSkinOverlay.exe'
$record = Join-Path $dir.FullName 'copy.sha256'
$copy = Join-Path $PSScriptRoot 'copy_desktop.ps1'
$params = @{ Exe = $Exe; Record = $record; Directory = $dir.FullName }
$expected = (Get-FileHash -LiteralPath $Exe).Hash
try {
    & $copy @params
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $expected) { throw 'Missing desktop copy' }
    $time = (Get-Item -LiteralPath $dest).LastWriteTimeUtc
    & $copy @params
    if ((Get-Item -LiteralPath $dest).LastWriteTimeUtc -ne $time) { throw 'Rewrote an unchanged EXE' }

    Set-Content -LiteralPath $dest -Value 'user file'
    $custom = (Get-FileHash -LiteralPath $dest).Hash
    try {
        & $copy @params
        throw 'Failed to protect a replaced EXE'
    } catch {
        if ($_.Exception.Message -notlike 'An unrelated or edited*') { throw }
    }
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $custom) { throw 'Edited EXE lost' }

    # Simulate an older managed build by recording its hash.
    Set-Content -LiteralPath $record -Value $custom -Encoding ascii
    & $copy @params
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $expected -or
        (Get-Content -LiteralPath $record) -ne $expected) { throw 'Desktop update failed' }
    Write-Host 'Desktop copy, unchanged build, unrelated file protection and managed replacement passed'
} finally {
    foreach ($file in $dest, $record) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file }
    }
    [IO.Directory]::Delete($dir.FullName)
}
