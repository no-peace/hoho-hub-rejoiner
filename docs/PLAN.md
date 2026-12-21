# Engineering roadmap

**Status date:** 2026-12-20
**Purpose:** Remaining work only. Implemented features are baseline, not pending tasks.
**Product map:** [README](../README.md) · [Architecture](ARCHITECTURE.md) · [Runtime modes](MODES.md)
**Working rule:** Verify source and tests before changing status.

## Latest verification — 2026-12-20

After recovery-restart preservation, package-scoped UI classification, setup secret redaction, ADB stale-offline reconnect hardening, and `build-release.ps1` SHA-256 fallback:
- `cargo fmt --check` passed.
- `cargo check --locked --all-targets` passed.
- `cargo test --locked` passed — 129 passed, 0 failed.
- `cargo clippy --locked --all-targets -- -D warnings` passed.
- Full release bundle built in `dist/release` (`rejoiner-windows-x86_64.exe` + all 4 Android ABIs via `scripts/build-android-wsl.sh` + combined `SHA256SUMS.txt`).
- Live MuMu Android 15 verification on VM 0 (`Main Account`): cold launch, visual state progression (`Unknown` → `Loading` → `Likely inside a Roblox experience`), controlled `am force-stop` crash recovery, `adb logcat-probe` (`--pid` and `-t` advertised; 14,961 bytes read and discarded), transient Wi-Fi/ADB disappearance (`device unavailable`, no false shutdown), and graceful `rejoiner stop`.
- Live two-VM process isolation test (`start --all` on VM 0 + VM 2/`VM3`, VM 1 untouched): force-stopping Roblox on VM 2 recovered only VM 2 (`launches: 1 → 2`, PID replaced) while VM 0's Roblox PID and launch count remained unchanged. Because `VM3` is a clone of VM 0, separate-account session isolation remains to be verified with two distinct Roblox accounts.
- `git diff --check` passed. No CI or GitHub Actions were run.

## Product scope and constraints

**Recovery-first direction update (2026-12-17):** Windows + MuMu is the first release priority. Rejoiner must recover Roblox process crashes and explicit disconnects, distinguish kicks from bans, stop only the affected MuMu VM on a confirmed ban or repeated kicks, and notify. A successful launch request is the recovery action; positive gameplay-HUD classification and server-join verification are not release requirements. Do not describe an accepted launch as proof of server connectivity. See [Windows + MuMu recovery-first release plan](WINDOWS-MUMU-RECOVERY-RELEASE-PLAN.md) for the new release tracks and acceptance tests.

- Support any Roblox experience; do not hard-code one game.
- Android/Termux is the established local runtime.
- Windows is the host controller for MuMu instances and explicit ADB devices.
- The Android APK is a separate product. APK work is out of scope unless explicitly requested.
- No CI, GitHub Actions, or required PR workflow.
- No anti-AFK, macros, synthetic taps/movement, or gameplay input.
- No credential harvesting, cookie extraction, session injection, CAPTCHA bypass, or automated 2FA.
- Do not require positive session-health or server-join verification to complete a recovery action. Launch acceptance is not proof of a server join.

## Implemented baseline

### Rust CLI / Android Termux
- CLI, guided setup, profile picker, target management, configuration validation, status, doctor, logs, update check, and version commands.
- Versioned JSON config and supported legacy import.
- Public Place IDs/game URLs, private/share links, and access-code profiles.
- Local Android package/process detection and package-scoped launch requests; package-manager/process-list failures are surfaced as device errors instead of false absence.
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
- Startup flow that allows up to five minutes for player/Android/ADB readiness, retries transient inventory failures, and treats a timed-out launch CLI request as ambiguous rather than proof of failure. Readiness timeout never shuts down the VM.
- ADB endpoint refresh/reconnect after transient transport failures.
- Separate backend and monitor runtime per account; `start --all` requires distinct device assignments.
- Authenticated Windows local monitor control and graceful stop.
- Safe handling of ambiguous launch outcomes: a potentially accepted launch is not blindly repeated.
- The former Windows Credential Manager username/password storage feature has been removed. Roblox sign-in remains manual.

### Separate Android APK
- Accessibility-based best-effort disconnect phrase/reconnect control observation.
- Optional root force-stop, disabled by default.
- Independent APK lifecycle and version.

## Remaining work

### Priority 0 — secret handling and login-state recovery
- [x] Remove optional Roblox username/password collection and persistence; retain only read-only login UI inspection.
- [x] Implement Windows-only, read-only login UI inspection with bounded temporary XML capture, in-memory parsing, cleanup, and zeroizing buffers.
- [x] Add synthetic fixtures for login form, challenge, network error, likely-authenticated UI, generic Play label, wrong package, and malformed/oversized XML.
- [x] Fail closed to `Unknown` when package identity or strong UI indicators are missing. The command is not connected to monitor decisions.
- [ ] Validate the classifier against known real Roblox logged-out, logged-in, CAPTCHA/2FA, loading, and network-error screens before relying on it for automated recovery.
- [ ] Keep login user-controlled. No automatic password typing, CAPTCHA bypass, or 2FA automation.

