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
- Foreground process monitor with repeated absence checks, launch verification waits, cooldowns, and bounded failure counts.
- Android process inspection and package-scoped Roblox launch intents.
- Launch accounting that increments only after an accepted cold-launch request is followed by process detection; already-running targets and unconfirmed launches do not count.
- Centralized configuration, data, log, report, and runtime path discovery.
- Initial development and release policy.

### In progress
- Expanded recovery scheduler, loading verification, and retry/backoff behavior.
- Authenticated cross-session stop control.
- Reliable UI-level disconnect and kick detection.
- Launch accounting, notifications, and managed installation.
