# Read only the running overlay. No playback data, window titles or paths in the CSV.
param(
    [ValidateRange(5, 86400)][int]$Seconds = 14400,
    [ValidateRange(1, 300)][int]$Interval = 30,
    [ValidatePattern('^\d+\.\d+\.\d+$')][string]$ExpectedVersion,
    [string]$ExpectedExe,
    [switch]$Summarize
)
$ErrorActionPreference = 'Stop'
$apps = @(Get-Process -Name 'MusicSkinOverlay' -ErrorAction SilentlyContinue)
if ($apps.Count -ne 1) { throw 'Start exactly one MusicSkinOverlay.exe before measuring.' }
$app = $apps[0]
try {
    if (!$ExpectedVersion) {
        $manifest = Join-Path $PSScriptRoot '..\native\Cargo.toml'
        $ExpectedVersion = (Select-String -LiteralPath $manifest -Pattern '^version\s*=\s*"([^"]+)"' |
            Select-Object -First 1).Matches[0].Groups[1].Value
    }
    $actual = $app.MainModule.FileVersionInfo.ProductVersion
    if (!$ExpectedVersion -or $actual -ne $ExpectedVersion) {
        throw "Expected MusicSkinOverlay.exe v$ExpectedVersion, got v$actual."
    }
    # Several development builds can share a product version. Never record a path.
    $hash = (Get-FileHash -LiteralPath $app.MainModule.FileName -Algorithm SHA256).Hash
    if ($ExpectedExe -and $hash -ne (Get-FileHash -LiteralPath $ExpectedExe -Algorithm SHA256).Hash) {
        throw 'The running overlay differs from the requested build. No log started.'
    }
    $dir = Join-Path $PSScriptRoot '..\probe-output'
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    $file = Join-Path $dir ("overlay-v$actual-$($hash.Substring(0,12))-{0:yyyyMMdd-HHmmss-fff}.csv" -f (Get-Date))
    $csvOptions = @{}
    if ($PSVersionTable.PSVersion.Major -lt 6) { $csvOptions.NoTypeInformation = $true }
    Write-Host "Observing an existing process. Ctrl+C stops logging only. File: $file"
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $lastTime = $null
    $lastCpu = 0
    $next = 0
    while ($true) {
        # WaitForExit can time out just before a boundary. Sampling then would
        # schedule the same boundary twice, sometimes with identical CSV times.
        while ($watch.Elapsed.TotalSeconds -lt $next) {
            $delay = [int][math]::Ceiling(1000 * ($next - $watch.Elapsed.TotalSeconds))
            if ($delay -gt 0 -and $app.WaitForExit($delay)) { throw 'Overlay closed. Partial CSV saved.' }
        }
        $app.Refresh()
        if ($app.HasExited) { throw 'Overlay closed. Partial CSV saved.' }
        $elapsed = $watch.Elapsed.TotalSeconds
        $cpu = $app.TotalProcessorTime.TotalSeconds
        $pct = if ($null -ne $lastTime) {
            [math]::Round(100 * ($cpu - $lastCpu) / ($elapsed - $lastTime), 3)
        }
        [pscustomobject]@{
            elapsed_s = [math]::Round($elapsed, 2)
            working_set_mib = [math]::Round($app.WorkingSet64 / 1MB, 2)
            private_commit_mib = [math]::Round($app.PrivateMemorySize64 / 1MB, 2)
            handles = $app.HandleCount
            cpu_one_core_pct = $pct
        } | Export-Csv -LiteralPath $file -Encoding utf8 -Append @csvOptions
        if ($elapsed -ge $Seconds) { break }
        $lastTime = $elapsed
        $lastCpu = $cpu
        $next = [math]::Min([double]$Seconds, [math]::Floor($elapsed / $Interval + 1) * $Interval)
    }
} finally {
    $app.Dispose()
}
Write-Host 'Measurement complete. The overlay is still running.'
if ($Summarize) {
    & python -B (Join-Path $PSScriptRoot 'summarize_overlay.py') $file
    if ($LASTEXITCODE -ne 0) { throw 'Summary failed. The original CSV is still available.' }
}
