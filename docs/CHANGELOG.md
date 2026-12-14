# Changelog

All notable changes to Hoho Rejoiner are documented here. The 0.x series is under active development.

## [0.1.0] - Unreleased

### Added
- Rust CLI with setup, validation, diagnostics, status, paths, foreground monitoring, single-instance enforcement, cross-session stop, manual target test, logs, and update-check commands.
- Versioned multi-profile configuration with public Place IDs, public game URL normalization, private/share links, and private access-code profiles.
- Interactive start-time profile selection, direct profile selection, initial launch dispatch, and explicit all-profile monitoring rules.
- Guided setup that preserves existing profiles by default, uses recommended settings, and keeps private values hidden.
- Android package/process inspection and package-scoped Roblox launch requests.
- Launch verification and conservative cold-start accounting.
- Bounded Discord webhook event notifications with rate limiting and duplicate suppression.
- Timestamped device reports and operational logs with restrictive permissions.
- Termux-native installer/uninstaller with safe binary replacement, initial diagnostics and setup offer, optional shell aliases, backups, and user-data preservation.

### Limitations
- Monitoring is process-level and does not detect disconnect/kick UI while the app process remains alive.
- Android launch acceptance is not confirmation of a successful server join.
- The APK AccessibilityService is implemented separately; a CLI-to-APK state bridge is not integrated, and real-device validation remains outstanding.
- No CI or GitHub Actions are run.

## Android APK 0.6.0 — source implementation

- Added asynchronous libsu root handling and RootBeer heuristic indicators; root remains optional and disabled by default.
- Added Start monitoring / Stop monitoring controls and beginner-oriented setup guidance.
- Added bounded AccessibilityService scanning, disconnect/error phrase detection, reconnect-control matching, and deep-link fallback.
- Added strict package, Place ID, Roblox link, and webhook validation.
- Disabled app backup and cleartext traffic; narrowed package visibility.
- No Android build or device testing has been completed.
