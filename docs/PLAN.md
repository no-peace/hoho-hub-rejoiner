# Engineering plan

This plan describes the supported Android runtimes and current engineering priorities.

## Python 0.6.0 hardening

- Strict configuration validation without mutating input.
- Atomic config and status writes.
- Validated package identifiers, Roblox links, webhook URLs, and bounded numeric settings.
- Conservative process-level detection with truthful state labels.
- Sequential recovery scheduler, hysteresis, loading wait, cooldown, and exponential backoff.
- Root command execution with bounded timeouts.
- Single-instance file lock and PID identity checks.
- Pinned Git commit downloads, staged installation, bounded download size, and rollback on replacement failure.
- Discord webhook rate-limit handling, bounded deduplication, mention suppression, and local diagnostics.
- Manual regression tests; no CI workflow is configured.
- Platform-aware capability reporting; desktop OS runs are rejected rather than misreported as Android.

## Android APK improvements in this branch

- Replace hand-written `su` process handling with libsu 6.0.0; use RootBeer 0.1.2 only for heuristic device root indicators.
- Root shell creation and execution are asynchronous and configured with an 20-second shell verification timeout.
- Root access is optional and checked only when the user requests it; an explicit retry refreshes the cached shell after an earlier denial.
- Remove shell interpolation of arbitrary package values; validate package names before force-stop.
- Move root work off the UI thread using Kotlin coroutines.
- Add explicit Start monitoring / Stop monitoring state, disabled by default for a new install.
- Add beginner-oriented setup labels and clearer root/accessibility status.
- Validate package name, Place ID, Roblox URL and Discord webhook before saving.
- Move accessibility tree traversal off the service callback, cap traversal work, and handle stale node exceptions.
- Disable Android backup and cleartext traffic; remove broad package visibility.
- Add documentation listing free required/optional apps and source-specific install notes.

## Known limitations

- APK detection depends on Roblox exposing relevant text and controls through Accessibility.
- APK supports one configured Android package; Python supports a sequential list.
- Neither implementation can guarantee a successful Roblox server join.
- Python non-root mode no longer sends a HOME key event; it cannot force-stop another app without elevated privileges.
- OEM battery management and Android background execution restrictions vary.
- Windows/macOS/desktop Linux can build the APK with Android Studio but are not supported runtime targets.
- Shizuku is not integrated. RootBeer is integrated only as a heuristic indicator; libsu remains authoritative for app-granted root shell access.
- No physical-device matrix, Android build, CI run, or GitHub Actions workflow has been run for this branch.

## Next priorities

1. Build and install the APK on Android 7, 10/11, 12/13, and 14+ devices.
2. Test root permission grant, denial, revocation, and retry using common root managers.
3. Test non-root mode and verify no UI hangs during root checks, recovery, or webhook failures.
4. Validate accessibility reconnect detection against multiple Roblox experiences and OEM skins.
5. Add Android unit/instrumentation tests for configuration, root-state UI, and recovery de-duplication.
6. Consider Shizuku only if a real use case and a safe permission model justify its additional setup burden.
7. Keep Python/Termux recovery limitations explicit; do not claim process presence proves connectivity.

## Release requirements

- Run manual Python regression tests when explicitly requested.
- Build and smoke-test APK locally on supported Android versions before calling it stable.
- README, Android README, example config, VERSION, changelog, and APK version must agree.
- No CI or GitHub Actions unless the user explicitly authorizes reversing that instruction.
