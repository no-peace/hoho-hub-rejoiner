# Changelog

## Hoho Rejoiner v0.1.2 / Android APK v0.6.4 ï¿½ 2026-12-22
- Docs: Clarify MuMu Root ≠ Termux/Magisk su; Windows recovery uses ADB m force-stop only (verified on MuMu Android 15).

- Login-state classification: Share one `DISCONNECT_MARKERS` list between Windows UI hierarchy and OCR paths (adds missing codes 266/272/278/279/529/1026 on UI dumps).
- Monitor terminal-stop messaging: Platform-specific pause states and webhook titles (`paused (force-stop failed)` on Android/Termux vs MuMu VM wording on Windows).
- Windows OCR availability: Probe `OcrEngine::TryCreateFromUserProfileLanguages` once instead of always reporting OCR as available.
- Tests: Run pure monitor helper unit tests on all targets (no longer gated behind `cfg(windows)`).
- Docs: Sync ARCHITECTURE versions; clarify `HOHO_MUMU_CLI` points at `mumu-cli.exe` only.
- Version file: Keep `VERSION` aligned with Cargo.toml (`0.1.2`).

## Hoho Rejoiner v0.1.1 / Android APK v0.6.4 â€” 2026-12-22

- Windows installer hardening: Validate required GitHub release assets before reading their download URLs.
- Windows self-updater lifecycle: Keep staged update files available until the detached replacement helper completes; the helper owns cleanup.
- Android CLI terminal-state handling: Do not report a successful force-stop when the backend returns false; surface an explicit unconfirmed stop result.
- Android application reliability: Use a single daemon webhook executor, make webhook downloads cancellable, reject insecure redirected download URLs, and accept valid rule sets without optional click labels.
- Release distribution: Refresh Windows x64 and Android CLI binaries for ARM64, ARMv7, x86 and x86_64, plus the release-signed Android APK v0.6.4.

All notable changes to Hoho Rejoiner are documented here.

## Android APK [0.6.3] â€” 2026-12-22

- **Full Force-Stop + Fresh Relaunch on Disconnect (`AppResetHelper.kt`, `RejoinAccessibilityService.kt`, `RejoinEngine.kt`):** Completely removed flaky in-game **Reconnect** button tapping. On confirmed disconnect (via OCR or native dialog), Hoho Rejoiner now force-stops Roblox cleanly (via root `am force-stop` when root mode is enabled, or automated Android **App Info â†’ Force stop â†’ OK** on non-root devices, never opening Storage or touching app data/login), exits Settings, and launches your saved experience fresh with `FLAG_ACTIVITY_NEW_TASK | FLAG_ACTIVITY_CLEAR_TASK`. Includes a fast Home + fresh-task fallback if an OEM Settings screen differs and aborts immediately if monitoring is stopped.
- **Accurate, Shared Activity Logging (`EventLogStore.kt`, `StatusOverlayManager.kt`, `MainActivity.kt`):** Replaced the separate HUD and `MainActivity` logs with a single thread-safe `EventLogStore` ring buffer (last 60 timestamped events) subscribed to by both the Floating Status HUD (latest 4 events, OCR-safe wording) and `MainActivity` (live scrollable log). Routine loop heartbeats now update only the HUD's top status badge/dot so real disconnect, force-stop, and relaunch entries are never overwritten.
- **Cold-Start Double-Launch Protection (`RejoinAccessibilityService.kt`, `RejoinEngine.kt`):** Added a 15-second cold-launch grace window before declaring an unappeared Roblox window "closed," preventing **Fast** mode from firing a duplicate launch while Roblox is still opening while keeping real crash relaunches instant.

## Android APK [0.6.2] â€” 2026-12-22

- **In-app update progress bar & live download readout (`activity_main.xml`, `GitHubUpdater.kt`, `MainActivity.kt`):** Shows an indeterminate horizontal progress bar while checking GitHub release metadata, verifying SHA-256, and preparing installation; switches to a determinate percentage bar with live MB progress (e.g., `Downloading v0.6.2â€¦ 18.4 / 43.4 MB (42%)`) during APK downloads; hides automatically when idle.
- **Instant cache-free update checks (`GitHubUpdater.kt`):** Disables Android HTTP caching (`useCaches = false`, `Cache-Control: no-cache, no-store, max-age=0`) and appends a cache-busting query parameter on manual **Check & install update now** taps so newly published releases are detected immediately instead of waiting on `raw.githubusercontent.com`'s 5-minute CDN cache.

## Android APK [0.6.1] â€” 2026-12-21

