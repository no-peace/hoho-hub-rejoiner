# Changelog

All notable changes to Hoho Rejoiner are documented here.

This project follows Semantic Versioning. The 0.x series is under active development and does not guarantee a stable configuration or command interface.

## [0.1.0] - Unreleased

### Added
- Added an interactive saved-game profile picker to `rejoiner start`, with direct `--target` selection and explicit `--all` mode. Selecting one profile sends its saved destination to Android before monitoring begins, and the monitor waits for that initial launch rather than immediately duplicating it.
- Added guided public Place ID/public game URL, private/share-link, and private access-code profile setup; public game URLs are normalized to Place IDs. Multiple profiles may share one Roblox app package.
- Made setup preserve existing profiles by default, with explicit replace confirmation, recommended defaults, and optional advanced settings.
- Added destination-type labels to profile listings while keeping private URLs and access codes redacted. The `--all` mode rejects duplicate enabled package IDs to prevent duplicate monitoring of one process.
- Established the Rust command-line application and the `rejoiner` executable.
- Added versioned multi-profile configuration and a guided setup wizard with hidden entry for private values.
- Added strict validation for Android package identifiers, duplicate profile names, Place IDs, supported Roblox links, Discord webhook URLs, polling intervals, and recovery limits.
- Added Termux/device diagnostics, installed-package discovery, optional explicit root checks, and timestamped redacted JSON reports.
- Added foreground process monitoring, repeated absence checks, launch verification, cooldowns, exponential backoff, and bounded failure handling.
- Added authenticated cross-session shutdown and single-instance enforcement using a private Unix socket and per-run token.
- Added launch accounting that increments only after an accepted cold-launch request is followed by process detection.
- Added bounded Discord webhook notifications with rate limiting, duplicate suppression, redirect blocking, and secret-safe error handling.
- Added safe configuration import, per-target add/remove/enable/disable/list commands, redacted configuration inspection, restart, manual target launch test, operational log viewer, and read-only update check.
- Added owner-only application directories, restricted configuration/status/report/log files, and bounded operational log rotation.
- Added a Termux installer/uninstaller with optional collision-checked shell aliases, backups, verified binary replacement, first-run setup offer, and user-data preservation.

### Limitations
- The monitor currently detects Android process presence only; it cannot detect a disconnect or kick overlay while Roblox remains open.
- A launch request accepted by Android is not proof of a successful Roblox server join.
- The Android APK's AccessibilityService is implemented as a separate component; a CLI-to-APK state bridge is not integrated, and real-device verification remains outstanding.
- The release is not marked stable until local Rust checks and real-device Termux verification are completed.
- No CI workflows are used or triggered.

## Android APK 0.6.0 — source implementation

### Added
- Added asynchronous libsu 6.0.0 root-shell access and RootBeer 0.1.2 heuristic device indicators.
- Made root optional and disabled by default, with an explicit retry/check action and bounded force-stop execution.
- Added explicit Start monitoring / Stop monitoring controls and clearer first-run guidance.
- Added bounded AccessibilityService tree scanning, disconnect/error phrase detection, repeated-event confirmation, reconnect-control matching, and launch fallback.
- Added strict Android package, Place ID, Roblox link, and Discord webhook validation.
- Disabled Android backup and cleartext traffic and narrowed package visibility.

### Verification
- Source-level implementation only. No Android build, emulator test, or physical-device test has been completed.
