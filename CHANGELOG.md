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
- Added Windows `rejoiner login status ACCOUNT` for read-only, assigned-device Roblox UI inspection with bounded temporary XML capture, conservative classification, cleanup, and zeroizing buffers.
- Added Windows Doctor diagnostics for MuMu inventory, ADB state, configured assignments, and Roblox package presence.
- Added a diagnostic-only PID-scoped logcat probe with bounded capture, PID-stability checking, and raw-log discard; it does not feed monitor or recovery decisions.
- Added cross-platform atomic file replacement for configuration and monitor status writes.
- Added historical repository audits and current architecture, storage, security, development, and versioning documentation.

### Changed
- Reviewed third-party MuMu wrappers/MCP tooling and documented why the existing Rust MuMu CLI + ADB integration remains the selected runtime. Recorded a live Android 15 UIAutomator experiment; no additional emulator runtime was introduced.
- Scoped the pinned `quick-xml` parser to Windows builds only. Login UI inspection remains separate from the monitor and does not use stored credentials.
- Windows monitor recovery now distinguishes temporary device/ADB errors from Roblox process absence and applies bounded cooldown/reconnect handling.
- The Windows recovery dashboard reports FIXED only after positive visual active-experience evidence; recovery timeouts remain NOT FIXED until a later active observation confirms recovery.
- Windows kick-screen counting now retains a latch across Unknown or failed visual probes, preventing one persistent kick screen from being counted repeatedly.
- Windows failure history resets only after continuous process presence and positive active-experience evidence; Unknown and Loading observations no longer clear it.
- MuMu startup now allows up to five minutes for slow Android boots, retries transient inventory-query failures from the initial lookup through ADB readiness, and continues polling after an ambiguous launch-CLI timeout instead of treating it as a definite startup failure. Startup timeout does not issue a VM shutdown or trigger automatic cleanup.
- Added bounded stdout/stderr capture for the MuMu launch request; PID-scoped logcat remains unimplemented.
- Launch requests with uncertain outcomes are not automatically repeated.
- Windows `start --all` validates distinct device assignments and monitors each assigned device independently.
- The Termux and Windows installers now honor the stable manifest's `enabled: false` rollout switch. The Windows installer reports a clear missing-release error instead of exposing a raw GitHub 404.
- The Windows release build script refuses output paths outside the repository and refuses to clean output directories that contain junctions or symbolic links.
- Added `scripts/build-android-wsl.sh` to reproducibly build all four Android ABIs with the WSL NDK, preserve an existing Windows asset, and regenerate one combined checksum file.
- Fixed Android-only cfg imports and unused Windows-only helpers so all four Android targets pass warning-free Clippy and compile their test harnesses.
- Original Python account migration now consistently gives a private-server link precedence over legacy Place ID/access-code/Job ID fields.
- Reduced monitor status-file writes: snapshots are refreshed on visible state changes and a five-second heartbeat, while the terminal dashboard retains its one-second cadence.
- Android package/process probe failures now propagate as device errors instead of being silently converted into `not installed` or `not running` results.
- Unified Android `ps` parsing across Termux and ADB: only the primary package process in the process-name column counts as running; secondary-only processes and argument-only mentions are ignored.
- Monitor backoff history now resets only after 25 seconds of continuous primary-process presence, preventing short-lived launch/crash loops from clearing failure history.
- Termux now fails closed when a missing process observation coincides with a restricted `/proc` visibility probe; `rejoiner doctor` reports the heuristic warning.
- Reclassified the original Android/Termux rewrite specification as historical so its old command lists and pending-task labels are not mistaken for current status.
- Documentation now distinguishes implementation, local verification, and live device evidence.
- Expanded the maintainer documentation map and decision-record process. The Rust CLI remains `0.1.0`; documentation and ordinary development commits do not independently bump the product version.

