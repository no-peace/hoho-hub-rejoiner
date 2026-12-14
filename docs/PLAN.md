# Engineering roadmap

**Purpose:** This file tracks only remaining work. Implemented features are recorded as a baseline, not repeated as unfinished tasks. Every item must be checked against source and verified before being marked complete.

## Product scope and constraints

- Support any Roblox experience; do not hard-code behavior for one game.
- Runtime targets: Android/Termux and a Windows-hosted MuMu Player controller.
- The Android APK is a separate product and is outside this workstream.
- No anti-AFK, macros, synthetic taps/movement, or other gameplay input.
- No CI, GitHub Actions, branches, or pull requests.

## 1. Implemented baseline — not pending work

Source inspection confirms these features already exist:

- Rust CLI commands for setup, validation, configuration display, status, start/profile selection, --target, --all, stop/restart, manual test, logs, paths, version, update, target management, and diagnostics.
- Version-1 JSON config; multiple named profiles; public Place IDs/URLs, private/share links, access-code and Job-ID destinations; validation; secret-safe prompts and redaction; supported legacy config import.
- Android package discovery; pidof and ps -A process detection; package-scoped VIEW-intent launching; absence hysteresis; launch verification; cooldown and exponential backoff; cold-start-only launch accounting.
- Foreground Termux monitor; Ctrl+C; authenticated Unix-domain control socket; cross-session stop; status snapshots; logs; Discord webhook notifications with bounded requests, retry limits, and duplicate suppression.
- Termux installer/uninstaller; Termux-packaged Rust toolchain; release build/version verification; rollback-aware executable replacement; optional managed shell aliases; user-data preservation by default.
- Rust unit tests for configuration, URL handling, profile selection, process matching, command execution, launch accounting, retry timing, webhook validation, and semantic-version ordering.
- Separate Android APK with Accessibility-based disconnect detection and optional explicitly enabled root force-stop.

## 2. Current Windows/MuMu boundary

Implemented scaffold only:
- rejoiner mumu list calls mumu-cli.exe info --vmindex all.
- rejoiner mumu start N requests control --vmindex N launch.
- rejoiner mumu stop N requests control --vmindex N shutdown.
- MuMu CLI lookup supports common paths and HOHO_MUMU_CLI.
- Windows-specific default application-data paths have been introduced.

Not implemented: typed inventory parsing, ADB executable discovery, ADB connection/readiness, profile-to-instance assignments, Windows setup, Windows monitoring, automatic MuMu startup from rejoiner start, per-instance recovery, or Windows stop/restart control.

This distinction is important: main.rs still rejects start outside Termux through platform::is_termux(); monitor.rs calls Android package/process/launch operations; control.rs has a Unix socket implementation and an explicit unsupported non-Unix fallback. The current MuMu commands do not make Windows rejoiner start functional. The MuMu wrapper currently prints raw CLI output and does not confirm emulator boot or ADB readiness.

## 3. Verified MuMu evidence

On the user's Windows 11 / MuMu Player 15 installation:
- VM indexes 0 and 1 were reported as Android Device and Android Device-1.
- Observed ADB endpoints: 127.0.0.1:16384 and 127.0.0.1:16416.
- Both endpoints accepted separately scoped ADB commands.
- ADB root followed by shell id confirmed uid=0(root) on both at that time.
- Roblox PIDs were 2802 on VM 0 and 2419 on VM 1.
- A force-stop was scoped to VM 0. The user reported the other Roblox session was also kicked; both instances used the same Roblox account. Account-session behavior confounds the isolation test. Different-account verification is deferred.
- ADB-port stability after restart is unverified.
- MuMu Copy Info duplicated Android identity properties; do not use IMEI/model/product/device properties as unique instance identifiers.
- Observed ports are not constants. Refresh live MuMu inventory after every start/restart.

See DEVICE-TESTING-AND-MUMU-ADB.md and MUMU-WINDOWS-CONTROLLER.md.

## 4. Priority 0 — platform correctness

- [ ] Split Android/Termux runtime dispatch from Windows host-controller dispatch. Windows start must never enter Android-only monitor code.
- [ ] Mark each command as cross-platform, Android-only, or Windows/MuMu-only; unsupported commands must fail clearly.
- [ ] Audit all Windows-compiled modules: paths, config writes, command runner, doctor, status, monitor, control, update, and logging.
- [ ] Verify and fix config replacement on Windows. config.rs writes a temporary file then calls fs::rename; replacing an existing destination needs explicit Windows testing and a safe atomic-replacement strategy.
- [ ] Define canonical Windows config/data/log/runtime paths. Avoid surprising mixtures of XDG overrides and Windows defaults.
- [ ] Make doctor platform-aware: Windows checks MuMu/ADB; Termux checks Android/Termux commands.
- [ ] Specify and test Windows behavior for status, paths, version, config, setup, and target management.
- [ ] Preserve existing Termux behavior and Unix permissions/control semantics.

