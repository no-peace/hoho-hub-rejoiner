# Runtime modes and platform support

Hoho Hub Rejoiner currently targets **Android devices**. The two Android implementations have different capabilities and setup requirements.

## Platform support

| Platform | APK | Python/Termux |
|---|---|---|
| Android 7.0+ | Supported, best-effort | Supported in Termux |
| Android emulator / cloud phone | Device/image dependent | Device/image dependent |
| Windows | Can build APK using Android Studio; cannot run APK natively | Not a supported runtime |
| macOS | Can build APK using Android Studio; cannot run APK natively | Not a supported runtime |
| Desktop Linux | Can build APK using Android Studio; cannot run APK natively | Not a supported runtime |
| ChromeOS | Android runtime support varies by device | Not validated |

The Python implementation uses Android package/process commands (`pidof`, `ps`, `am`, and `getprop`). It is not a general-purpose Windows/macOS/Linux Roblox monitor. The current code deliberately refuses to start its monitor on unsupported desktop operating systems rather than reporting misleading capability results.

## 1. Android APK

Recommended when:
- You want a graphical setup instead of a terminal wizard.
- You want to inspect visible reconnect/error UI.
- You want to use non-root accessibility recovery.

Setup:
1. Install the Roblox Android app.
2. Install/build Hoho Rejoiner APK.
3. Save a Place ID or Roblox HTTPS share/private-server link.
4. Enable Hoho Rejoiner's Accessibility service in Android settings.
5. Tap **Start monitoring** in the app.
6. Optionally use **Check device access again** and enable root force-stop only if a working root manager grants access.

Root is optional. RootBeer provides heuristic device-level indicators; libsu verifies whether the app has a granted root shell. Both libraries are bundled by Gradle and are not separate user-installed apps. Shizuku is not integrated. Do not install a root solution solely for this app.

Detection:
- Reads text and content descriptions exposed in the active accessibility tree.
- Looks for a limited set of disconnect/error phrases.
- Tree traversal is capped to reduce work on very large views.
- Accessibility cannot see every game-rendered UI or system-owned dialog.

Recovery:
- Tries visible Reconnect / Retry / Try Again controls.
- Otherwise requests the configured Roblox link.
- Optional root mode attempts `am force-stop` through libsu, then requests the link.
- Root shell checks and commands run away from the UI thread.
- Android accepting an activity launch is not proof of a successful server join.

## 2. Android / Termux Python

Best for:
- Monitoring several configured Android package IDs from one Termux process.
- Lightweight process-level monitoring.
- Devices where the user is comfortable with terminal commands.

Free prerequisites:
- Termux from F-Droid or official Termux GitHub releases.
- Python 3.10+ installed inside Termux.
- Optional Termux:Boot from the same distribution source if automatic start after reboot is desired.

Detection:
- Checks whether the configured Android process exists.
- Process-alive does not mean connected. A disconnect screen can remain visible while the Roblox process is alive.
- Root is only reported when `su -c id` successfully returns UID 0. The presence of an `su` file alone is not proof of usable root access.

Recovery:
- Root: attempts `am force-stop`, then requests the configured Roblox link.
- Non-root: Python does not send HOME or attempt input injection. It requests the configured Roblox link; the existing Roblox process may remain alive.
- The app can still request a Roblox link launch without root, but cannot promise a clean restart.

Scheduling:
- Multiple package entries are monitored sequentially.
- Recovery is serialized. The legacy `max_concurrent_rejoins` setting does not create concurrent workers.

## 3. Running both

Both modes can target the same Roblox process and may send duplicate launch requests. Do not run both against the same package simultaneously.

## Recommendation

| Situation | Suggested mode |
|---|---|
| Beginner who wants a graphical setup | APK |
| Visible reconnect/error dialogs matter | APK |
| Several configured Android app packages | Python/Termux |
| Rooted Android device | Either; root is optional |
| Non-root Android device | APK for UI-level recovery; Python only for process monitoring/link launch |
| Windows/macOS/Linux desktop | Android Studio can build the APK; no desktop runtime is currently supported |

See [Android setup and app prerequisites](../android/README.md) and the [main README](../README.md).
