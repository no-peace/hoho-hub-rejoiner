# Android platform and UX remediation — 2026-12-12

## Scope

This record describes the Android APK source changes merged into the repository. It is a source-level remediation record, not a test report.

## Library decisions

| Candidate | Decision | Reason |
|---|---|---|
| [libsu](https://github.com/topjohnwu/libsu) 6.0.0 | Adopted | Provides asynchronous shell acquisition, cached shell handling, bounded shell verification, and root command APIs. |
| Kotlin Coroutines | Adopted | Keeps shell acquisition, force-stop, and accessibility tree traversal off the UI callback path. |
| [RootBeer](https://github.com/scottyab/rootbeer) 0.1.2 | Adopted as heuristic only | Reports common device root indicators; it does not authorize privileged operations. |
| [Shizuku](https://github.com/RikkaApps/Shizuku-API) | Deferred | Adds a separate permission and lifecycle model and is not required for normal APK operation. |

## Implemented Android changes

- Root access is optional and disabled by default.
- libsu checks whether the application has a usable root shell; RootBeer indicators are displayed separately.
- Root shell acquisition and force-stop operations execute on a background dispatcher with bounded timeouts.
- Package identifiers are validated before use in root commands.
- Added explicit Start monitoring / Stop monitoring state, disabled by default for a new install.
- Added beginner-oriented first-run labels and clearer Accessibility/root status.
- Validates package IDs, numeric Place IDs, supported Roblox links, and Discord webhook URLs before saving.
- Accessibility tree traversal is bounded by node count, text length, and depth, with stale-node handling and node recycling.
- Requires repeated disconnect/error observations before recovery.
- Attempts to click visible Reconnect, Retry, or Try Again controls before requesting a deep-link launch.
- Rechecks the saved target and monitoring state before recovery so a stale event cannot trigger a launch after monitoring is paused or the target is changed.
- Disables Android backup and cleartext traffic and narrows package visibility.
- Disables automatic webhook redirect following to prevent forwarding credentials to another host.

## Remaining limitations

- Accessibility detection depends on what Roblox exposes through its accessibility tree; rendered game UI and system dialogs may not expose useful nodes.
- The APK supports one configured Roblox package.
- Neither a successful button click nor an accepted Android launch request proves a successful server join.
- OEM battery behavior, root-manager permission flows, and Accessibility reliability require physical-device testing.
- The repository does not currently include a Gradle wrapper or published APK artifact.

## Verification status

- Source files were inspected and updated.
- No Android Gradle build was run.
- No emulator or physical-device tests were run.
- No CI or GitHub Actions workflow was run or added.

Do not describe the APK as a verified stable release until its build and device test matrix passes.
