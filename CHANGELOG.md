# Changelog

All notable changes to Hoho Rejoiner are documented here.

The Rust CLI follows Semantic Versioning. The 0.x series is under active development and does not guarantee a stable configuration or command interface. See [versioning policy](docs/VERSIONING.md).

## [0.1.0] - Unreleased

### Removed
- Removed Windows Roblox username/password collection and Windows Credential Manager storage commands/module. Roblox sign-in is manual; read-only login UI inspection remains available.


### Added
- Established the Rust command-line application and the `rejoiner` executable.
- Added versioned multi-profile configuration, guided setup, profile selection, and management commands.
- Split the configuration monolith into dedicated schema, validation, legacy migration, and interactive wizard modules; retained `config.rs` as the persistence facade.
- Extracted Clap command definitions/dispatch into `cli.rs` and operational handlers into `commands.rs`; reduced `main.rs` to the executable entrypoint and module declarations.
- Reworked the read-only login UI classifier to preserve per-node structure, require a sign-in control and password-bearing fields in the same UI container, and recognize locale-independent resource-ID markers; added synthetic false-positive tests.
- Added a foreground-package preflight to the manual login-status command and fail-closed UIAutomator capture: the hierarchy is captured only when the configured Roblox package is positively confirmed as foreground.
- Fixed the foreground parser for MuMu Android 15 multi-display output by preferring the top-display focused root task and focused-window evidence over stale launcher activity records; added regression tests.
- Live MuMu Android 15 validation confirmed the Roblox foreground probe and six-node UI hierarchy. UIAutomator exited 139 but produced valid XML for both Roblox and Settings; file-based validation correctly accepts this. The classifier conservatively returned `Unknown` because no strong state markers were exposed.
- Added a regression test for the sanitized generic Roblox alert hierarchy so it remains `Unknown` rather than being misclassified as login, challenge, or authenticated state.
- Added a read-only ADB foreground-package probe using top-resumed activity with older activity/window fallbacks; manual login inspection skips UIAutomator when another foreground package is reliably identified.
- Added support for public Place IDs/game URLs, private/share links, and private-server access-code profiles.
- Added validation, legacy configuration import, private-value handling, and platform-aware storage paths.
- Added Termux local process monitoring, package-scoped launch recovery, launch verification, cooldowns, exponential backoff, and bounded failure handling.
- Added authenticated local monitor control, graceful stop/restart, status snapshots, operational logs, and diagnostic reports.
- Added optional Discord webhook notifications with bounded retries, rate limiting, duplicate suppression, and redirect blocking.
- Added Termux installer/uninstaller with verified executable replacement, optional managed shell aliases, backups, and user-data preservation.
- Replaced platform-specific `sha256sum` and `certutil.exe` checksum subprocesses with streaming pure-Rust SHA-256 verification using `sha2`.
- Replaced brittle `sed`-based JSON extraction in the Termux installer with a strict flat `stable.env` parser; a Rust test checks it against the JSON manifest.
- Added shared `DeviceBackend` architecture with local Android and serial-scoped ADB implementations.
- Added Windows MuMu CLI discovery and VM list/start/stop commands.
- Added a subprocess runner with independent stdout/stderr byte limits, explicit truncation metadata, and continuous pipe draining for bounded commands.
- Added live MuMu inventory parsing that retains VM-to-ADB-endpoint identity without deriving ports from VM indexes.
- Added Windows account-to-MuMu assignment, deterministic default allocation for unassigned accounts, duplicate assignment prevention, and account management UI.
- Added Windows startup readiness checks, ADB endpoint refresh/reconnect after transient failures, and separate device backends/monitor runtimes for assigned accounts.
- Added Windows local monitor coordination and graceful stop support.
- Added Windows Credential Manager commands: `credentials set`, `credentials status`, and `credentials remove`. Credential retrieval remains internal groundwork and is not connected to Roblox login automation.
- Added zeroizing password wrappers for the internal credential retrieval path and redacted `Debug` output for credential structures.
- Added Windows `rejoiner login status ACCOUNT` for read-only, assigned-device Roblox UI inspection with bounded temporary XML capture, conservative classification, cleanup, and zeroizing buffers.
- Added Windows Doctor diagnostics for MuMu inventory, ADB state, configured assignments, and Roblox package presence.
- Added a diagnostic-only PID-scoped logcat probe with bounded capture, PID-stability checking, and raw-log discard; it does not feed monitor or recovery decisions.
- Added cross-platform atomic file replacement for configuration and monitor status writes.
- Added historical repository audits and current architecture, storage, security, development, and versioning documentation.

