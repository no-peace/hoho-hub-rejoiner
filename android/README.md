# Hoho Hub Rejoiner — Android APK

The APK is the Android-native mode. It monitors Roblox accessibility UI and can click visible reconnect controls or request a Roblox link launch. It is intended for any Roblox experience.

**Android only:** minimum Android 7.0 (API 24). The APK is not a Windows, macOS, or Linux desktop application.

## Before installing: free apps and dependencies

### Required to use the APK

- **Roblox for Android** — install the official Roblox app and sign in.
- **Hoho Rejoiner APK** — install a release APK if one is provided, or build it using the instructions below.

You do **not** need to install Termux, Python, Android Studio, Magisk, Shizuku, RootBeer, or any separate root library just to use the APK.

### Optional

- **A root manager** — only if your device is already rooted and you want the optional force-stop feature. The root solution (for example, Magisk, KernelSU, or APatch) must already be installed and working. Do not root a device solely for this app; rooting can affect device security, warranty, updates, and data.
- **Discord** — only if you want webhook notifications. A webhook URL is optional and should be treated as a secret.
- **Battery unrestricted setting** — Android system setting, not an app. Some manufacturers aggressively stop background services.
- **Termux:Boot** — only for the separate Python/Termux mode if you want its script to start after device reboot. It is not needed for the APK.

### Developer/build dependencies (not needed by APK users)

- **Android Studio** — free, official IDE for building the APK on Windows, macOS, or Linux: https://developer.android.com/studio
- **JDK 17** — use the JDK bundled with Android Studio where possible.
- **Internet connection for the first Gradle sync** — Gradle downloads Android dependencies, Kotlin coroutines, and libsu automatically.
- **libsu 6.0.0** — included as a Gradle dependency for root shell access.
- **RootBeer 0.1.2** — included as a Gradle dependency for heuristic device root indicators. Neither library is installed separately by the user.

## First-time setup

1. Install and open Hoho Rejoiner.
2. Under **Your Roblox target**, keep `com.roblox.client` if that is the package ID of your Roblox app. If you use a different Roblox distribution, enter its actual Android package name.
3. Enter either:
   - the numeric Place ID of the experience, or
   - a Roblox HTTPS share/private-server link.
4. Optionally enter a Discord webhook URL. Leave it blank if you do not need notifications.
5. Leave **Use root to force-stop Roblox** unchecked unless you intentionally want root recovery.
6. Tap **Save settings**.
7. Tap **Step 1 · Enable Accessibility**, find **Hoho Rejoiner**, and enable its accessibility service. Android displays a system warning because accessibility services can inspect UI content. This app uses the service locally to detect configured Roblox disconnect UI; configured webhook messages are sent to Discord.
8. Return to Hoho Rejoiner. Confirm that Accessibility shows as enabled and the service is connected.
9. Optionally review battery settings if the service is repeatedly stopped by Android.
10. Tap **Start monitoring**. The button changes to **Stop monitoring** when monitoring is enabled.
11. Use **Step 3 · Test rejoin** to check the saved Roblox target. A successful result means Android accepted the launch request; it does not prove that Roblox joined a server.

**Important:** enabling Android Accessibility and enabling Hoho Rejoiner's own monitoring are two separate actions. Both are required for automatic UI monitoring.

## Root access: optional

The app uses [RootBeer](https://github.com/scottyab/rootbeer) to look for common device root indicators, and [libsu](https://github.com/topjohnwu/libsu) to check whether this app actually has a usable root shell. RootBeer is heuristic; libsu's granted root shell is the check that authorizes force-stop. This replaces the old hand-written `su` process code.

1. Tap **Check device access again**.
2. If a root manager prompt appears, grant access only if you understand and want the optional force-stop capability.
3. The status shows both common device root indicators and whether this app has a usable root shell.
4. If access was denied earlier, change the decision in your root manager and tap the check button again.
5. Enable **Use root to force-stop Roblox** only after the status says root access is available.

A negative RootBeer result means only that no common indicators were found; it does not prove the device is unrooted. A positive RootBeer result is also heuristic. libsu separately verifies whether this app has a granted root shell. A device can look rooted while this app still lacks permission. Normal monitoring and link launching do not require root.

Shizuku is not currently integrated. Installing it will not add privileges to this app.

## What the APK does and does not do

Implemented:
- One configured Roblox Android package.
- Accessibility-based scanning for a limited set of disconnect/error text.
- Accessibility event callbacks now hand a snapshot to bounded background traversal, avoiding tree scans on the service callback path.
- Attempts to click visible **Reconnect**, **Retry**, or **Try Again** controls.
- Falls back to a configured Roblox link when no supported reconnect control is clicked.
- Cooldown and duplicate-recovery protection.
- Root force-stop through libsu when explicitly enabled and granted.
- Root checks, recovery shell commands and accessibility-tree scans run away from the UI/service callback path.
- Monitoring can be paused and resumed from the app screen.
- Configuration validation for package names, Place IDs, Roblox links, and Discord webhook URLs.

Limitations:
- Roblox may not expose all game UI or system dialogs through Android's accessibility tree.
- The app cannot reliably identify every disconnect, frozen screen, or failed server join.
- A successful Android launch request is not proof of a successful Roblox session.
- OEM battery management can stop background work.
- Only one package is configured in APK mode.
- No Shizuku integration or desktop app is provided.
- The app has not yet been validated on a physical-device/Android-version test matrix.

## Build from source

1. Install Android Studio from https://developer.android.com/studio.
2. Open this repository's `android/` directory in Android Studio.
3. Allow Gradle sync to complete. The first sync needs internet access to download dependencies, including libsu.
4. Select **Build → Build Bundle(s) / APK(s) → Build APK(s)**.
5. Install the generated debug APK on an Android 7.0+ device.

Build configuration:
- Minimum SDK: 24 (Android 7.0)
- Compile/target SDK: 34
- Java/Kotlin target: 17
- libsu: 6.0.0
- RootBeer: 0.1.2
- Kotlin coroutines: 1.7.3
- No Gradle wrapper is checked into this repository; use Android Studio's Gradle integration.

No CI or GitHub Actions build is configured or should be triggered without the user's explicit approval.

## Privacy and permissions

- Accessibility content is processed locally by the service.
- If configured, notification messages are sent to the Discord webhook URL you provide.
- The webhook URL and private server link are stored in app-private preferences. Android backup is disabled for the app.
- Cleartext network traffic is disabled.
- The app does not need broad installed-package enumeration.
- The persistent notification indicates the accessibility service is connected; Android notification permission can affect whether it appears in the notification drawer.

## Related guides

- [Runtime mode comparison](../docs/MODES.md)
- [Project README](../README.md)
- [Engineering plan](../docs/PLAN.md)
