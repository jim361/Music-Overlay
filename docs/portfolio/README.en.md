<p align="center">
  <img src="logo.svg" height="40" width="40" alt="Music Overlay" align="middle" />
  &nbsp; <a href="https://github.com/jim361"><strong>jim361</strong></a> &nbsp;·&nbsp; Personal project &nbsp;·&nbsp; Windows x64 &nbsp;·&nbsp; Rust + Win32
  &nbsp;&nbsp; <a href="../../README.md">한국어</a> &nbsp; / &nbsp; <strong>English</strong>
</p>

<h1 align="center"><img src="banner.png" width="100%" alt="Music Overlay" /></h1>

**See what’s playing without switching away from your game**

**v0.8.0 release candidate** · [What changed](../RELEASE-NOTES-v0.8.0.md#english) · [Game monitor settings](../../README.en.md#game-rules) · [Benchmarks (KO)](../STAGE-30.md) · [Development checklist (KO)](../TASKS-v0.8.md)

[Rust source](../../native) · [User guide](../../README.en.md) · [Benchmarks](../../docs/VALIDATION.md) · [Build log](https://github.com/jim361/Music-Overlay/actions/workflows/windows-build.yml)

> **[v0.7.1 release](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1)** · Windows x64　 [Download installer](https://github.com/jim361/Music-Overlay/releases/download/v0.7.1/MusicOverlaySetup-v0.7.1-win-x64.exe) · [Portable ZIP](https://github.com/jim361/Music-Overlay/releases/download/v0.7.1/MusicSkinOverlay-v0.7.1-win-x64.zip)

## Five seconds in a game, always on at your desk

| Rendered card | Preset behavior |
| --- | --- |
| <img src="gaming.png" width="336" alt="Outlined text and cover art on a transparent background" /> | **Gaming**<br>Top right for five seconds on each new track<br>Locked position and click-through input |
| <img src="desktop.png" width="336" alt="Full card with cover art, track details, time and progress" /> | **Desktop**<br>Always visible with full track details and a progress bar<br>Drag to reposition |
| <img src="minimal.png" width="336" alt="Compact card with cover art and title" /> | **Minimal**<br>Just the cover and title during playback<br>Hidden on pause |

*All three cards drawn by the app’s Rust renderer with fictional metadata for `DEMO TRACK 01` and original artwork*

- **Bright backgrounds** — Automatic black or white outlines based on each line’s text color, with adjustable thickness, shadow and alignment
- **Multiple players** — Pin a Spotify or browser session, with automatic selection restored when it closes
- **Per-game preferences** — Switch presets or hide the card while a game has focus, then restore the previous settings

<details>
<summary><strong>View Settings in v0.7.1</strong> · Seven pages, Korean and English, keyboard navigation</summary>

![General settings with media source, display mode, duration and startup controls](../images/settings.en.png)

[Settings behavior and tests (Korean)](../NATIVE_PANEL.md) · [Rust implementation](../../native/src/panel.rs)

</details>

## From media session to screen

![Windows media and the foreground app feed the display logic, then a renderer draws the card for a layered Win32 window](architecture.en.svg)

- **Media worker** — [Background lookup](../../native/src/media.rs) of track metadata and artwork through Windows media sessions (GSMTC), with only the latest result queued for the UI
- **Display logic** — [Game profiles](../../native/src/profiles.rs) and [playback state](../../native/src/playback.rs) determine the card’s appearance and time on screen
- **Output** — [Rendered frames](../../native/src/render.rs) displayed in a [layered Win32 window](../../native/src/shell.rs) over windowed and borderless games, without code injection

## Memory use before and after the Rust rewrite

- **Goal** — Reduce the memory footprint of an app that stays open throughout a game
- **Approach** — Rewrite the media worker and UI in Rust using native Windows APIs
- **Hidden-window result** — Median private working set down **92.4%**, from **37.04 MiB** in v0.3.0 to **2.80 MiB** in v0.5.0

![From v0.3.0 to v0.5.0, median private working set fell 92.4% from 37.04 to 2.80 MiB and total working set fell 72.1% from 79.23 to 22.11 MiB](memory.en.svg)

- **Private working set** — Physical memory used exclusively by the app. Total working set also includes shared pages
- **[Test setup](../../docs/VALIDATION.md)** — One 21-second run per build on the same PC with a hidden window and live media sessions. Median of 17 samples from seconds 4 through 20
- **Scope** — Different launch modes (Qt offscreen and Rust `--probe`), tracks and session counts allowed to vary. In-game measurements still pending
- **[Separate v0.7.1 run](../../docs/STAGE-13.md)** — Eight minutes with the portable build hidden. Median private working set of **2.55 MiB** across 477 samples

## Engineering and verification

### Lost track details during bursts of media events

- **Reproduction** — Session list notifications every 100 ms repeatedly canceled a 250 ms lookup. Track details expired after about seven seconds
- **Fix** — Separate session rescans from track changes so unrelated notifications leave the current lookup in progress
- **[10-second simulation](../../native/tests/media_burst.rs)** — No completed lookups before the fix, **34 of 34 completed** on the [first run after the fix](../../docs/STAGE-10.md), with track details intact

### Leftover files after an in-place upgrade

- **Reproduction** — **221 Python support files totaling 156.4 MiB** left behind after upgrading from v0.3.0
- **[Installer change](../../packaging/installer.iss)** — Only a direct upgrade of a registered v0.3.0 installation in the same folder removes support files matching the original path, size and SHA-256
- **[Windows install tests](../STAGE-21.md)** — **Zero leftovers** on an unmodified installation. A separate run removed 218 files and preserved the edited theme, locked icon, linked file, settings and user files

## Run locally

- **Prerequisites** — Windows x64, Git, PowerShell, Rust stable MSVC, Visual Studio C++ Build Tools and the Windows SDK
- **Demo mode** — Build the v0.8 development branch and open settings with sample metadata

```powershell
git clone --branch develop/v0.8 https://github.com/jim361/Music-Overlay.git
Set-Location Music-Overlay
.\scripts\build_exe.ps1
.\dist\native\MusicSkinOverlay.exe --dummy --open-settings
```

- **Live playback** — Quit from the system tray, then launch `MusicSkinOverlay.exe` without arguments
- **Toggle visibility** — Press `Ctrl+Alt+O` or click the tray icon

[Build and test](../../docs/RELEASE.md) · [Roadmap](../../docs/ROADMAP.md) · [Manual checks (KO)](../../docs/STAGE-13-MANUAL.ko.md) · [MIT License](../../LICENSE)