**Exit:** Windows can load/save config and run platform-appropriate diagnostics without touching Android-only services; Termux behavior remains intact.

## 5. Priority 1 — MuMu and ADB adapter

- [ ] Discover mumu-cli.exe and the matching ADB executable independently; support explicit path overrides and actionable discovery errors.
- [ ] Parse the actual output of mumu-cli.exe info --vmindex all into typed instance records.
- [ ] Capture sanitized MuMu 15 output fixtures and test valid, empty, malformed, partial, and changed output.
- [ ] Keep stdout, stderr, exit code, elapsed time, and timeout state separate; bound captured output and avoid blindly printing raw command output.
- [ ] Determine the strongest stable MuMu instance identity available. Treat VM index and ADB endpoint as refreshable until their stability is proven.
- [ ] Refresh ADB host/port from live inventory after every launch, restart, or reconnect. Never derive ports from VM indexes or hard-code observed values.
- [ ] Implement ADB connect/device discovery; require the exact selected serial to appear as device before shell operations.
- [ ] Scope every ADB command with -s SERIAL. Refuse ambiguous/unscoped operations when multiple devices exist.
- [ ] Implement bounded readiness stages: MuMu started/ready, ADB connected, Android boot completed, package installed, Roblox process available.
- [ ] Request ADB root only after explicit user configuration; verify each instance with shell id. Empty adb root output is inconclusive.
- [ ] Keep ADB local; do not expose an unauthenticated ADB server to the LAN.

**Exit:** typed inventory and ADB adapter reliably identify and query each selected emulator after cold boot and restart.

## 6. Priority 2 — Windows configuration and setup

- [ ] Add a versioned Windows controller config and explicit migration behavior.
- [ ] Keep a Roblox game profile separate from its emulator assignment. Reuse the existing profile data; do not duplicate private URLs, access codes, or webhook credentials.
- [ ] Add a Windows setup wizard that lists MuMu instances and saved Roblox profiles.
- [ ] Assign profiles to MuMu instances with explicit duplicate-assignment rules.
- [ ] Add an auto-start setting per assignment, controlling whether rejoiner start launches a stopped emulator.
- [ ] Persist a stable MuMu identity, not a port; resolve current VM index and ADB endpoint from live inventory each run.
- [ ] Validate missing/renamed instances, disabled profiles, duplicate assignments, missing packages, unsupported destinations, and invalid paths.
- [ ] Keep private values hidden in prompts, lists, diagnostics, logs, and errors.
- [ ] Add commands to list, assign, unassign, and inspect mappings without manual JSON editing.

**Exit:** a user can map any saved Roblox experience to a discovered MuMu instance and safely review the mapping.

## 7. Priority 3 — automatic MuMu startup in Windows rejoiner start

Target flow:
1. Select a saved profile and resolve its MuMu assignment.
2. Query fresh MuMu inventory.
3. If stopped and auto-start is enabled, launch only the assigned VM.
4. Wait for MuMu readiness with a bounded timeout.
5. Refresh its ADB endpoint and connect to the exact serial.
6. Wait for ADB and Android boot readiness.
7. Confirm the Roblox package is installed.
8. Send the profile's saved destination through a package-scoped Android VIEW intent on that serial.
9. Confirm process appearance; count a cold launch only when the process was absent, the request was accepted, and the process later appears.
10. Enter the monitor for that instance.

- [ ] Implement an orchestration state machine with cancellation, deadlines, and explicit stage states.
- [ ] Never launch Roblox before validating the selected ADB serial.
- [ ] Distinguish VM launch accepted, VM ready, ADB connected, Android booted, Roblox launch accepted, process observed, and actual session health.
- [ ] Avoid duplicate launches when Roblox is already running.
- [ ] Handle launch failure, boot timeout, offline/unauthorized ADB, missing package, rejected intent, process timeout, and cancellation.
- [ ] Ensure failure in one instance cannot redirect commands to another.
- [ ] Preserve current Termux start, --target, and --all behavior.

**Exit:** Windows rejoiner start --target PROFILE can cold-start its assigned MuMu instance, wait for readiness, launch the selected Roblox experience, and begin monitoring without manual emulator startup.

## 8. Priority 4 — independent multi-instance monitor