- **Draggable, minimizable Floating Status HUD (`StatusOverlayManager.kt`):** Lightweight native-View overlay (`TYPE_APPLICATION_OVERLAY` with `TYPE_ACCESSIBILITY_OVERLAY` fallback, ~1â€“2 MB RAM) displaying live status (`Running`, `Floating`, `Working`, `Waiting`), the last 4 timestamped events, a **Minimize (`â€”`)** pill toggle, and a one-tap **Stop (`â– `)** button.
- **Clean notification lifecycle (`RejoinAccessibilityService.kt`, `MonitorActionReceiver.kt`):** Starts the foreground notification (with a built-in **Stop monitoring** action) **only** while monitoring is enabled and removes both the notification and HUD immediately on Stop (`stopForeground(STOP_FOREGROUND_REMOVE)`).
- **Fast crash relaunch & Android 10â€“15 BAL reliability:** Declared `SYSTEM_ALERT_WINDOW` with a new **Step 3 Â· Allow Display Over Other Apps** button in `MainActivity`, added event-driven wake-up when Roblox leaves the screen (2â€“5s Fast crash relaunch vs. ~50â€“60s in `v0.6.0`), and prevented back-stack reveal of `MainActivity` from pausing automatic crash recovery unless the user actively interacted with the app.
- **Floating-window Roblox support:** Detects floating/pop-up Roblox windows while the user continues using other apps, switches OCR to **window-scoped capture** (`AccessibilityService.takeScreenshotOfWindow` on Android 14+, bounds-cropped capture on Android 11â€“13) with screen-coordinate offset mapping for **Reconnect** taps, and preserves floating bounds via `ActivityOptions.setLaunchBounds()` on crash relaunches.
- **Build hygiene:** Trimmed trailing `\r` in `scripts/build-apk-wsl.sh` output arguments and auto-detected local `.hoho-rejoiner-signing/signing.env`.

## [0.1.0] â€” 2026-12-21

Initial public release: **Rust CLI `v0.1.0`** (Windows x64 + Android/Termux ARM64, ARMv7, x86, x86_64) and **Android APK `v0.6.0`**.

### Rust CLI (`v0.1.0`)
- **Multi-platform support:** Windows 10/11 x64 (MuMuPlayer + ADB), Rooted Android/Termux, and Non-Root Android/Termux (Android 11â€“15 Wireless Debugging via `rejoiner adb pair` / `rejoiner adb connect`).
- **Low-memory local OCR:** Native Windows OCR (`Windows.Media.Ocr`) on Windows and optional single-threaded `tesseract` (`OMP_THREAD_LIMIT=1`) with streaming box-averaged inverted PGM preprocessing on Android/Termux (root & non-root), with multi-display Android 15 support.
- **Disconnect, kick, and ban handling:** Classifies explicit Roblox disconnect modals (Error Codes 266, 272, 277, 278, 279, 529, 1026), network errors, kicks (Error 268), and experience bans (Error 267/600); on Windows + MuMu, bans and 3 kicks within 10 minutes stop only the affected VM.
- **Speed presets & timing controls:** `rejoiner config speed <fast|balanced|conservative>` and interactive **Settings â†’ Speed** menu with configurable polling, OCR interval, confirmation count, cooldown, and loading timeout.
- **MuMuPlayer controller (Windows):** Automatic VM discovery, live ADB endpoint resolution from inventory, per-account VM assignment, multi-instance monitoring (`start --all`), ADB reconnect on transport errors, and read-only `rejoiner login status ACCOUNT`.
- **Profiles, diagnostics, updates & uninstall:** Guided setup (`rejoiner setup`), public Place ID/URL + private/share link + access-code profiles, `rejoiner doctor`, `rejoiner guide`, optional Discord webhooks, SHA-256 verified GitHub updates (`rejoiner update`, `install.sh`, `install-windows.ps1`), and built-in `rejoiner uninstall`.

### Android Accessibility APK (`v0.6.0`)
- **Standalone release-signed app:** Works on Android 7.0+ without Termux or root (optional `libsu` root force-stop disabled by default).
- **On-device ML Kit OCR:** Uses `AccessibilityService.takeScreenshot()` (Android 11+) with `<= 960px` downscaling, immediate buffer/bitmap recycling, and idle resource release to detect in-game Roblox disconnect modals and tap **Reconnect** before falling back to deeplink relaunch.
- **Immediate start & crash recovery:** Tapping **Start monitoring** saves/validates settings, wakes the service, and immediately launches Roblox into the configured Place ID or URL (automatically converting standard `/games/<placeId>` URLs to direct experience joins), with automatic Leave/Crash absence relaunch.
- **Speed & Timing presets:** Labeled **Fast**, **Balanced**, and **Low RAM** controls for OCR scan interval, crash check interval, rejoin cooldown, and confirmation checks.
- **Two-layer GitHub auto-updater:** Silent zero-APK live detection rules sync (`updates/rules.json`, v3) plus SHA-256 verified in-app APK upgrades via `PackageInstaller.Session`.

### Security & Privacy
- Manual Roblox sign-in only (no password/cookie collection or storage).
- On-device screenshot/OCR processing with immediate deletion and zeroized buffers; no uploads.
- Private links, access codes, Job IDs, and Discord webhooks redacted from listings, logs, and diagnostics.
- Argument-vector subprocess execution with bounded timeouts and output caps; SHA-256 verification on all installer and update downloads.

