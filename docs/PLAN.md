# Engineering plan

This document tracks the Rust Termux CLI. The Android APK remains a separate component and is outside the current CLI implementation scope.

## Current implementation

- [x] Rust CLI and `rejoiner` executable.
- [x] Versioned multi-target configuration and guided setup.
- [x] Strict validation for package IDs, Place IDs, Roblox links, webhook URLs, and recovery settings.
- [x] Termux/device diagnostics, installed-package discovery, optional explicit root checks, and timestamped reports.
- [x] Android package discovery and process inspection.
- [x] Foreground monitoring with absence hysteresis, launch verification, cooldowns, and exponential backoff.
- [x] Authenticated single-instance control, cross-session stop, and Ctrl+C shutdown.
- [x] Cold-start-only launch counter.
- [x] Discord webhook notifications with bounded retries, rate limiting, and duplicate suppression.
- [x] Safe configuration import from supported existing checkout locations.
- [x] Target list/add/remove/enable/disable commands with secret-safe prompts and confirmation for removal.
- [x] Manual launch test, log viewer, read-only update check, restart command, and redacted configuration display.
- [x] Termux installer/uninstaller with rollback-aware binary replacement and optional aliases.
- [x] Owner-only configuration, status, report, and log storage.
- [x] Rust unit tests for configuration, command execution, launch URI handling, launch accounting, notifications, and semantic-version ordering.

## Remaining engineering work

1. **Screen-level detection:** design and implement a consent-based Android AccessibilityService bridge. The CLI cannot access Android accessibility APIs directly. The bridge must be tested against actual Roblox disconnect, kick, loading, and normal gameplay screens before automatic UI recovery is enabled.
2. **Optional root integration:** only consider force-stop after screen-level detection is verified; require explicit opt-in and never request root approval automatically.
3. **Diagnostics:** expand checks for battery optimization and Android background restrictions.
4. **Installer lifecycle:** validate clean installs, upgrades, interrupted builds, backup restoration, alias changes, and uninstall behavior on Termux.
5. **Verification:** generate Cargo.lock and run formatting, check, clippy, tests, shell syntax checks, and manual device tests when a suitable toolchain/device is available.

## Detection contract

Process presence is not session health. The monitor must not claim that Roblox is connected merely because its process exists. It must not claim a server join merely because Android accepted a launch intent.

The Launches counter increments only when:
1. The target package is confirmed absent immediately before a Rejoiner launch request.
2. Android accepts that request.
3. The new process is subsequently observed.

No synthetic gameplay input is sent.

## Project constraints

- The product supports configurable Roblox experiences; it is not tied to a specific game.
- The Termux command is `rejoiner` and must work from any directory after installation.
- Foreground operation is the default; Ctrl+C is the normal stop action.
- `rejoiner stop` works from a second Termux session through an authenticated local channel.
- Do not edit shell startup files without explicit user opt-in.
- Do not add or trigger CI/GitHub Actions.
- Update documentation and changelog alongside behavior changes.