- [ ] Reuse the existing recovery state-machine concepts while separating Android command execution from host orchestration.
- [ ] Maintain independent process state, launch count, cooldown, retry/backoff, last error, timestamps, and logs per instance.
- [ ] Support multiple assigned MuMu instances concurrently without cross-instance state leakage.
- [ ] Scope process detection, launch, force-stop, package checks, and root requests to the exact ADB serial every time.
- [ ] Implement per-instance stop/restart and global controller shutdown.
- [ ] Stopping Rejoiner should leave MuMu running by default; emulator shutdown is a separate explicit action.
- [ ] Recover from emulator closure, ADB disconnect/server restart, VM restart, changed ports, and Windows sleep/resume.
- [ ] Bound retries and prevent rapid restart loops.
- [ ] Add a Windows-native controller lock and authenticated local control channel; do not assume Unix sockets work on Windows.
- [ ] Persist status atomically; distinguish stale snapshots from a live monitor.
- [ ] Add per-instance logs with secret redaction.

**Exit:** two or more instances can be monitored concurrently; actions and failures in one instance cannot affect another controller's state.

## 9. Priority 5 — shared infrastructure fixes

These are review items to investigate and test, not claims that every issue is already reproduced.

- [ ] Review command::run for bounded stdout/stderr capture, child-process-tree termination, pipe-reader completion, and timeout behavior on Windows and Unix.
- [ ] Test a child that spawns a descendant which keeps output pipes open after the parent exits or is killed.
- [ ] Review config temp-file naming, cleanup, replacement, and preservation of the previous config on failed writes.
- [ ] Make diagnostic reports and status writes consistently atomic and restrictive where supported.
- [ ] Add log rotation size limits and robust handling of partial/corrupt status snapshots.
- [ ] Review URL parsing, control characters, Unicode/profile-name normalization, and schema migration.
- [ ] Add explicit schema migrations before introducing Windows assignments; never silently reinterpret schema version 1.
- [ ] Review webhook response-size limits, rate-limit handling, duplicate suppression, and failure observability without exposing URLs.
- [ ] Review update-check behavior for malformed releases, prereleases, rate limits, and API errors.
- [ ] Keep subprocess calls argument-based; never interpolate profile data into shell command strings.
- [ ] Propagate cancellation through startup and monitoring.

## 10. Priority 6 — tests and manual verification

No CI or GitHub Actions. Use local builds and manual device verification only.

- [ ] Unit-test MuMu parsing with sanitized fixtures from the installed MuMu 15.
- [ ] Test instance identity, duplicate assignments, serial selection, offline/unauthorized devices, readiness timeouts, and port changes.
- [ ] Add fake MuMu/ADB executables for orchestration tests without real emulators.
- [ ] Add Windows tests for path discovery, config replacement, process timeouts, controller locking, and shutdown.
- [ ] Preserve existing Rust tests and manually test Termux install/setup/start/stop/restart/update/uninstall.
- [ ] Verify mumu list/start/stop on MuMu 15, including inventory changes and exit behavior.
- [ ] Verify one-instance automatic startup before multi-instance testing.
- [ ] Repeat two-instance process isolation with different Roblox accounts; the same-account kick test is inconclusive.
- [ ] Test ADB endpoint refresh after MuMu cold restart and ADB server restart.
- [ ] Test multiple profiles and different Roblox experiences.
- [ ] Record exact toolchain, commands, results, and remaining limitations.

## 11. Priority 7 — documentation and release

- [ ] Keep README claims aligned with actual platform and command support.
- [ ] Document separate Android/Termux and Windows/MuMu installation/setup.
- [ ] Document Windows config, assignments, auto-start policy, ADB discovery, recovery, and troubleshooting.
- [ ] Update MUMU-WINDOWS-CONTROLLER.md, CONFIGURATION.md, TROUBLESHOOTING.md, and DEVELOPMENT.md as behavior lands.
- [ ] Keep APK documentation separate and state its Accessibility limitations.
- [ ] Update changelog/version metadata when implementation changes warrant it.
- [ ] Never describe process presence as session health or launch acceptance as a successful game join.
- [ ] Do not claim multi-instance isolation until the separate-account test succeeds.

## 12. Non-goals and invariants

- No APK rewrite or APK feature expansion in this workstream.
- No anti-AFK, macros, synthetic taps, movement, or gameplay automation.
- No game-specific assumptions.
- No hard-coded ADB ports, VM-index-to-port formula, or copied Android identifiers as instance IDs.
- No unauthenticated LAN ADB exposure.
- No automatic emulator shutdown when stopping the monitor unless explicitly requested.
- No CI, GitHub Actions, branches, or pull requests.
- Never log private server URLs, access codes, or webhook credentials.

## 13. Technical references

- MuMu Player developer essentials / ADB manual: https://www.mumuplayer.com/help/win/developers-essentials-manual.html
- Android Debug Bridge documentation: https://developer.android.com/tools/adb — multiple connected devices require explicit -s SERIAL targeting.
- MuMu CLI syntax in this project is recorded in MUMU-WINDOWS-CONTROLLER.md and was tested on the user's MuMu Player 15 installation.

## Working rules

Work in small verified stages. Inspect current source before each implementation phase. Update documentation alongside behavior. Code being written is not completion: require a successful local build and relevant manual/device test.