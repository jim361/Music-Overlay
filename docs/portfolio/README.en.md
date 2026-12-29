<p align="center">
  <img src="logo.svg" height="40" width="40" alt="Music Overlay" align="middle" />
  &nbsp; <a href="https://github.com/jim361"><strong>jim361</strong></a> &nbsp;·&nbsp; Personal project &nbsp;·&nbsp; Windows x64 &nbsp;·&nbsp; Rust + Win32
  &nbsp;&nbsp; <a href="../../README.md">한국어</a> &nbsp; / &nbsp; <strong>English</strong>
</p>

<h1 align="center"><img src="banner.png" width="100%" alt="Music Overlay" /></h1>

**See what’s playing without switching away from your game**

[Rust source](https://github.com/jim361/Music-Overlay/tree/develop/v0.7/native) · [User guide](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/README.en.md) · [Benchmarks](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/VALIDATION.md) · [Build log](https://github.com/jim361/Music-Overlay/actions/runs/52282249680)

> **In development** [v0.7.1](https://github.com/jim361/Music-Overlay/tree/develop/v0.7) · Rust + Win32　 **Public release** [v0.3.0](https://github.com/jim361/Music-Overlay/releases/tag/v0.3.0) · Python + PySide6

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

- **Media worker** — [Background lookup](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/media.rs) of track metadata and artwork through Windows media sessions (GSMTC), with only the latest result queued for the UI
- **Display logic** — [Game profiles](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/profiles.rs) and [playback state](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/playback.rs) determine the card’s appearance and time on screen
- **Output** — [Rendered frames](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/render.rs) displayed in a [layered Win32 window](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/shell.rs) over windowed and borderless games, without code injection

## Memory use before and after the Rust rewrite

- **Goal** — Reduce the memory footprint of an app that stays open throughout a game
- **Approach** — Rewrite the media worker and UI in Rust using native Windows APIs
- **Hidden-window result** — Median private working set down **92.4%**, from **37.04 MiB** in v0.3.0 to **2.80 MiB** in v0.5.0

![From v0.3.0 to v0.5.0, median private working set fell 92.4% from 37.04 to 2.80 MiB and total working set fell 72.1% from 79.23 to 22.11 MiB](memory.en.svg)

- **Private working set** — Physical memory used exclusively by the app. Total working set also includes shared pages
- **[Test setup](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/VALIDATION.md)** — One 21-second run per build on the same PC with a hidden window and live media sessions. Median of 17 samples from seconds 4 through 20
- **Scope** — Different launch modes (Qt offscreen and Rust `--probe`), tracks and session counts allowed to vary. In-game measurements still pending
- **[Separate v0.7.1 run](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-13.md)** — Eight minutes with the portable build hidden. Median private working set of **2.55 MiB** across 477 samples

## Engineering and verification

### Lost track details during bursts of media events

- **Reproduction** — Session list notifications every 100 ms repeatedly canceled a 250 ms lookup. Track details expired after about seven seconds
- **Fix** — Separate session rescans from track changes so unrelated notifications leave the current lookup in progress
- **[10-second simulation](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/tests/media_burst.rs)** — No completed lookups before the fix, **34 of 34 completed** on the [first run after the fix](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-10.md), with track details intact

### Leftover files after an in-place upgrade

- **Reproduction** — **221 Python support files totaling 156.4 MiB** left behind after upgrading from v0.3.0
- **[Installer change](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/packaging/installer.iss)** — Remove only support files matching the old package’s relative path, byte count and SHA-256
- **[Windows install tests](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-14.md)** — **Zero leftovers** on an unmodified installation. In a separate run, 219 files removed with the edited theme, locked icon, user settings and added files preserved

## Run locally

- **Prerequisites** — Windows x64, Git, PowerShell, Rust stable MSVC, Visual Studio C++ Build Tools and the Windows SDK
- **Demo mode** — Build the development branch and open settings with sample metadata

```powershell
git clone --branch develop/v0.7 https://github.com/jim361/Music-Overlay.git
Set-Location Music-Overlay
.\scripts\build_exe.ps1
.\dist\native\MusicSkinOverlay.exe --dummy --open-settings
```

- **Live playback** — Quit from the system tray, then launch `MusicSkinOverlay.exe` without arguments
- **Toggle visibility** — Press `Ctrl+Alt+O` or click the tray icon

[Build and test](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/RELEASE.md) · [Roadmap](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/ROADMAP.md) · [Manual checks (KO)](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-13-MANUAL.ko.md) · [MIT License](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/LICENSE)