### Changed
- Reviewed third-party MuMu wrappers/MCP tooling and documented why the existing Rust MuMu CLI + ADB integration remains the selected runtime. Recorded a live Android 15 UIAutomator experiment; no additional emulator runtime was introduced.
- Scoped the pinned `quick-xml` parser to Windows builds only. Login UI inspection remains separate from the monitor and does not use stored credentials.
- Windows monitor recovery now distinguishes temporary device/ADB errors from Roblox process absence and applies bounded cooldown/reconnect handling.
- MuMu startup now allows up to five minutes for slow Android boots, retries transient inventory-query failures from the initial lookup through ADB readiness, and continues polling after an ambiguous launch-CLI timeout instead of treating it as a definite startup failure. Startup timeout does not issue a VM shutdown or trigger automatic cleanup.
- Added bounded stdout/stderr capture for the MuMu launch request; PID-scoped logcat remains unimplemented.
- Launch requests with uncertain outcomes are not automatically repeated.
- Windows `start --all` validates distinct device assignments and monitors each assigned device independently.
- The Termux installer now validates the stable manifest schema/channel, honors `enabled: false`, and restores the previous executable when an installation attempt exits before commit.
- Reduced monitor status-file writes: snapshots are refreshed on visible state changes and a five-second heartbeat, while the terminal dashboard retains its one-second cadence.
- Android package/process probe failures now propagate as device errors instead of being silently converted into `not installed` or `not running` results.
- Unified Android `ps` parsing across Termux and ADB: only the primary package process in the process-name column counts as running; secondary-only processes and argument-only mentions are ignored.
- Monitor backoff history now resets only after 25 seconds of continuous primary-process presence, preventing short-lived launch/crash loops from clearing failure history.
- Termux now fails closed when a missing process observation coincides with a restricted `/proc` visibility probe; `rejoiner doctor` reports the heuristic warning.
- Reclassified the original Android/Termux rewrite specification as historical so its old command lists and pending-task labels are not mistaken for current status.
- Documentation now distinguishes implementation, local verification, and live device evidence.
- Expanded the maintainer documentation map, credential memory-handling notes, and decision-record process. The Rust CLI remains `0.1.0`; documentation and ordinary development commits do not independently bump the product version.

### Security
- Windows optional Roblox username/password storage uses the current Windows user's Credential Manager rather than plaintext configuration.
- Credential status output reveals presence only; passwords are not printed by credential commands.
- No cookie extraction, session-token injection, CAPTCHA bypass, or automated 2FA is implemented.
- Redacted private-server URLs, access codes, and Job IDs from the profile picker, `target list`, and `config show` output; added a regression test for destination-summary redaction.

### Verification
- Latest local Windows verification after bounded subprocess capture and MuMu startup-wait hardening: `cargo fmt --check`, `cargo check --locked`, `cargo test --locked` (86 passed), `cargo clippy --locked -- -D warnings`, and `git diff --check` passed. The local branch was clean and synchronized with `origin/main` (0 0). No MuMu instance was started during this code-only verification. Both installer shell scripts also passed syntax validation in the preceding installer verification. The controlled MuMu test was then cleaned up: VM 0 and VM 1 are stopped; ADB retains an `offline` transport row for the stopped VM.
- The Termux installer manifest parser and disabled-channel guard were reviewed against the current `enabled: false` manifest; no live release download or installation was attempted.
- The monitor snapshot test verifies immediate writes on visible status changes and a five-second heartbeat when unchanged.
- Previous live command smoke test on MuMu VM 0 returned `Unknown` for the observed screen and VM 0 was stopped afterward; both VMs were confirmed stopped. This did not validate a known Roblox login screen.
- Credential Manager round-trip test passed using a temporary test-only credential with cleanup.
- No CI or GitHub Actions were run.

### Limitations
- The Rust monitor observes Android process state; it does not prove Roblox server-session health or detect every in-app disconnect/kick screen.
- The APK AccessibilityService remains a separate best-effort component and has no state bridge to the Rust CLI.
- Windows MuMu startup, ADB readiness, reconnect, assignment, and multi-instance orchestration are implemented, but full separate-account Roblox isolation has not been established. A previous test used the same Roblox account in two VMs and produced a Roblox session conflict; do not interpret it as proof of independent-account behavior.
- The Windows Credential Manager retrieval function is not yet used. Automatic Roblox login, password entry, CAPTCHA handling, and 2FA automation are not implemented.
- Real-device behavior remains dependent on the device, Android version, MuMu version, network, and Roblox client.
- No CI workflows are used or triggered.

## Android APK 0.6.0 — separate application

The APK version is independent from the Rust CLI version.

### Added
- Added asynchronous libsu root-shell access and RootBeer heuristic device indicators.
- Made root optional and disabled by default, with an explicit retry/check action and bounded force-stop execution.
- Added explicit Start monitoring / Stop monitoring controls and first-run guidance.
- Added bounded AccessibilityService tree scanning, disconnect/error phrase detection, repeated-event confirmation, reconnect-control matching, and launch fallback.
- Added strict Android package, Place ID, Roblox link, and Discord webhook validation.
- Disabled Android backup and cleartext traffic and narrowed package visibility.

### Verification
- APK source-level implementation is documented separately. No APK build or physical-device result is implied by the Rust CLI verification above.

- Research-only: confirmed AOSP PID-filtering and bounded-tail semantics for logcat. Added and tested a bounded subprocess runner with independent stdout/stderr byte caps and pipe draining; MuMu launch requests use this path. A controlled MuMu startup probe did not establish Android/ADB readiness and was followed by an explicit manual VM 0 shutdown. The startup-wait implementation itself does not issue shutdown. No logcat code or monitor integration was added.
