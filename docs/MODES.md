# Runtime modes and platform support

HoHo Rejoiner targets Android devices. The Android APK and Rust Termux CLI are separate products.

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

The Rust CLI replaces the legacy Python Termux script.

### Commands and shell

- The binary is installed to `$PREFIX/bin/rejoiner`, so `rejoiner start` works from any directory. No `./` prefix or mandatory alias is required.
- Setup asks whether the user wants optional shell completions/shortcuts. Shell startup files are never edited without consent.
- `rejoiner start` runs in the foreground with a live status dashboard by default.
- Ctrl+C is the normal stop method.
- `rejoiner stop` also works from a second Termux session through a private local control channel; the dashboard explains how to use it.
- `rejoiner status` shows current and last-known state, including stop instructions.
- `rejoiner doctor` checks Termux/device setup and automatically saves a timestamped redacted report.

### Device checks and optional apps

Doctor checks Termux version/environment, package manager health, Android release/API, ABI, required commands, storage paths, package visibility, root capability, Roblox installation, and available background/wake-lock support. It does not silently install packages or change Android settings.

Termux:API is optional and requires both its Android add-on app and the `termux-api` package inside Termux. Termux:Boot is optional and only relevant to start-after-reboot behavior. Neither is required for foreground monitoring.

### Detection and recovery

- Process detection reports whether Roblox is running; it does not prove that Roblox is connected to an experience.
- Detecting a disconnect/kick screen while the process remains alive requires an optional Android AccessibilityService bridge, or another separately verified UI capture mechanism. A Rust CLI alone cannot call Android AccessibilityService APIs.
- UIAutomator hierarchy dumps are ADB-oriented and must not be assumed to work for an ordinary Termux app UID.
- Screenshot/OCR requires an explicitly consented companion capture implementation or verified privileged access; it is not enabled by default.
- Recovery is configurable per Roblox package and detected state. Root force-stop is optional; non-root mode must not pretend it can force-stop Roblox.
- Anti-AFK is not part of the Rust product.
- The user-visible Launches counter increments only after a confirmed cold start: Roblox was absent before Rejoiner initiated the launch and a new process was observed afterwards. Accepted launch requests and cold starts are separate metrics.

### Background constraints

Foreground operation is the default. Android may kill Termux due to process limits or OEM battery management. Wake locks and battery guidance can improve reliability but cannot guarantee uninterrupted operation.

## 3. Documentation

See [Rust rewrite specification](RUST-TERMUX-REWRITE.md), [screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md), [main README](../README.md), and [Android setup](../android/README.md).
