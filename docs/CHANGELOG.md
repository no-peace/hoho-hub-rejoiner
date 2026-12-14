# Changelog

## Unreleased — Rust / Termux rewrite design

- Defined the Rust replacement for the legacy Python Termux monitor.
- Standardized the executable and commands as `rejoiner`; install to Termux PATH so commands work globally without `./`.
- Added opt-in, user-configurable aliases with collision checks against PATH commands, built-ins, reserved words, and discoverable aliases/functions; conflicts are rejected and existing shell content is preserved.
- Confirmed foreground monitoring and Ctrl+C as defaults; `rejoiner stop` must work from a second Termux session through a local control channel.
- Defined `rejoiner doctor` as a Termux/device preflight that saves a timestamped, redacted report.
- Specified a modern live terminal dashboard with a non-TTY/plain fallback and clear operational phases.
- Removed Anti-AFK from the Rust product scope.
- Expanded configurable Roblox targets, disconnect/kick/error detection, recovery actions, retry/backoff, notifications, and per-target overrides.
- Documented that process presence cannot detect disconnect overlays; an optional AccessibilityService bridge must be proven on a real device before UI detection is advertised.
- Defined the user-visible Launches counter as confirmed cold starts only; accepted intents to an already-running app do not count.
- Added the requirement to update relevant docs alongside every code change.
- No Rust implementation or device verification has been completed yet. No CI or GitHub Actions were run.

## 0.6.0 — Python/Termux hardening

- Reworked configuration validation: strict types and ranges, package ID checks, duplicate detection, Roblox URL validation, and non-mutating validation.
- Configuration and monitor status snapshots are written using temporary files and atomic replacement.
- Root command execution uses safely quoted arguments at the su -c boundary, with bounded timeouts.
- Roblox direct-app URI parameters are URL-encoded and use the documented placeId parameter form; legacy experiences/start links remain accepted for compatibility.
- Health state now means process-alive only. UI/session connectivity is explicitly not claimed by Python mode.
- Monitor counters and Discord notifications describe accepted launch requests, not verified server joins.
- Recovery scheduler is explicitly sequential; legacy max_concurrent_rejoins remains accepted but does not enable parallel execution.
- Added single-instance locking and PID identity checks before stop/uninstall.
- Installer resolves one immutable Git commit, stages all files, bounds each download, and rolls back replaced files if an install step fails.
- Installer now refreshes main.py as well as core modules.
- Discord webhook notifications handle 429 Retry-After, retry transient server errors, bound deduplication memory, suppress mentions, and log failures locally.
- Package scanning no longer guesses based on generic executor names.
- Added Python regression tests for local/manual execution.
- Replaced the Blox Fruits-specific example label and Place ID with a generic Roblox configuration.
- Updated README, modes guide, configuration example, and audit documentation.

## 0.5.2

- Second source review and APK fixes.
- Fixed APK webhook JSON construction.
- Improved case-insensitive reconnect button detection.

## 0.5.1

- Previous source-review fixes for monitor state transitions, false stuck notifications, fail decay, package matching, logcat handling, and APK keywords.

## 0.5.0

- Accessibility APK option.
- Removed usage counter.

## 0.4.0

- Configuration validation, webhooks, test command, and backoff.

## Android UX and capability work (unreleased)

- Replaced the custom Android `su` process code with libsu 6.0.0.
- Added RootBeer 0.1.2 as a heuristic device-root indicator; libsu remains the check for app-granted root privileges.
- Moved root shell acquisition and force-stop operations off the main thread; root checks are user-initiated and retryable.
- Root is optional and disabled by default.
- Added Start monitoring / Stop monitoring controls and improved first-run setup labels.
- Added strict APK configuration validation for Android package IDs, Place IDs, Roblox links, and Discord webhook URLs.
- Moved accessibility-tree traversal off the AccessibilityService callback, capped traversal work, and tolerated stale nodes.
- Disabled app backup and cleartext traffic; reduced broad package visibility.
- Made Python capability reporting platform-aware and prevent Android process-monitor commands from running on unsupported desktop OSes.
- Updated platform and installation documentation, including free app prerequisites and optional tools.
- Not built or device-tested; this is source-level work only.
- Python non-root recovery no longer injects HOME; optional anti-AFK taps are gated behind verified root access.
