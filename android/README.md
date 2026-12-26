<p align="center">
  <img src="../assets/hoho_logo.png" alt="Hoho Hub Rejoiner Logo" width="112" />
</p>

# Hoho Rejoiner — Android APK

The Android APK provides graphical setup, an on-screen floating status HUD, and automatic recovery based on Android Accessibility + on-device OCR. It supports any Roblox experience through a configurable Place ID or Roblox game / share / private-server link.

**Platform:** Android 7.0+ (API 24; Android 11+ for non-root screen OCR)
**APK version:** `0.6.10`
**Package:** `com.hohohub.rejoiner`

## What is required

- Roblox for Android (`com.roblox.client` or a cloned Roblox package).
- Hoho Rejoiner APK, installed from GitHub Releases or built from this repository.

You do not need Termux, a terminal emulator, Android Studio, or root access to use a prebuilt APK.

## Optional capabilities

- **Display over other apps (`SYSTEM_ALERT_WINDOW` — strongly recommended):** Powers the draggable on-screen status HUD and satisfies Android 10–15 Background Activity Launch exemptions so crashed Roblox relaunches cleanly from the background.
- **Battery-unrestricted setting (recommended):** Prevents OEM power managers from pausing background monitoring.
- **Root manager (optional, disabled by default):** Only if your device is already rooted and you want optional root force-stop.
- **Discord webhook (optional):** Best-effort HTTPS notifications.

## First-time setup

1. Install and open **Hoho Rejoiner**.
2. Keep **Android package** as `com.roblox.client` (or enter your cloned Roblox package name).
3. Enter **either** a numeric **Place ID** or a Roblox HTTPS game URL / share / private-server link (not both). Standard public game URLs (`https://www.roblox.com/games/<placeId>/...`) are automatically converted to direct experience launch links.
4. Pick a **Speed & Timing** preset (**Fast**, **Balanced**, or **Low RAM**) or tune the labeled interval fields.
5. Under **RECOVERY & FLOATING HUD**, keep **Show on-screen status HUD** checked for live status logs, Minimize, and one-tap Stop (and optionally enable **Prefer launching Roblox in a floating window** on Freeform-capable devices).
6. Tap **Save settings**.
7. Tap **Step 1 · Enable Accessibility** and enable **Hoho Rejoiner**. (On Android 13–15, if greyed out as *"Restricted setting"*, open **Settings → Apps → Hoho Rejoiner → 3-dot menu (⋮) → Allow restricted settings** first.)
8. Tap **Step 2 · Allow Unrestricted Battery**.
9. Tap **Step 3 · Allow Display Over Other Apps** so the floating HUD and Android 10–15 background relaunches work reliably.
10. Tap **Start monitoring** — the app saves your settings, attaches the floating status HUD and active notification, and immediately opens Roblox into your target experience.

## Key Features (`v0.6.10`)

- **Hoho Hub Branding & Icons:** Adaptive and legacy launcher icons (rounded-square and round across `mdpi`–`xxxhdpi`), monochrome status-bar notification icon, in-app header logo, and branded Floating Status HUD + minimized pill.
- **Language-Agnostic OCR & Modal Center-Crop:** Recognizes Roblox error codes across locales (including sparse non-Latin `277)` footers) with word-boundary and timestamp guards, an **Enable disconnect-screen OCR** toggle (turn off for crash-only mode), and a **Scan center modal area only** option (enabled by default, cropping to the middle 70% × 60% to ignore corner chat and side HUDs).
- **Rolling Safety Limits:** Automatically stops monitoring and alerts via Discord webhook + activity log on an explicit experience ban (Error 267/600), 3 kicks within 10 minutes, or more than 5 automatic recoveries within 15 minutes.
- **Roblox Game Search & Place ID Verification:** Search Roblox experiences by name directly in the app (backed by Roblox's public API with an offline catalog fallback) and tap any result to auto-fill its Place ID, or verify a manually typed Place ID to confirm the experience name and live player count before saving.
- **Loading-Screen Stall Guard:** Automatically detects when Roblox stays stuck on a loading/joining screen past 90 seconds across consecutive OCR scans and performs a clean force-stop + fresh relaunch.

- **Full Force-Stop + Fresh Relaunch on Disconnect:** Detects in-game Roblox disconnect modals (Error Codes 266, 268, 272, 277, 278, 279, 529, 1026, network errors, and kicks) via on-device ML Kit OCR and Accessibility tree checks, then force-stops Roblox cleanly (via root `am force-stop` when root mode is enabled, or automated **App Info → Force stop → OK** on non-root devices — never opening Storage or touching app data/login) and relaunches your saved experience fresh.
- **Draggable, minimizable Floating Status HUD + Shared Event Log:** Pure native View overlay (`TYPE_APPLICATION_OVERLAY` with `TYPE_ACCESSIBILITY_OVERLAY` fallback, ~1–2 MB RAM) displaying the Hoho Hub logo, a colored status indicator (`Running` / `Floating` / `Working` / `Waiting`), the last 4 timestamped events synced with `MainActivity`'s activity log (routine heartbeats never overwrite real recovery events), a **Minimize (`—`)** button (collapses to a tiny draggable Hoho Hub logo pill), and a **Stop (`■`)** button.
- **Clean notification lifecycle:** The foreground notification (with a built-in **Stop monitoring** action) is shown **only** while monitoring is enabled and disappears immediately (`stopForeground(STOP_FOREGROUND_REMOVE)`) as soon as you stop monitoring from the app, HUD, or notification.
- **Fast event-driven crash relaunch:** Wakes the monitor loop immediately when Roblox leaves the screen instead of waiting out a full OCR scan interval, relaunching within seconds in **Fast** mode while pausing cleanly if you are actively editing Hoho Rejoiner or Android Settings (and honoring a 15-second cold-launch grace window so startup never double-launches).
- **Floating-window Roblox support:** If you put Roblox into a floating/pop-up window (Samsung Pop-up View, Xiaomi/HyperOS, OPPO/Realme/OnePlus, or Android Freeform) while using other apps:
  - Scans **only** Roblox's window (`AccessibilityService.takeScreenshotOfWindow` on Android 14+, bounds-cropped capture on Android 11–13) so other foreground apps and the status HUD are never scanned.
  - Remembers the floating rectangle and passes it via `ActivityOptions.setLaunchBounds()` when relaunching after a crash or disconnect.
- **Low-memory on-device OCR:** Screenshots are downscaled to `<= 960px`, processed strictly in memory, recycled immediately, and ML Kit is released whenever idle.
- **Two-layer GitHub auto-updater:** Silently syncs `updates/rules.json` for new disconnect messages with no reinstall, and checks GitHub Releases (cache-free with a live download progress bar) for SHA-256 verified in-app APK upgrades via `PackageInstaller.Session`.

## Root access & privacy

- Root is optional and disabled by default (`RootBeer` indicators + off-UI-thread `libsu` check). Normal monitoring, OCR, floating HUD, and relaunches work without root.
- All screenshots and OCR text stay strictly on-device in memory and are immediately discarded. Android cloud backup (`allowBackup="false"`) and cleartext traffic (`usesCleartextTraffic="false"`) are disabled.

## Build from source

Build locally with WSL (`bash scripts/build-apk-wsl.sh dist/apk`) or open `android/` in Android Studio (JDK 17, Android SDK 34). See [Releasing](../docs/RELEASING.md) for persistent release-signing setup.

See also: [Main README](../README.md), [Installation Guide](../docs/INSTALLATION.md), and [Troubleshooting](../docs/TROUBLESHOOTING.md).
