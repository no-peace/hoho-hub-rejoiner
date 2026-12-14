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
3. Enter either a numeric Place ID or a Roblox HTTPS share/private-server link. Do not enter both.
4. Optionally enter a Discord webhook URL.
5. Leave **Use root to force-stop Roblox** unchecked unless you intentionally want root recovery and the app has a verified root shell.
6. Tap **Save settings**.
7. Tap **Step 1 · Enable Accessibility**, find Hoho Rejoiner in Android settings, and enable its AccessibilityService.
8. Return to Hoho Rejoiner and confirm that Accessibility is enabled and the service is connected.
9. Review battery settings if Android repeatedly stops the service.
10. Tap **Start monitoring**. The control changes to **Stop monitoring** when monitoring is active.
11. Use **Step 3 · Test rejoin** to test the saved target.

Enabling Android Accessibility and enabling in-app monitoring are separate actions. Both are required for automatic UI monitoring.

## Detection and recovery behavior

The AccessibilityService:

- Observes window-state and window-content events for the configured Roblox package.
- Scans a bounded accessibility-tree snapshot for selected disconnect and error phrases.
- Requires repeated matching observations before recovery.
- Attempts to click visible controls labelled Reconnect, Retry, or Try Again.
- Requests the configured Roblox link if no supported reconnect control can be clicked.
- Applies a recovery cooldown to suppress repeated actions.

The service does not inspect arbitrary screen pixels or use OCR. It can only read text, descriptions, and controls exposed through Android Accessibility.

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
- Detection depends on Roblox exposing relevant text and clickable controls through Android Accessibility. Some game UI, rendered text, dialogs, and system-owned windows may not expose useful nodes.
- A successful reconnect click or accepted launch request does not prove that Roblox joined a server.
- Android OEM battery management and background execution behavior vary.
- The APK has not yet been built or tested across a physical-device matrix. Treat automatic recovery as best-effort, not guaranteed.

See the [main README](../README.md) and [runtime modes](../docs/MODES.md) for the overall project architecture.
