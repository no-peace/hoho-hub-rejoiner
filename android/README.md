# Hoho Rejoiner — Android APK

The Android APK provides graphical setup and best-effort recovery based on Android Accessibility. It supports any Roblox experience through a configurable Place ID or Roblox share/private-server link.

**Platform:** Android 7.0+ (API 24)  
**APK version:** 0.6.0  
**Package:** `com.hohohub.rejoiner`

## What is required

- Roblox for Android.
- Hoho Rejoiner APK, installed from a trusted release or built from this repository.

You do not need Termux, a terminal emulator, Android Studio, or root access to use a prebuilt APK.

## Optional capabilities

- **Root manager:** only if the device is already rooted and you want the optional force-stop operation. Root is disabled by default. Do not root a device solely for this app.
- **Discord webhook:** optional notifications. Treat the webhook URL as a secret.
- **Battery-unrestricted setting:** may help on devices with aggressive background process management.

Shizuku is not integrated. Installing it does not grant this app additional privileges.

## First-time setup

1. Install and open Hoho Rejoiner.
2. Enter the Android package identifier for the Roblox app installed on the device. The standard package is `com.roblox.client`.
3. Enter either a numeric Place ID or a Roblox HTTPS game URL / share / private-server link. Do not enter both. Standard public game URLs (`https://www.roblox.com/games/<placeId>/...`) are automatically converted to direct experience launch links.
4. Choose a **Speed & Timing** preset (**Fast**, **Balanced**, or **Low RAM**) or tune the labeled interval fields directly.
5. Optionally enter a Discord webhook URL.
6. Leave **Use root to force-stop Roblox** unchecked unless you intentionally want root recovery and the app has a verified root shell.
7. Tap **Save settings**.
8. Tap **Step 1 · Enable Accessibility**, find Hoho Rejoiner in Android settings, and enable its AccessibilityService. (On Android 13–15, if greyed out as a restricted setting, open **Settings → Apps → Hoho Rejoiner → 3-dot menu → Allow restricted settings** first.)
9. Return to Hoho Rejoiner and confirm that Accessibility is enabled and the service is connected.
10. Tap **Step 2 · Allow Unrestricted Battery** so Android does not pause monitoring.
11. Tap **Start monitoring**. The app immediately saves your settings, wakes the monitor, and launches Roblox into your target experience. (Use **Step 3 · Test rejoin** anytime to test a manual launch.)

Enabling Android Accessibility and enabling in-app monitoring are separate actions. Both are required for automatic monitoring.

## Detection, recovery, and updates

The AccessibilityService combines three lightweight layers:

- **Accessibility tree checks:** Scans bounded snapshots of native Android dialogs for disconnect/error phrases.
- **On-device screen OCR (Android 11+, no root required):** Uses `AccessibilityService.takeScreenshot()` (downscaled to `<= 960px` and recycled immediately to keep memory low) with bundled ML Kit Text Recognition to read in-game Roblox modals rendered inside native `SurfaceView`s (such as Error Code 277, 279, 268, 1026, or Kicked). On non-root devices, it taps the OCR-located **Reconnect** / **Retry** button first and falls back to a full deeplink relaunch.
- **Leave / Crash auto-relaunch:** When Roblox disappears from the screen for the configured number of checks (outside Android Settings or brief in-app editing grace), it automatically relaunches your saved experience.
- **GitHub auto-updater & zero-APK live rules:** Syncs `updates/rules.json` silently in the background to pick up new Roblox error text/button labels with no reinstall, and checks `updates/stable.json` for SHA-256 verified in-app APK updates via `PackageInstaller.Session`.

All screenshots and OCR text are processed strictly on-device in memory and immediately discarded; nothing is uploaded or saved to disk.

## Root access

Root is optional and disabled by default.

- RootBeer reports common device-level root indicators. This is heuristic and cannot prove that a device is rooted or unrooted.
- libsu separately checks whether this app has a usable root shell.
- Root availability is checked only after the user requests it.
- The force-stop option is enabled only when a usable root shell is available.
- Package identifiers are validated before being used in the force-stop command.
- Root shell acquisition and command execution run off the UI thread with bounded timeouts.

A failed check can mean the device is not rooted, root is hidden, or the root manager did not grant this app access. Normal monitoring and link launching do not require root.

## Discord notifications and privacy

Webhook delivery is optional. Only HTTPS Discord webhook URLs are accepted, redirects are disabled, and connection/read timeouts are bounded. Do not share the webhook URL.

Accessibility text is processed locally by the service. The app disables Android backup and cleartext traffic. Local application preferences are not an encrypted secret vault; protect access to the device, especially if it is rooted.

## Build from source

A prebuilt APK does not require Android Studio. To build this source:

1. Install Android Studio from https://developer.android.com/studio.
2. Open the repository's `android/` directory.
3. Use a JDK 17 toolchain (the Android Studio bundled JDK is suitable).
4. Allow Gradle sync to download the declared dependencies.
5. Select **Build → Build Bundle(s) / APK(s) → Build APK(s)**.
6. Install the generated APK on an Android device for testing.

The repository does not currently include a Gradle wrapper. Use Android Studio's Gradle integration unless a wrapper is added in a later change.

## Known limitations

- Only one Roblox package can be configured in the APK.
- On-device screen OCR requires Android 11+ (`AccessibilityService.takeScreenshot()`) or optional root mode on Android 7–10.
- A successful reconnect tap or accepted launch request does not prove that Roblox joined a server.
- Android OEM battery management and background execution behavior vary across vendors.
- Verified on Android 15 (root and non-root) for direct launch, crash auto-relaunch, and live disconnect OCR recovery; treat automatic recovery across other OEM skins as best-effort.

See the [main README](../README.md) and [runtime modes](../docs/MODES.md) for the overall project architecture.
