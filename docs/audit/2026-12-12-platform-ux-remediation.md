# Platform and UX remediation — 2026-12-12

## Scope

Branch: `improve/cross-platform-ux-root-performance`

This change addresses the reported Android UI lag, unreliable root detection, confusing first-run experience, inaccurate non-root recovery behaviour, and missing installation guidance.

This is a source-level review and remediation. **No Android build, physical-device test, Python test suite, CI run, or GitHub Actions workflow was executed.**

## Library evaluation

| Candidate | Decision | Reason |
|---|---|---|
| [libsu](https://github.com/topjohnwu/libsu) 6.0.0 | Adopted for APK | Maintained root-shell abstraction, cached shell, root-state reporting, async shell acquisition and command APIs. Replaces custom raw `su` process management. |
| Kotlin Coroutines | Adopted | Already present in the app; now used to keep root shell acquisition and force-stop work off the main thread. |
| [RootBeer](https://github.com/scottyab/rootbeer) 0.1.2 | Adopted as a heuristic only | Shows common device root indicators separately. It is not used to authorize privileged operations and cannot prove a device is rooted or unrooted. |
| [Shizuku](https://github.com/RikkaApps/Shizuku-API) | Deferred | Could offer ADB-shell-level privileges, but adds another app, setup, permission lifecycle and support burden. It is not a drop-in root replacement and is not integrated. |
| RootVodka | Not adopted | Experimental detection project; not needed for the core operation and not sufficiently established for this app. |

Sources:
- libsu repository and API: https://github.com/topjohnwu/libsu and https://topjohnwu.github.io/libsu/com/topjohnwu/superuser/Shell.html
- Android coroutine guidance: https://developer.android.com/kotlin/coroutines and https://developer.android.com/kotlin/coroutines/coroutines-best-practices
- RootBeer limitations: https://mas.owasp.org/MASTG-TOOL-0146/
- Shizuku API: https://github.com/RikkaApps/Shizuku-API

## Changes

### Android APK

- Added libsu 6.0.0 through JitPack and RootBeer 0.1.2 from Maven Central. Both are bundled Gradle dependencies; users do not install them separately.
- Root shell verification uses a 20-second libsu shell verification timeout.
- Root check is user-initiated rather than automatically prompting on every app open.
- Explicit retry refreshes a previously cached non-root shell, allowing the user to retry after changing the root-manager decision.
- Root is optional and disabled by default.
- Root shell operations execute on `Dispatchers.IO`; activity launches return to Main.
- Replaced unsafe raw `su` command construction with libsu and strict package-name validation.
- Added Start monitoring / Stop monitoring. Monitoring is disabled by default on a fresh configuration.
- First-run screen labels now describe setup order and separate Android Accessibility permission from app-level monitoring state.
- Added validation for package IDs, numeric Place IDs, Roblox URLs and Discord webhook URLs. Ambiguous simultaneous Place ID + link is rejected.
- Accessibility tree traversal is capped at 250 nodes / 4,000 characters and depth 12, with stale-node exception handling and node recycling.
- Removed `QUERY_ALL_PACKAGES`, added narrow package queries for known root managers/cloaking apps, disabled cleartext traffic and disabled Android app backup.
- Bumped APK versionCode/versionName to 6 / 0.6.0.

### Python / Termux

- Capability reporting now identifies Android/Termux and does not mistake an `su` binary on a desktop OS for Android root access.
- Desktop Windows/macOS/Linux starts are rejected before POSIX process-lock code is reached.
- Non-root recovery no longer sends the HOME key event. HOME only backgrounds the foreground app and Android can deny input injection; it is not a force-stop.
- Optional anti-AFK taps now require a verified root shell and execute input through root.

### Documentation

- Added platform support matrix and free app prerequisites.
- Clarified that Android Studio is needed only to build the APK from source, not to use a prebuilt APK.
- Documented Termux source/signature consistency and optional Termux:Boot.
- Clarified that Magisk/KernelSU/APatch are not required; a root manager is relevant only if the device is already rooted and the user wants root force-stop.
- Explicitly documented that Shizuku is not integrated.
- Updated first-run APK steps, root retry guidance, and limitations.

## Remaining limitations

- This repository currently provides Android APK and Android/Termux Python modes. Windows/macOS/desktop Linux can be build hosts for the APK, but desktop Roblox monitoring is not implemented.
- A failed root check cannot always distinguish an unrooted device from a denied root-manager grant; the UI intentionally says root is unavailable to this app.
- Accessibility still depends on Roblox exposing relevant UI text and clickable controls. The tree scan is bounded and moved off the callback, but requires real-device testing for stale-node behaviour and timing.
- APK supports one package; Python supports a sequential list.
- Neither mode can prove a successful Roblox server join.
- OEM battery management and Android background restrictions require real-device testing.
- No Gradle wrapper is checked in.
- No Shizuku integration, desktop runtime, APK release artifact, or Android instrumentation test suite was added.

## Verification status

- GitHub source files were fetched after edits for source-level inspection.
- No Android Gradle build was run.
- No Python tests were run.
- No emulator or physical-device tests were run.
- No CI or GitHub Actions workflow was run or added.

Do not mark this remediation as a verified stable APK release until the build and device test matrix passes.
