# Changelog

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
- Anti-AFK remains disabled by default and now checks foreground package and display dimensions before tapping.
- Package scanning no longer guesses based on generic executor names.
- Added Python regression tests for local/manual execution.
- Replaced the Blox Fruits-specific example label and Place ID with a generic Roblox configuration.
- Updated README, modes guide, configuration example, and audit documentation.
- APK sources were intentionally not changed.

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

- Replaced the custom Android `su` process code with libsu 6.0.0.\n- Added RootBeer 0.1.2 as a heuristic device-root indicator; libsu remains the check for app-granted root privileges.
- Moved root shell acquisition and force-stop operations off the main thread; root checks are user-initiated and retryable.
- Root is optional and disabled by default.
- Added Start monitoring / Stop monitoring controls and improved first-run setup labels.
- Added strict APK configuration validation for Android package IDs, Place IDs, Roblox links, and Discord webhook URLs.
- Move accessibility-tree traversal off the AccessibilityService callback, cap traversal work, and tolerate stale nodes.
- Disabled app backup and cleartext traffic; removed broad package visibility and added narrow queries for common root-manager/cloaking packages.
- Made Python capability reporting platform-aware and prevent Android process-monitor commands from running on unsupported desktop OSes.
- Updated platform and installation documentation, including free app prerequisites and optional tools.
- Not built or device-tested; this is source-level work only.

- Python non-root recovery no longer injects HOME; optional anti-AFK taps are gated behind verified root access.
