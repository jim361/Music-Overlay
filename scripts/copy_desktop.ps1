# Refresh only the copy installed by this checkout. The record contains no paths.
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Record,
    [Parameter(Mandatory)][string]$Directory
)
$ErrorActionPreference = 'Stop'
$source = Get-Item -LiteralPath $Exe
if ($source.VersionInfo.ProductName -ne 'Music Overlay') { throw 'Expected the Music Overlay executable.' }
$destination = Join-Path $Directory 'MusicSkinOverlay.exe'
$hash = (Get-FileHash -LiteralPath $source.FullName).Hash
$previous = if (Test-Path -LiteralPath $Record -PathType Leaf) {
    (Get-Content -Raw -LiteralPath $Record).Trim()
}
$existing = if (Test-Path -LiteralPath $destination) {
    $item = Get-Item -Force -LiteralPath $destination
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Desktop destination is a directory or a link. Left untouched.'
    }
    (Get-FileHash -LiteralPath $destination).Hash
}
if ($existing -and $existing -ne $hash -and $existing -ne $previous) {
    throw 'An unrelated or edited MusicSkinOverlay.exe is on the desktop. Left untouched.'
}
if ($existing -ne $hash) {
    $temp = Join-Path $Directory ('.MusicOverlay-' + [guid]::NewGuid() + '.tmp')
    try {
        [IO.File]::Copy($source.FullName, $temp)
        if ((Get-FileHash -LiteralPath $temp).Hash -ne $hash) { throw 'Desktop staging copy differs.' }
        if ($existing) {
            # Replace atomically. Never truncate a file that might be in use.
            if ((Get-FileHash -LiteralPath $destination).Hash -ne $previous) { throw 'Desktop file changed during build.' }
            [IO.File]::Replace($temp, $destination, [NullString]::Value)
        } else {
            [IO.File]::Move($temp, $destination)
        }
    } finally {
        if (Test-Path -LiteralPath $temp -PathType Leaf) { Remove-Item -LiteralPath $temp }
    }
}
if ((Get-FileHash -LiteralPath $destination).Hash -ne $hash) { throw 'Desktop verification failed.' }
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Record) | Out-Null
Set-Content -LiteralPath $Record -Value $hash -Encoding ascii
Write-Host "Verified desktop executable: $destination"
