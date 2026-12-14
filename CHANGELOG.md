# Changelog

All notable changes to Hoho Rejoiner are documented here.

This project follows Semantic Versioning. While the major version is zero, compatibility guarantees are limited and configuration formats may evolve.

## [0.1.0] - Unreleased

### Added
- Established the rejoiner command-line application and Rust project structure.
- Added the initial versioned configuration model for multiple Roblox app targets.
- Expanded the setup wizard to support multiple targets, hidden private-link/access-code/webhook input, and global polling/retry settings.
- Added a complete versioned configuration example.
- Added configuration validation for Android package identifiers, Place IDs, Roblox links, polling intervals, and recovery limits.
- Added a Termux/device diagnostic command with a timestamped JSON report covering Android build properties, device model, architecture, storage, required commands, and installed Roblox package identifiers.
- Added a Termux installer that checks architecture/storage, installs build dependencies through pkg, builds a release executable, and installs it into PATH.
- Added optional Bash/Zsh/Fish alias configuration with conflict checks, startup-file backups, and a managed block.
- Added an uninstaller that removes the executable and optional aliases while preserving user data by default.
- Added first-run setup for creating a target configuration.
- Added human-readable and JSON status output with the latest monitor snapshot.
- Added a foreground process monitor with repeated absence checks, launch verification waits, cooldowns, bounded failure counts, responsive Ctrl+C shutdown, and state-change dashboard updates.
- Added authenticated cross-session stop using a permission-restricted local Unix socket and a random per-run token.
- Added a restrained live dashboard that refreshes only when target state changes.
- Added Android package-installation checks, process inspection, and package-scoped Roblox launch intents.
- Added bounded subprocess execution with captured output and timeout handling for device checks and launch operations.
- Added launch accounting that increments only after Android accepts a cold-launch request for a target confirmed absent and the process is subsequently observed.

### Notes
- This is an initial development release. Accessibility-based disconnect/kick detection and notification delivery remain in progress. The current monitor detects process presence only.
- No CI workflows are part of the development process.
