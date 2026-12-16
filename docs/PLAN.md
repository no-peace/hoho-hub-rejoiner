# Engineering roadmap

**Status date:** 2026-12-17
**Purpose:** Remaining work only. Implemented features are baseline, not pending tasks.
**Product map:** [README](../README.md) · [Architecture](ARCHITECTURE.md) · [Runtime modes](MODES.md)
**Working rule:** Verify source and tests before changing status.

## Product scope and constraints

- Support any Roblox experience; do not hard-code one game.
- Android/Termux is the established local runtime.
- Windows is the host controller for MuMu instances and explicit ADB devices.
- The Android APK is a separate product. APK work is out of scope unless explicitly requested.
- No CI, GitHub Actions, or required PR workflow.
- No anti-AFK, macros, synthetic taps/movement, or gameplay input.
- No credential harvesting, cookie extraction, session injection, CAPTCHA bypass, or automated 2FA.
- Process presence is not session health; launch acceptance is not join success.

## Implemented baseline

### Rust CLI / Android Termux
- CLI, guided setup, profile picker, target management, configuration validation, status, doctor, logs, update check, and version commands.
- Versioned JSON config and supported legacy import.
- Public Place IDs/game URLs, private/share links, and access-code profiles.
- Local Android package/process detection and package-scoped launch requests.
- Launch verification, repeated absence checks, cooldowns, exponential backoff, and bounded failure handling.
- Foreground monitoring, graceful shutdown, authenticated local control, status snapshots, and operational logs.
- Optional Discord notifications with bounded delivery and duplicate suppression.
- Termux installer/uninstaller and verified binary replacement.

### Windows / MuMu / ADB
- MuMu CLI discovery and typed inventory parsing with VM-to-endpoint identity.
- MuMu list/start/stop and live endpoint inspection.
- Windows Doctor checks for MuMu inventory, ADB state, assignments, and Roblox package presence.
- Account-to-VM assignment UI and deterministic default assignment for unassigned accounts.
- Duplicate VM assignment prevention and preservation of explicit ADB serial assignments.
- Startup flow that waits for player/Android/ADB readiness within bounded deadlines.
- ADB endpoint refresh/reconnect after transient transport failures.
- Separate backend and monitor runtime per account; `start --all` requires distinct device assignments.
- Authenticated Windows local monitor control and graceful stop.
- Safe handling of ambiguous launch outcomes: a potentially accepted launch is not blindly repeated.
- Windows Credential Manager set/status/remove commands for optional credentials. Retrieval is not connected to login recovery.

### Separate Android APK
- Accessibility-based best-effort disconnect phrase/reconnect control observation.
- Optional root force-stop, disabled by default.
- Independent APK lifecycle and version.

## Remaining work

### Priority 0 — secret handling and login-state recovery
- [x] Harden the currently implemented credential retrieval foundation: password buffers use `Zeroizing<String>`, the `SecretString` and `RobloxCredentials` debug representations redact contents, and UTF-16 password buffers are zeroized on drop. This is best-effort process-memory hygiene, not a guarantee that every OS/runtime copy is erased. Keep retrieval short-lived and do not connect it to sign-in until the UI-state and user-consent design is validated.
- [ ] Implement login-state classification independently of password entry: logged-in, logged-out, challenge required, loading, network error, unknown. The 2026-12-17 MuMu Android 15 UIAutomator experiment produced readable XML despite non-zero exit codes, but did not provide a reliable authenticated-state signal; see [MuMu tooling research](MUMU-TOOLING-RESEARCH.md).
- [ ] Use sanitized synthetic UI hierarchy fixtures; do not save raw UI dumps or screenshots containing personal data.
- [ ] Fail closed on unknown state; never resume monitoring as authenticated without a positive signal.
- [ ] Keep login user-controlled. No automatic password typing, CAPTCHA bypass, or 2FA automation.

### Priority 1 — Windows/MuMu verification
- [ ] Run a clean Windows release build and all local Cargo gates after the next implementation batch.
- [ ] Validate MuMu inventory parsing against fresh sanitized output from the installed MuMu version.
- [ ] Test start/stop/readiness/reconnect on each selected VM without using guessed endpoints.
- [ ] Test two different Roblox accounts on two different VMs before claiming account/session isolation.
- [ ] Test device disappearance and recovery while monitoring; confirm no cross-device command leakage.

### Priority 2 — Termux regression
- [ ] Re-run installation, setup, monitor, stop/restart, update, and uninstall flows on a real Termux device.
- [ ] Verify package/process visibility and launch behavior on current Android versions.
- [ ] Record battery/background constraints and root/no-root behavior accurately.

### Priority 3 — reliability and release
- [ ] Add fake ADB/MuMu command fixtures for failure, timeout, endpoint-change, and cancellation scenarios where valuable.
- [ ] Review Windows ACLs for configuration, logs, and runtime files.
- [x] Redact private-server URLs, access codes, and Job IDs from the profile picker, `target list`, and `config show`; add a regression test. Continue reviewing logs and diagnostics for secret leakage.
- [ ] Verify installer upgrade/rollback and checksum handling for each published architecture.
- [ ] Complete release gates in [RELEASING.md](RELEASING.md).

## Verification record at this snapshot

The latest recorded full local Windows code verification remains the credential-vault implementation check (55 tests passed). During the 2026-12-17 MuMu tooling research, `cargo run --locked -- mumu start 0` and `cargo run --locked -- mumu stop 0` compiled/executed successfully and VM 0 was returned to stopped state; VM 1 remained stopped. ADB package/process/UI inspection was performed on VM 0. This is a focused live device experiment, not a full Cargo test/lint run or a successful login-state classification. Documentation edits themselves do not constitute new code verification. The previously recorded local Windows check passed:
- `cargo fmt --check`
- `cargo check --locked`
- `cargo test --locked` — 55 passed, 0 failed
- `cargo clippy --locked -- -D warnings`
- `git diff --check`
- `git status --short --branch` — clean
- `git rev-list --left-right --count HEAD...origin/main` — `0 0`

This is a source/build/test record, not a claim that the current MuMu instances were online or that separate-account Roblox behavior was verified in this run. No CI was run.

## Non-goals and invariants

- No APK rewrite in the Windows/login-recovery workstream.
- No game-specific logic.
- No hard-coded ADB ports or VM-index-to-port formulas.
- No unauthenticated LAN ADB.
- No automatic MuMu shutdown when the monitor stops unless explicitly requested.
- No gameplay macros, anti-AFK, synthetic input, or security-control bypass.
- No CI/GitHub Actions.
- Never log passwords, private links, access codes, session tokens, or webhook URLs.
