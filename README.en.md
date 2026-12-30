# Music Overlay v0.8.0 release candidate

These instructions cover the development branch. The public release is [v0.7.1](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1).

Music Overlay is a Windows x64 now-playing card for desktop work and borderless games. It reads Windows media sessions. Open your usual player to control playback. The native build needs no Python runtime, separate sign-in or browser extension.

[한국어](README.ko.md)

## First run

Run the downloaded installer or extract the portable ZIP and start `MusicSkinOverlay.exe`. You can move the native EXE on its own. The VC runtime is included. The executables are unsigned and Windows may display a warning. The older v0.3.0 portable build still requires its `_internal` directory.

Right-click the tray icon to see the current game rule, source and display status. Select **Show** after hiding the card manually. For a hidden game rule, turn off **Auto-switch for games**. If the card is waiting for a pinned session, choose **Pin session → Follow source**. Reopen the menu to update its status.

Start Spotify or play media in a browser. Right-click the card or tray icon to open Settings. Starting the app a second time opens Settings as well.

| Preset | What appears |
|---|---|
| Gaming | A five-second notification in the upper right with a transparent background, a white title and a 1.5 px black outline. Locked and click-through. |
| Desktop | A persistent card with artwork, title, artist, album, time and progress |
| Minimal | Cover and title while playing |

## Upgrading from v0.7.1 or v0.3.0

1. Quit the existing overlay from its tray menu. To keep a separate backup, copy the `%LOCALAPPDATA%\Music Skin Overlay` folder before testing.
2. Install over the previous installation or extract the portable ZIP to a new folder. Both editions share the same settings.
3. Existing v0.7.1 presets, game rules, positions and Ctrl+Alt+O remain available. The replay shortcut starts unassigned. Following the game monitor is optional for each rule.
4. Migration from v0.3.0 preserves `settings.json`. The installer cleans up unchanged legacy support files. Portable folders are left alone.

Saving your settings with an older release can discard the new shortcut and monitor preferences.

## Game rules

1. Open **Settings → Games** and turn on **Switch automatically for the active game**. It is off by default.
2. Choose the game's executable from **Running apps…** while playing. If the game is missing, use **Browse** or type a name such as `Game.exe`. Selecting a file only fills in its name.
3. Pick a built-in preset, a saved preset or **Hide overlay**.
4. Optionally enable **Use game monitor for corner positions**, then choose **Add / update → OK**.

Corners use the primary monitor by default. The game monitor option follows the screen containing most of the game window and keeps the same corner and margin. Moving the game leaves expired notifications hidden. The option is disabled for free positioning and hidden rules. Disconnecting a screen preserves saved free coordinates.

Only the file name is stored. Files with the same name in different folders share the rule. Switching to an unrelated app or closing the game restores the usual settings. Language and media source stay unchanged. Deleting a custom preset also deletes its rules.

While a rule is active, dragging and manual preset and position changes are locked. The hotkey cannot override a hide rule. Turn off **Auto-switch for games** in the tray to restore the usual settings and keep your rules.

## Choosing a session

In **Settings → Media**, set app priority and exclusions for Auto. Each list holds 32 distinct apps. Remove an entry before adding to a full list. If you paste too many entries, **OK** takes you to the list to correct it.

You can keep the selected session while paused. Use **Pin session** in the tray to follow a specific session. The dot marks the selected session and a check marks a pin. Choose **Follow source** to release it. Pins expire when the session or overlay closes. A temporary playback status error on the pinned session pauses updates until recovery. Browser tabs sharing a single Windows session cannot be selected separately.

Closing a pinned tab restores your source rules. The previous title and artwork clear while the next session loads. The tray can show **Waiting for track** during this interval. **Show current track again** becomes available again once the new track meets your notification settings.

## Controls

- Missed a track change? Right-click the tray and select **Show current track again**. This restarts the display timer (five seconds in Gaming) without silencing future notifications. Its shortcut starts unassigned. Choose one under **Settings → Shortcuts**.
- This command requires timed notifications and available track details. It respects manual and game hiding, hidden idle playback, unavailable pinned sessions and active settings previews.
- **Ctrl+Alt+O** by default or a tray click toggles the overlay. Explicitly hiding the card suppresses future notifications until you show it again.
- In **Settings → Shortcuts**, select at least two of Ctrl, Alt and Shift plus a letter, digit or F1–F11. Use **Clear** or **Default** per action, then **OK** to apply. A conflict keeps your previous keys active. Choose another combination or use the tray.
- Turn off both click-through and position lock in the tray menu and close Settings before dragging. Reset Position restores a visible corner.
- Choose Auto, Spotify, Chrome, Edge or the current Windows session. By default Auto prefers a playing Spotify session. Fixed browser choices prefer active playback. Sites sharing an app identity may be indistinguishable.
- The card uses the album cover or media thumbnail supplied by the player, even without an album title. Check **Settings → Layout → Album art** if missing. The record icon is a placeholder when no usable image is available.
- Use Refresh to reload metadata and artwork or Quit to stop the background app.

## Appearance

The yellow highlight in the sidebar marks the current page. With the sidebar focused, use ↑ or ↓ to change pages and Tab to reach the controls. If the window would exceed the desktop work area, Settings opens in a compact layout without the page heading. Windows high contrast uses standard system controls.

Under **Effects**, set the text outline to Off or choose 0.5–3 px in 0.5 px steps. The default is 1.5 px. Automatic mode picks black or white separately for each text color. Turn it off to pick one outline color or enter a `#RRGGBB` value.

Enable **Show shadow** to set a color, opacity (0–100%) and offset (1–6 px down and right). Shadows work independently of outlines. The overlay previews both effects before you save.

Settings previews your changes on the overlay, using sample text when no track is available. Under **General**, choose **Display mode → On track change** to enable **Show for** (1–60 seconds). You can hide the card while idle, select a corner and margin, or use free placement. Adjust the text width, opacity, font, text alignment, colors and visible elements. Try the automatic accent, scrolling titles or track transition. Leave only the cover checked for an artwork-only card.

Minimize Settings or switch to another app to resume saved game rules and the visibility hotkey. Return to Settings to preview your draft again. While Settings is open, changes to the source, preset, game switching and position in the tray stay locked. A manually hidden card stays hidden after you apply changes.

Save a named preset to reuse a layout. Built-in presets keep the language and source you just selected. Choosing a saved preset manually also restores its saved language and source. OK applies changes. If a write fails, the window keeps your draft. Check disk space and folder permissions, then choose OK again. Cancel, Escape and closing the window discard the preview. Saving, replacing or deleting a preset and toggling Windows startup take effect immediately.

Settings live in `%LOCALAPPDATA%\Music Skin Overlay\native.json`. The first run imports compatible values from the old `settings.json` without changing that file. Portable and installed copies share the same profile.

## Limits and development

Use windowed or borderless mode. Exclusive fullscreen may hide the overlay. If nothing appears, choose Desktop and Auto, then refresh. Your player must publish a Windows media session. YouTube Music web and PWA compatibility still need independent testing.

From the source repository, run `scripts\build_exe.ps1` and then `dist\native\MusicSkinOverlay.exe --dummy --open-settings` for a demo. See the [build and test notes on GitHub](https://github.com/jim361/Music-Overlay/blob/79511f73e329da15053390b3bb37940769f79588/docs/RELEASE.md).
