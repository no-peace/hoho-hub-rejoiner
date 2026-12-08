# Engineering plan

This plan describes the intended direction. It distinguishes implemented Python work from deferred Android/APK work.

## Python 0.6.0 hardening

- Strict configuration validation without mutating input.
- Atomic config and status writes.
- Validated package identifiers, Roblox links, webhook URLs, and bounded numeric settings.
- URL-encoded direct-app URI parameters.
- Conservative process-level detection with truthful state labels.
- Sequential recovery scheduler, hysteresis, loading wait, cooldown, and exponential backoff.
- Root/non-root command handling with timeouts.
- Single-instance file lock and PID identity checks.
- Pinned Git commit downloads, staged installation, bounded download size, and rollback on replacement failure.
- Discord webhook rate-limit handling, bounded deduplication, mention suppression, and local diagnostics.
- Regression tests for local/manual execution.

## Known Python limitations

- No reliable way to inspect Roblox's rendered in-game UI or confirm a successful server join from an ordinary Termux process.
- Process-alive does not mean connected. The monitor intentionally reports accepted launch requests rather than claiming verified joins.
- The scheduler is sequential. The legacy max_concurrent_rejoins setting does not start parallel workers.
- Roblox's older direct deep-link process is deprecated; share links should be preferred when Roblox provides them.
- Android process commands and permissions vary by device, OEM, Android release, and root manager.

## Next Python work

1. Run the regression suite locally when requested; CI is intentionally not configured.
2. Test on real rooted and non-rooted Android/Termux devices.
3. Add an optional, carefully bounded diagnostic collector for recent package-scoped Android logs; it must not kill a live process based on stale log lines.
4. Add structured recovery history and per-package counters separating attempts, accepted launch requests, and verified process restarts.
5. Add a documented configuration migration path before changing or removing legacy keys.
6. Add signed release manifests if binary/module distribution becomes a security requirement.

## Android/APK work — deferred

- Validate Android package names before constructing root shell commands.
- Move process and shell work off AccessibilityService callbacks.
- Add process timeouts, cancellation, and duplicate recovery suppression.
- Protect webhook/private-server configuration from Android backup.
- Add runtime notification permission handling.
- Add explicit start/stop/pause state and monitoring status.
- Decide and implement multi-package configuration.
- Remove unnecessary broad package visibility and cleartext traffic permissions.
- Add Gradle wrapper, reproducible debug/release builds, and Android tests.

## Release requirements

- Local regression suite passes on the supported Python versions.
- Termux rooted/non-rooted smoke tests pass.
- README, example config, VERSION, changelog, and release tag agree.
- APK version remains separately identified until APK work is completed.
- License terms are clarified before describing the project as open source.
