# Hoho Hub Rejoiner — Accessibility APK source

This directory contains a separate Android implementation based on `AccessibilityService`. It is **experimental source code**, not a verified or fully hardened alternative to Python / Termux.

The APK source was not changed or runtime-tested as part of the Python 0.6.0 work.

## Current implemented behaviour

The current source code:

1. Stores **one** configured Android package ID. It does not support the Python implementation's multiple-package list.
2. Listens for accessibility window-state and window-content events from that configured package.
3. Reads text and content descriptions exposed in the active accessibility tree.
4. Looks for a limited set of disconnect/error phrases, including connection-lost and Roblox error messages.
5. Requires repeated matching events before attempting recovery.
6. Tries to click a visible control labelled **Reconnect**, **Retry**, or **Try Again** (case-insensitive fallback tree scan).
7. If it cannot click one of those controls, attempts to open the configured Roblox link.
8. Applies a simple global cooldown and can send optional Discord webhook messages.

The current implementation does **not**:
- Detect a Roblox process that has died.
- Determine that a live Roblox process is frozen or stuck.
- Match a generic **Play** button.
- Offer a Start Monitoring button or a separate in-app monitoring toggle. Enabling the Android accessibility service is what allows it to receive events.
- Support multiple configured package IDs.

Accessibility coverage depends on what the Roblox app exposes through its accessibility tree. Some game UI, dialogs, or system-owned windows may not expose useful text or clickable nodes.

## Known limitations — read before use

This source has unresolved engineering and security issues identified in the project audit:

- Accessibility event handling currently performs tree traversal and recovery work on the service callback path. This should be moved to a bounded background worker with cancellation and duplicate-job protection.
- The root helper constructs a shell command using the configured package name without adequate validation. Do not enable root recovery with untrusted or malformed package configuration.
- Root/process operations do not have robust timeouts.
- Webhook configuration is stored in ordinary app preferences; backup/privacy hardening remains outstanding.
- Android notification permission and foreground-service behaviour need validation across supported Android versions.
- The APK has not been runtime-tested across physical devices, Android versions, or Roblox experiences.

Use the APK as an experimental source build only. Do not treat its current behaviour as guaranteed.

## Build in Android Studio

1. Open the `android/` directory in Android Studio.
2. Allow Android Studio to sync the Gradle project and download the required Gradle version/dependencies.
3. Select **Build → Build Bundle(s) / APK(s) → Build APK(s)**.
4. Android Studio will show the generated APK location when the build completes.

Minimum SDK: 24 · Target SDK: 34 · Java/Kotlin target: 17

**There is no Gradle wrapper checked into this repository.** Therefore, `./gradlew assembleDebug` will not work from a fresh checkout unless you add a wrapper yourself. Use Android Studio's Gradle integration for the documented build path.

## First setup on the device

1. Install the APK built from this source.
2. Open **Hoho Rejoiner**.
3. Enter the Android package ID for the Roblox app installed on the device.
4. Enter either a Place ID or a Roblox private-server/share link.
5. Optionally configure a Discord webhook.
6. Uncheck **Use Root** before saving unless you have reviewed and corrected the unsafe root command handling described above.
7. Save the configuration.
8. Open Android Accessibility settings and enable **Hoho Rejoiner**.
9. Consider setting the app's battery usage to unrestricted if Android is stopping its service.

The current source defaults **Use Root** to enabled on a fresh configuration. Uncheck it unless the root helper has been fixed and reviewed. The app screen also has a **Test Rejoin** action. It sends a launch request immediately; it does not verify that Roblox joined a server.

## Privacy

- Accessibility text is read locally by the service.
- If configured, webhook messages are sent to the Discord webhook URL you provide.
- The webhook URL is stored in ordinary app preferences in the current source. Do not treat it as encrypted or protected from device backup.