### Priority 0 — actual Roblox experience-session detection

- [x] Add a distinct read-only UI classification for explicit Roblox Error 277 / lost-game-server disconnect messages and network-error dialogs, with generic-disconnect false-positive tests.
- [x] Validate live MuMu Android 15 display selection: Roblox was focused on logical display 2 while the launcher was on display 0; capture the Roblox display by its physical SurfaceFlinger ID rather than assuming the default display.
- [x] Implement bounded temporary screenshot capture and Windows-native OCR, with UIAutomator as a fallback when OCR cannot establish a state. Raw screenshots, hierarchy XML, and OCR text are not retained or logged.
- [x] Add a structured visual observation to monitor status, keeping process state separate from likely active, loading, network-error, explicit disconnect, and Unknown UI evidence.
- [x] Run visual probes asynchronously every 15 seconds, independently of the fast process poll; expire stalled probes and observations to Unknown after 45 seconds.
- [x] Bound visual probe concurrency to one in-flight worker per target; retain timed-out workers until they finish and discard late results instead of spawning replacements.
- [x] Invalidate in-flight visual observations when a device/ADB error interrupts monitoring; discard the eventual result and require a fresh probe after device recovery.
- [x] Prevent non-interactive `restart` from stopping the active monitor before the account picker can be opened.
- [x] Exercise the Windows CLI command groups and profile-management flows against the release candidate; record scope and exclusions in `docs/CLI_QA.md`.
- [x] Rebuild the local Windows download artifact and verify its SHA-256 manifest; replace the stale `dist/release` executable.
- [x] Apply the configured exponential retry backoff after the loading grace period when an accepted session rejoin does not restore the experience; only clear the session retry deadline after a stable active observation.
- [x] Add two-observation disconnect hysteresis; loading, backgrounding, Unknown, stale results, and device/ADB errors do not trigger session recovery.
- [x] Live-test repeated transitions on MuMu Android 15 with Blox Fruits: likely active → Error 1026 network-disconnect UI → automatic monitor rejoin request → loading → likely active. The process remained alive, so this did not increment the cold-start counter.
- [ ] Validate the generic gameplay classifier and disconnect UI across several unrelated Roblox experiences and additional Android/MuMu versions.
- [x] Add sanitized OCR regression fixtures for Home, login, challenge, loading, network errors, explicit disconnects, and generic active experiences without storing raw screen text. Require at least two independent gameplay/HUD markers plus sufficient non-generic content before classifying an experience as likely active.
- [ ] Measure false-positive/false-negative behavior over longer monitoring sessions before treating visual activity as authoritative server health.

### Priority 1 — Windows/MuMu verification
- [x] Run Windows local formatting, check, test, and Clippy gates for the login inspection implementation.
- [x] Run a clean Windows release build before publishing a release.
- [x] Validate MuMu inventory parsing against fresh sanitized output from the installed MuMu version.
- [x] Test start/stop/readiness/reconnect on each selected VM without using guessed endpoints.
- [ ] Test two different Roblox accounts on two different VMs before claiming account/session isolation. (Process isolation across VM 0 and VM 2 passed on 2026-12-20; distinct-account testing remains.)
- [x] Test device disappearance and recovery while monitoring; confirm no cross-device command leakage.

### Priority 2 — Termux regression
- [ ] Re-run installation, setup, monitor, stop/restart, update, and uninstall flows on a real Termux device.
- [ ] Verify package/process visibility and launch behavior on current Android versions.
- [ ] Establish Windows release signing/reputation strategy. SHA-256 checksums verify artifact integrity against the published checksum file, but do not establish publisher identity; the current Windows executable is unsigned and may receive SmartScreen reputation warnings.
- [ ] Record battery/background constraints and root/no-root behavior accurately.

### Priority 3 — reliability and release
- [ ] Add fake ADB/MuMu command fixtures for failure, timeout, endpoint-change, and cancellation scenarios where valuable.
- [ ] Review Windows ACLs for configuration, logs, and runtime files.
- [x] Redact private-server URLs, access codes, and Job IDs from the profile picker, `target list`, and `config show`; add a regression test. Continue reviewing logs and diagnostics for secret leakage.
- [ ] Verify installer upgrade/rollback and checksum handling for each published architecture.
- [ ] Complete release gates in [RELEASING.md](RELEASING.md).

The PID-scoped logcat review confirms the AOSP semantics of `--pid`, `-t`, `-T`, and `-m`. A diagnostic-only `rejoiner adb logcat-probe SERIAL PACKAGE` command checks advertised option support, reads a bounded recent tail for the current PID, checks that the PID did not change during the read, and discards raw output. Runtime access on MuMu Android 15 was verified on 2026-12-20 against VM 0 (`--pid` and `-t` advertised; 14,961 bytes captured and discarded cleanly). The probe does not parse session markers and is not connected to monitor or recovery. The detailed Android foreground, UI hierarchy, network-counter, and PID-scoped logcat signal review is documented in [Session-health signal research](SESSION-HEALTH-RESEARCH.md). The foreground package probe is diagnostic only; no new session-health signal is wired into automatic recovery.

