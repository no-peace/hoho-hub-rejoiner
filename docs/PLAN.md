# Engineering plan

This document tracks both supported Android components. The Android APK and Rust/Termux CLI remain separate programs with separate detection capabilities.

## Current implementation

- [x] Rust CLI and `rejoiner` executable.
- [x] Versioned multi-profile configuration and guided setup with public Place ID, public game URL, private/share link, and private access-code choices.
- [x] Interactive `rejoiner start` profile picker, direct `--target` selection, and explicit `--all` mode.
- [x] Setup preserves existing profiles by default and requires explicit confirmation before replacing configuration; advanced settings are optional.
- [x] Multiple profiles can share one Roblox package; the picker shows public Place IDs while redacting private URLs and credentials.
- [x] Selecting a profile acquires the single-instance monitor lock before sending its saved launch destination to Android; the monitor verifies process appearance without issuing a duplicate immediate launch.
- [x] Strict validation for package IDs, Place IDs, Roblox links, webhook URLs, and recovery settings.
- [x] Termux/device diagnostics, installed-package discovery, optional explicit root checks, and timestamped reports.
- [x] Android package discovery and process inspection.
- [x] Foreground monitoring with absence hysteresis, launch verification, cooldowns, and exponential backoff.
- [x] Authenticated single-instance control, cross-session stop, and Ctrl+C shutdown.
- [x] Cold-start-only launch counter.
- [x] Discord webhook notifications with bounded retries, rate limiting, and duplicate suppression.
- [x] Safe configuration import from supported existing checkout locations.
- [x] Profile list/add/remove/enable/disable commands with destination-type labels, secret-safe prompts, and confirmation for removal.
- [x] Manual launch test, log viewer, read-only update check, restart command, and redacted configuration display.
- [x] Termux installer/uninstaller with rollback-aware binary replacement and optional aliases.
- [x] Owner-only configuration, status, report, and log storage.
- [x] Rust unit tests for configuration, public URL normalization, same-package profiles, ambiguous profile selection, `--all` duplicate-package rejection, command execution, launch URI handling, launch accounting, notifications, and semantic-version ordering.

## Android APK implementation

- [x] AccessibilityService-based detection for selected disconnect/error text.
- [x] Bounded accessibility-tree traversal, stale-node handling, and reconnect-control matching.
- [x] Repeated matching-event threshold and recovery cooldown.
- [x] Automatic deep-link fallback when a supported reconnect control is unavailable.
- [x] Explicit in-app Start monitoring / Stop monitoring controls.
- [x] Strict Android package, Place ID, Roblox link, and Discord webhook validation.
- [x] Optional libsu root shell with explicit user initiation, timeout, and package-validated force-stop.
- [x] RootBeer heuristic indicators kept separate from libsu's app-granted root-shell check.
- [x] Background execution for root operations and accessibility-tree scans.
- [x] Backup disabled, cleartext traffic disabled, and package visibility narrowed.

## Remaining engineering work

1. **Android verification:** build the APK and test Accessibility enable/disable, service restart, root grant/denial/revocation, disconnect detection, reconnect clicks, and launch fallback on supported Android versions and OEMs.
2. **CLI verification:** generate and commit Cargo.lock, then run `cargo fmt --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, unit tests, and shell syntax checks with a local toolchain. Run the added unit tests and add Termux/device tests for interactive selection, public URL normalization, private-link redaction, launch dispatch, and direct/all selection. Do not use CI.
3. **Termux lifecycle:** validate clean install, upgrade, interrupted build rollback, alias changes, stop/restart, and uninstall on physical Termux devices.
4. **Detection coverage:** expand and tune phrase/control matching only from observed Roblox accessibility trees; do not claim support for UI that is not exposed to Accessibility.
5. **Release engineering:** provide reproducible APK build instructions and publish signed release artifacts only after device verification.

## Profile workflow

See [profile menu and setup behavior](PROFILE-MENU-AND-SETUP.md) for the profile model, launch semantics, secret-handling requirements, and remaining device tests.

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

## MuMu Player multi-instance integration (planned)

The user has confirmed that managing multiple MuMu instances independently is a desired feature. This is separate from the existing ability to save multiple Roblox game profiles and separate from the current `start --all` mode.

- [ ] Discover MuMu ADB devices dynamically; never hard-code serials or ports.
- [ ] Verify each instance's online state and ADB shell identity independently.
- [ ] Support explicit, verified per-instance ADB root requests where MuMu permits them.
- [ ] Bind each selected emulator instance to its own Roblox package/profile and runtime state.
- [ ] Scope every process, force-stop, and launch command to an explicit ADB serial.
- [ ] Verify two-instance isolation: stopping or launching Roblox in one instance must not affect the other.
- [ ] Handle offline instances, emulator restarts, and serial changes safely.
- [ ] Add independent per-instance logs, cooldowns, retries, and stop controls.
- [ ] Review the host/controller security boundary; do not expose an unauthenticated ADB TCP server.

One-instance MuMu ADB root, Roblox process detection, force-stop, and relaunch have been manually verified. Multi-instance discovery and isolation have not yet been tested. Termux-side root is also unconfirmed. See [Device Testing Record and MuMu ADB Integration](DEVICE-TESTING-AND-MUMU-ADB.md) for commands, output, environment details, and the staged test plan.

A host-side Windows controller is the leading architecture to investigate because the tested ADB executable and ADB server are on the Windows host. A Termux-to-host reverse-forwarding experiment was discussed but is not verified. Do not implement it as an assumed-working bridge.