### Security
- All text-capturing subprocess calls now enforce independent 1 MiB stdout and 64 KiB stderr limits, drain pipes after truncation, and reject incomplete output instead of passing partial data to parsers.
- Screenshot subprocess output is streamed to disk with an 8 MiB hard write limit; oversized captures are marked unsuccessful and removed by the caller.
- Updater version validation now compares parsed Semantic Versions exactly on download, Android post-install verification, and the Windows replacement helper.
- Upgraded Windows-only `quick-xml` from 0.38.3 to 0.41.0 to resolve RUSTSEC-2026-0194 and RUSTSEC-2026-0195; updated XML attribute normalization and raised the Rust MSRV to 1.88.
- Windows installer binary checks now extract and compare the complete version token instead of accepting a matching version substring.
- Fixed the WSL Android release builder to pass the NDK `llvm-ar` tool to native dependency build scripts across all four Android ABIs.
- Roblox sign-in remains manual. The Rust CLI does not collect or store Roblox usernames/passwords, extract cookies, inject session tokens, bypass CAPTCHA, or automate 2FA.
- Redacted private-server URLs, access codes, and Job IDs from the profile picker, `target list`, and `config show` output; added a regression test for destination-summary redaction.

### Verification
- Follow-up subprocess/updater hardening adds five regression tests (default stdout/stderr caps, bounded file streaming, exact version parsing); the Windows test suite now has 127 passing tests. Full follow-up platform gates are recorded in the 2026-12-18 audit report.
- Latest Windows security follow-up: `cargo audit` scanned 121 dependencies with zero known vulnerabilities after the `quick-xml` upgrade; 127 tests passed, Clippy with warnings denied passed, and the release executable smoke checks passed.
- The declared Rust 1.88 MSRV was verified with `cargo +1.88.0 check`, `test`, and Clippy with warnings denied; 127 tests passed.
- WSL Linux verification passed after the security update: formatting, check, 65 tests, Clippy with warnings denied, and release build.
- Local Windows quality gates passed on the audited working tree: `cargo fmt --check`, `cargo check --locked --all-targets`, `cargo test --locked` (127 passed), `cargo clippy --locked --all-targets -- -D warnings`, `cargo build --release --locked`, and `git diff --check`.
- Local Linux/WSL quality gates passed: `cargo fmt --check`, `cargo check --locked --all-targets`, `cargo test --locked` (65 passed), `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --release --locked`.
- PowerShell parser validation passed for `install-windows.ps1` and `scripts/build-release.ps1`. The Windows installer was exercised against the live disabled manifest and exited with the expected disabled-channel message before requesting a GitHub Release.
- The Windows-only release build completed and its executable passed `--version` and `start --help` smoke checks. The output-path guard rejected an external path and preserved a sentinel file.
- No MuMu instance was started, stopped, or restarted during this audit. No live Roblox recovery, kick, or ban test was performed.
- No GitHub Release or tag is currently published. The stable manifest remains disabled. Android NDK r29 was used through WSL to rebuild all four Android ABI release binaries.
- Android/Termux cross-target `cargo check`, Clippy with `-D warnings`, and `cargo test --no-run` passed for ARM64, ARMv7, x86, and x86_64; release binaries were built for all four targets.
- A combined local candidate contains Windows x64 and all four Android binaries; all five entries passed `sha256sum -c SHA256SUMS.txt`. No Android tests were executed on physical devices.
- The WSL Android output-path guard rejected an external path and preserved its sentinel file.
- No CI or GitHub Actions were run.

### Limitations
- The Rust monitor combines Android process observations with conservative visual classification of known disconnect, kick, ban, and likely-active screens. It does not prove Roblox server-session health or detect every possible in-app state.
- The APK AccessibilityService remains a separate best-effort component and has no state bridge to the Rust CLI.
- Windows MuMu startup, ADB readiness, reconnect, assignment, and multi-instance orchestration are implemented, but full separate-account Roblox isolation has not been established. A previous test used the same Roblox account in two VMs and produced a Roblox session conflict; do not interpret it as proof of independent-account behavior.
- Roblox authentication remains manual. Automatic login, password entry, CAPTCHA handling, and 2FA automation are not implemented.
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