## Verification record at this snapshot

The latest local Windows verification, after bounded subprocess capture and MuMu startup-wait hardening, passed:
- `cargo fmt --check`
- `cargo check --locked`
- `cargo test --locked` — 86 passed, 0 failed
- `cargo clippy --locked -- -D warnings`
- `git diff --check`

The working tree was clean and synchronized with `origin/main` (`0 0`). No MuMu instance was started during this code-only verification.

Configuration responsibilities are now split into `schema.rs`, `validate.rs`, `migrate.rs`, and `wizard.rs`; `config.rs` is reduced to persistence orchestration and public exports. CLI parsing/dispatch now lives in `cli.rs`, command handlers and related profile orchestration live in `commands.rs`, and `main.rs` is only the crate entrypoint/module list. ADB login inspection now prefers the top-display focused root task, then top-resumed/resumed activity, with focused-window evidence as a fallback; this handles MuMu Android 15 multi-display output where the launcher can precede Roblox in the activity dump. It skips UIAutomator unless the configured Roblox package is positively identified as foreground, including when the foreground result is unavailable. A live VM 0 fixture exposed and corrected the first-match bug. Post-fix foreground detection correctly identified `com.roblox.client`; UIAutomator produced a valid six-node Roblox hierarchy despite exit code 139, but the structural classifier returned `Unknown` because no login/challenge/network/authenticated-navigation/loading markers were exposed. This is an honest unresolved state, not evidence of logout or login. Added a synthetic regression fixture matching the sanitized six-node generic alert shape; it must remain `Unknown` unless stronger state evidence appears. A sanitized Settings control also produced valid XML with exit code 139, confirming the code must trust bounded file validation rather than the process exit code. SurfaceFlinger exposed a Roblox `SurfaceView`, but that alone does not distinguish Home/lobby from an active experience. This is a read-only foreground-app preflight, not proof that Roblox is in an experience and is not connected to monitor recovery. The read-only login UI classifier now preserves node-level text, resource IDs, class, password/clickable flags, and parent relationships; login detection requires the sign-in control and password-bearing fields to share a UI parent. Synthetic tests cover structural login/challenge evidence, unrelated login-word false positives, and controls split across unrelated containers. Real Roblox screen fixtures remain unvalidated. The monitor tests verify snapshot change/heartbeat cadence and a 25-second continuous healthy-process stability gate before clearing consecutive failures. The update verifier now computes SHA-256 with the streaming pure-Rust `sha2` crate on every platform, with known-vector tests for normal and empty input; no `sha256sum` or `certutil.exe` subprocess is needed. The Termux installer now reads a flat `updates/stable.env` file instead of extracting JSON with `sed`; a unit test checks that the flat and JSON manifests stay synchronized. A shared `ps` parser now examines only the process-name column and requires an exact primary-package match; secondary-only processes and argument-only mentions no longer count as Roblox running. Android local package/process probe failures propagate as device errors. When a Termux process-visibility probe indicates that PID 1 metadata is hidden, an unobserved process is treated as unavailable rather than absent; the doctor emits a warning. This is a conservative heuristic, not a full visibility guarantee. The terminal dashboard remains on its one-second refresh cadence. The Termux installer now validates manifest schema/channel, refuses a disabled stable channel, and attempts to restore the previous executable if installation exits before commit. Both shell scripts passed syntax validation; the disabled-channel behavior was reviewed against the current manifest (`enabled: false`) but the installer was not run against a live release.

Previous live command smoke test (2026-12-17): VM 0 was started for `rejoiner login status "Main Account"`, which returned `Unknown` without exposing UI text. VM 0 was stopped afterward, and final MuMu inventory showed VM 0 and VM 1 stopped. ADB retained an offline transport row after shutdown; this is not a running VM. The test did not validate a known Roblox login screen. A later read-only `rejoiner mumu list` inventory check confirmed VM 0 and VM 1 remained stopped; no instance was started for the foreground-preflight or classifier changes.

No MuMu instance was started during the latest code verification. The earlier startup probe was followed by an explicit manual shutdown of VM 0 after the readiness check failed to establish ADB readiness. That cleanup was not performed by the startup-wait code. The next runtime test must leave the VM running throughout its boot period and must not issue shutdown on timeout or inconclusive ADB state; stop only after the test is complete and only when explicitly authorized. No CI or GitHub Actions were run.
- `git status --short --branch` — clean
- `git rev-list --left-right --count HEAD...origin/main` — `0 0`

This is a source/build/test record, not a claim that Roblox server-session behavior or separate-account MuMu isolation was verified.

## Non-goals and invariants

- No APK rewrite in the Windows/login-recovery workstream.
- No game-specific logic.
- No hard-coded ADB ports or VM-index-to-port formulas.
- No unauthenticated LAN ADB.
- No automatic MuMu shutdown when the monitor stops unless explicitly requested.
- No gameplay macros, anti-AFK, synthetic input, or security-control bypass.
- No CI/GitHub Actions.
- Never log passwords, private links, access codes, session tokens, or webhook URLs.
