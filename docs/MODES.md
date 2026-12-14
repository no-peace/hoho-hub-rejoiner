# Runtime modes and platform support

Hoho Rejoiner targets Android devices. The Android APK and Rust Termux CLI are separate products.

## Platform support

| Platform | Android APK | Rust / Termux CLI |
|---|---|---|
| Android 7.0+ | Supported, best-effort | Target platform; exact capability depends on Termux/device |
| Android emulator / cloud phone | Device/image dependent | Device/image dependent |
| Windows / macOS / desktop Linux | Can build APK using Android Studio; cannot run APK natively | Not a supported runtime |
| ChromeOS | Android runtime support varies | Not validated |

## 1. Android APK

The APK provides Android-native UI and an AccessibilityService. It can inspect text and controls exposed by Roblox, subject to Android accessibility limitations.

Root is optional. RootBeer provides heuristic device-level indicators; libsu verifies whether the app has a granted root shell. Shizuku is not integrated.

The service cannot see every game-rendered surface, custom-rendered dialog, or system window. See [android/README.md](../android/README.md).

## 2. Rust / Termux CLI

### Commands and shell

- The binary is installed to `$PREFIX/bin/rejoiner`, so `rejoiner start` works from any directory. No `./` prefix or mandatory alias is required.
- The installer offers optional user-configurable shell aliases. It checks available commands and known startup-file aliases/functions, rejects detected conflicts, backs up edited files, and manages only its own marked block.
- `rejoiner start` runs in the foreground.
- Ctrl+C is the normal stop method.
- `rejoiner stop` also works from a second Termux session through a private local control channel.
- `rejoiner status` shows the latest saved state and warns that a snapshot may be stale.
- `rejoiner doctor` checks the current Termux/device environment and saves a timestamped JSON report.

### Device checks and optional apps

The current doctor checks Termux markers, Android build properties, device model, architecture, free storage, required command availability, and installed package identifiers containing Roblox. It does not request root approval or change Android settings. More detailed permission and background-execution checks remain planned.

Termux:API is optional and requires both its Android add-on app and the `termux-api` package inside Termux. Termux:Boot is optional and only relevant to start-after-reboot behavior. Neither is required for foreground monitoring.

### Detection and recovery

- Process detection reports whether the configured Android app is running; it does not prove that Roblox is connected to an experience.
- The current monitor can request a cold launch when the configured app process is absent. It does not detect a disconnect/kick screen while the process remains alive.
- Reliable disconnect/kick detection requires an optional Android AccessibilityService bridge or another separately verified UI capture mechanism. A Rust CLI alone cannot call Android AccessibilityService APIs.
- UIAutomator hierarchy dumps are ADB-oriented and must not be assumed to work for an ordinary Termux app UID.
- Screenshot/OCR requires an explicitly consented companion capture implementation or verified privileged access; it is not enabled by default.
- The Launches counter increments only after an accepted cold-launch request is followed by detection of the app process. Already-running apps and unconfirmed launches do not count.

### Background constraints

Foreground operation is the default. Android may kill Termux due to process limits or OEM battery management. Wake locks and battery guidance can improve reliability but cannot guarantee uninterrupted operation.

## 3. Documentation

See [Rust implementation specification](RUST-TERMUX-REWRITE.md), [screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md), [main README](../README.md), and [Android setup](../android/README.md).
