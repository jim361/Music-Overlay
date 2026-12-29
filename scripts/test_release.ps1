param([string]$Version)

$ErrorActionPreference = 'Stop'

# The two portable guides use inline Markdown links. Resolve local targets
# against ZIP entries, never against the more complete source checkout.
function Test-PortableGuide {
    param($Archive, $Entry, [string]$OtherGuide)

    $reader = [System.IO.StreamReader]::new($Entry.Open())
    try {
        $text = $reader.ReadToEnd()
    } finally {
        $reader.Dispose()
    }
    [string[]]$targets = foreach ($link in [regex]::Matches($text, '\]\(\s*(?<url><[^>]+>|[^\s)]*)')) {
        $url = $link.Groups['url'].Value.Trim('<', '>')
        if ($url -match '^https://' -or $url.StartsWith('#')) {
            $url
            continue
        }
        $target = ($url -split '[#?]', 2)[0]
        if (!$target -or !$Archive.GetEntry($target)) {
            throw "$($Entry.FullName) links to a missing ZIP entry: $url"
        }
        $target
    }
    if ($targets -cnotcontains $OtherGuide) {
        throw "Missing language link in $($Entry.FullName): $OtherGuide"
    }
    $notes = @($targets -cmatch '^https://github\.com/jim361/Music-Overlay/blob/[0-9a-f]{40}/docs/RELEASE\.md$')
    if ($notes.Count -ne 1) {
        throw "Expected a pinned GitHub build guide in $($Entry.FullName)"
    }
    return $notes[0]
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$app = Get-Item -LiteralPath (Join-Path $root 'dist\native\MusicSkinOverlay.exe')
& (Join-Path $root 'scripts\check_native.ps1') -Path $app.FullName
$product = $app.VersionInfo.ProductVersion
if (!$Version) { $Version = "v$product" }
if ($Version -ne "v$product" -and $Version -notmatch '^dev-[a-f0-9]+$') {
    throw "Invalid package version $Version"
}
$setup = Get-Item -LiteralPath (Join-Path $root "artifacts\MusicOverlaySetup-$Version-win-x64.exe")
# Inno Setup pads its fixed-width string resource with spaces.
if ($setup.VersionInfo.ProductVersion.TrimEnd() -ne $product) { throw 'Installer product version mismatch' }
$zip = Get-Item -LiteralPath (Join-Path $root "artifacts\MusicSkinOverlay-$Version-win-x64.zip")
$files = @($app.FullName, (Join-Path $root 'LICENSE'), (Join-Path $root 'README.ko.md'), (Join-Path $root 'README.en.md'))
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip.FullName)
try {
    if ($archive.Entries.Count -ne $files.Count) { throw 'Unexpected archive entries' }
    foreach ($path in $files) {
        $name = [System.IO.Path]::GetFileName($path)
        $entry = $archive.GetEntry($name)
        if (!$entry) { throw "Missing $name" }
        $stream = $entry.Open()
        try {
            $actual = (Get-FileHash -Algorithm SHA256 -InputStream $stream).Hash
        } finally {
            $stream.Dispose()
        }
        if ($actual -ne (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash) {
            throw "Archive content mismatch for $name"
        }
    }
    $koNotes = Test-PortableGuide $archive ($archive.GetEntry('README.ko.md')) 'README.en.md'
    $enNotes = Test-PortableGuide $archive ($archive.GetEntry('README.en.md')) 'README.ko.md'
    if ($koNotes -cne $enNotes) { throw 'Portable guides link to different build instructions' }
    Write-Host "Verified portable language links and shared build guide $koNotes"
} finally {
    $archive.Dispose()
}
Write-Host "Verified ZIP contents and installer product version $product"
Get-FileHash -Algorithm SHA256 -LiteralPath @($zip.FullName, $setup.FullName) | Format-Table -AutoSize
