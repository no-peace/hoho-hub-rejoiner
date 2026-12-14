# Changelog

All notable changes to Hoho Rejoiner are documented here.

This project follows Semantic Versioning. The 0.x series is under active development and does not guarantee a stable configuration or command interface.

## [0.1.0] - Unreleased

### Added
- Initial Rust command-line application named `rejoiner`.
- Versioned configuration model supporting multiple Roblox Android app targets.
- Multi-target setup wizard with hidden secret entry and configurable polling/retry settings.
- Complete versioned configuration example.
- Validation for package identifiers, duplicate targets, Place IDs, Roblox links, polling intervals, and recovery limits.
- Interactive first-run target setup with protection against accidental configuration replacement.
- Termux and Android environment diagnostics covering device properties, architecture, storage, command availability, and installed Roblox package identifiers.
- Timestamped JSON device reports.
- Human-readable and JSON status output.
- Foreground process monitor with repeated absence checks, launch verification waits, cooldowns, configurable hysteresis, exponential retry backoff, and bounded failure counts.
- Android process inspection and package-scoped Roblox launch intents.
- Launch accounting that increments only after an accepted cold-launch request is followed by process detection; already-running targets and unconfirmed launches do not count.
- Centralized configuration, data, log, report, and runtime path discovery with owner-only directory permissions.
- Restricted configuration, diagnostic report, and monitor snapshot files to owner-only access.
- Authenticated cross-session stop using a private Unix socket and per-run token.
- Termux installer/uninstaller with optional collision-checked shell aliases, backups, and user-data preservation.
- Initial development and release policy.

### In progress
- Reliable UI-level disconnect and kick detection.
- Notification delivery and additional configuration-management commands.
