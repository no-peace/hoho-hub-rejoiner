# Rejoiner Rust Rewrite — Product and Engineering Specification

**Status:** Requirements baseline; implementation not started  
**Scope:** Rust Termux CLI replacing the Python runtime. The Android APK remains a separate application, but an optional accessibility bridge may be used for reliable UI-state detection.  
**Command name:** `rejoiner`  
**CI policy:** Do not add, trigger, or rely on GitHub Actions/CI. Verify locally and on real Termux devices.

This document is the implementation contract. Update it in the same change whenever code, behavior, configuration, dependencies, installation, or supported capabilities change. Every implementation change must record **what changed, why, how it works, verification performed, and remaining limitations** in the relevant docs and the changelog.

## 1. Product goals

Rebuild the existing Python Termux tool as a polished, low-overhead Rust CLI for Roblox on Android. It must support any Roblox experience, not only Blox Fruits.

Priorities, in order:

1. Correctly detect disconnection and kick states, including cases where Roblox remains open.
2. Recover without repeatedly launching an already-running Roblox process.
3. Make setup, status, diagnostics, and troubleshooting understandable to beginners.
4. Detect and report whether Termux and the Android environment are configured adequately.
5. Make every joining/recovery behavior explicitly configurable, with safe defaults and validation.
6. Keep resource usage low and avoid needless process creation or screen polling.
7. Preserve user configuration and provide safe upgrades/migration from the Python version.

Anti-AFK is explicitly out of scope. Remove it from the Rust design, wizard, configuration, status, documentation, and migration output. Do not send synthetic gameplay input.

## 2. Command interface and shell setup

The binary and all documented commands use the name `rejoiner`:

- `rejoiner` — polished help/overview and first-run guidance.
- `rejoiner setup` — interactive setup and configuration editor.
- `rejoiner start` — foreground monitoring by default.
- `rejoiner stop` — request a graceful stop of the active monitor from a second Termux session; foreground monitoring remains the default.
- `rejoiner restart` — restart only when a safely controllable instance is active; never silently daemonize.
- `rejoiner status` — detailed current status and a clear explanation of how to stop.
- `rejoiner status --json` — stable machine-readable status.
- `rejoiner doctor` — inspect Termux/device readiness, show PASS/WARN/FAIL results, and save a timestamped redacted report automatically. No separate diagnose command is required.
- `rejoiner config validate` — validate the complete configuration.
- `rejoiner config show` — show redacted effective configuration.
- `rejoiner test` — validate a target and optionally perform an explicitly confirmed launch test.
- `rejoiner logs` — show recent logs, with follow mode optional.
- `rejoiner version` — version and build information.
- `rejoiner update` — safe update path when implemented.

The foreground command owns the terminal. Ctrl+C is the default, visible, and recommended stop method. The dashboard must also explain that the user can open a **second Termux session** and run `rejoiner stop` to request a graceful stop without returning to the first session. Implement this with a private, authenticated local control socket and single-instance lock; validate socket ownership and recover stale sockets safely. Never signal an arbitrary PID based only on a stale PID file. Do not make the foreground monitor daemonize implicitly.

Background mode may be added later as an explicit opt-in, but it is not the default and must reuse the same authenticated control protocol.

### Optional, user-configurable shell aliases

The installer must put the executable in Termux's `$PREFIX/bin`, which is normally already on PATH. Users can therefore type `rejoiner start` without `./`, aliases, or changing directory. Do not add aliases or edit shell startup files by default.

Offer an optional alias setup flow and let users choose, rename, change, or remove their shortcuts later. Before writing any alias, perform a collision check:

- Reject names that resolve to an existing executable or command anywhere on the active PATH, including commands outside the current directory.
- Reject shell built-ins, reserved keywords, functions, and aliases already discoverable from the supported shell configuration.
- Check for duplicate names inside Rejoiner's own managed alias block and across the startup files being considered.
- Treat names case-sensitively, validate shell identifier/alias syntax, and reject empty names, whitespace, metacharacters, and unsafe command fragments.
- Never overwrite, shadow, or silently replace another program, user alias, function, or built-in. If a collision exists, explain what owns the name and ask the user to choose another.
- Do not evaluate arbitrary shell startup files merely to discover aliases. Where dynamically-created aliases/functions cannot be inspected safely from the installer subprocess, explain that limitation, perform the available checks, and require a post-reload `command -v`/shell-resolution verification before reporting setup complete. Prefer failing closed over claiming uniqueness without evidence.
- Back up every file before editing, write one clearly marked managed block, make updates idempotent, and remove only Rejoiner's own block during uninstall. Preserve all user content outside that block.
- Re-check collisions whenever an alias is added or changed, not only during initial installation.

Alias setup is opt-in and requires explicit confirmation before shell startup files are changed. Support Bash, Zsh, and Fish with shell-appropriate syntax. The standard `rejoiner` command must remain fully usable without aliases.

## 3. Modern terminal experience

Use a restrained, modern terminal UI:

- Clear product header, version, and concise one-line state.
- Consistent status symbols and colors, but always provide readable text and a no-color mode.
- Detect terminal interactivity and color support; never emit escape sequences into redirected output or JSON.
- Use a compact live dashboard with stable sections, not a full-screen redraw every tick.
- Show meaningful phase updates: preflight, checking device, detecting Roblox, observing UI, classifying state, waiting, recovery, launch verification, backoff, and stopped.
- Use a spinner/progress indicator only for operations that actually take time.
- Keep logs readable and timestamped. Do not print secrets.
- Respect narrow terminal widths and provide a plain mode for screen readers or pipes.
- On errors, show the reason, likely fix, and a command the user can run next.
- Status must remain useful if the monitor is stopped or the terminal is reopened.

The UI must distinguish **detected**, **attempted**, **accepted by Android**, **process started**, and **join/disconnect state verified**. Never label an intent accepted as a successful join.

## 4. Termux and device preflight

On first run, setup, and on-demand `doctor`, inspect the environment. Do not assume Termux is correctly installed merely because the binary runs.

Check and report, where available:

### Termux installation
- Confirm Termux environment variables and expected prefix/home paths.
- Resolve the actual executable path and verify it is writable/executable.
- Detect Termux version and package manager availability.
- Identify likely distribution/source mismatches when evidence is available; explain that Termux and add-ons should come from a compatible source.
- Check package database health with read-only queries first; do not run package upgrades silently.
- Check installed required packages and commands.
- Check whether `termux-api` commands exist and whether the companion Termux:API app is installed/usable where detectable.
- Check optional Termux:Boot availability only when the user enables boot startup.
- Check storage permission state without requesting it automatically.
- Check free storage and writable config/log/report directories.
- Check architecture/ABI and executable compatibility.

### Android device
- Device manufacturer/model when accessible, Android release, SDK level, ABI/architecture.
- Roblox package installation and package identifier(s).
- Available memory/storage information where accessible.
- Root binary presence and actual granted UID-0 capability as separate facts.
- Availability and permission outcomes for `am`, `pm`, `pidof`, `ps`, `dumpsys`, `logcat`, `uiautomator`, and other required commands.
- Network reachability to Roblox-related endpoints only when explicitly tested; distinguish DNS, TLS, and HTTP failures.
- Battery optimization/background restriction guidance. Do not claim to read a setting if Android does not expose it to Termux.
- Wake-lock command and Termux:API capability where installed.
- Android child-process restrictions / phantom-process limitations where relevant, with instructions rather than unsafe automatic setting changes.

### Diagnostic report file
`rejoiner doctor` creates a timestamped report under the Rejoiner private report directory and prints the exact saved path. Support text and JSON report formats. The report is generated automatically as part of doctor; it is not a separate required command.

The report should include the checks above, command availability, versions, capability results, and actionable recommendations. It must:
- Never include webhook URLs, access codes, private-server links, tokens, passwords, or raw environment dumps.
- Redact account/device identifiers and private paths where not needed.
- Record each check as PASS, WARN, FAIL, or NOT AVAILABLE, with evidence and a recommended fix.
- Be generated locally without uploading automatically.
- Ask before sharing or uploading a report.
- Be useful even when some checks fail.

Do not silently install packages or alter Android settings from `doctor`. The installer may install declared build/runtime prerequisites after showing the planned package list and obtaining the normal user confirmation.

## 5. Roblox target and joining configuration

Support any Roblox experience and multiple configured Roblox app packages/instances where the Android environment exposes them.

Provide a guided wizard plus a complete validated configuration schema. Keep defaults safe and explain every advanced setting. Configuration should cover:

### Targets and package profiles
- Friendly profile name.
- Android Roblox package ID (validate package-name syntax; allow user-specified variants).
- Enabled/disabled state.
- Place ID.
- Private server/share URL.
- Optional server/job instance ID when supported by the selected launch format.
- Optional access code where applicable.
- Target priority and per-profile retry policy.
- Multiple profiles, monitored sequentially by default.

Validate supported Roblox URL schemes/hosts and parse known launch parameters. Do not assume every legacy deep link is still supported. Prefer current Roblox share/join links when available. Never log full private URLs or access codes.

### Monitoring and detection
- Detection mode: auto (recommended), process-only fallback, UI/accessibility bridge, optional OCR if supported, and root-assisted options only where verified.
- Health polling interval and adaptive polling bounds.
- UI scan/event debounce and maximum scan frequency.
- Disconnect/kick text signatures, case/locale behavior, and user-editable custom signatures.
- Confirmation threshold (e.g. repeated consistent signals) to prevent false positives.
- Loading/teleport grace period.
- Unknown-state timeout and action policy.
- Foreground/background behavior and whether to pause when the user switches apps.
- Per-profile enable/disable and target selection.

### Recovery policy
- Action for confirmed disconnect screen.
- Action for confirmed kick/error screen.
- Action when the Roblox process has exited.
- Whether to relaunch only the configured experience or first return to Roblox home.
- Root force-stop preference, only if actual root permission is verified.
- Non-root behavior must not pretend it can force-stop another app.
- Retry cooldown, maximum consecutive failures, exponential backoff, maximum backoff, jitter, and manual pause.
- Maximum recovery attempts per time window and an emergency stop threshold.
- Post-launch process verification timeout and UI verification timeout.
- Recovery confirmation behavior (automatic vs ask before action).
- Per-profile independent counters and last-action history.

### Notifications and observability
- Optional Discord webhook, validated and stored with restrictive permissions where possible.
- Notification events: disconnect, kick, recovery started, process launched, recovery failed, recovered/healthy, repeated failures, stopped.
- Rate limits, deduplication, summary interval, and mention suppression.
- Local log level, retention, and export options.
- Optional update checks, disabled or conservative by default; never block monitoring on an update check.

### Removed features
Anti-AFK must not exist in the Rust code or effective configuration. Migration should discard the legacy anti-AFK option and explain that it was intentionally removed.

## 6. Disconnect and kick-screen detection — critical research track

Process existence alone is insufficient: Roblox may keep its process alive while a disconnect or kick dialog is displayed. Detection must combine independent signals and explicitly report confidence.

### State model
Implement an explicit per-profile state machine, at minimum:
- `APP_CLOSED`
- `APP_STARTING`
- `ROBLOX_HOME_OR_MENU`
- `EXPERIENCE_LOADING`
- `IN_EXPERIENCE` (only when supported evidence exists)
- `DISCONNECTED_SCREEN`
- `KICKED_OR_ERROR_SCREEN`
- `UNKNOWN`
- `RECOVERING`
- `BACKOFF`

The engine must not infer `IN_EXPERIENCE` solely from a running process. Every state should carry evidence, confidence, timestamp, and source.

### Detection source evaluation
1. **Accessibility bridge (preferred for non-root UI text):** Android's AccessibilityService can receive UI events and inspect accessible text/nodes when the service has the required user-granted capability. The existing APK implementation is a candidate to evolve into an optional companion/bridge. The Rust CLI can communicate with it through a narrowly scoped localhost socket or another documented IPC channel. The bridge must expose only the minimum state/signature evidence needed, not arbitrary screen contents. User must explicitly enable the accessibility service. Do not claim the Rust Termux process itself can access Android accessibility APIs directly.
2. **Root-assisted UI hierarchy:** investigate `uiautomator dump` or equivalent only on devices where it is actually callable and permitted. Bound execution time, output size, and frequency. Validate that it does not disrupt the game. Root support is optional.
3. **Logcat:** investigate package-scoped log access and useful signals. Android versions restrict access; treat this as a best-effort supplementary signal only. Never trigger recovery from stale or generic log lines.
4. **Visual/OCR path:** investigate screenshot capture permission and local OCR (for example Tesseract) only if it is practical, low overhead, and consent-based. Do not assume Termux can capture the screen silently. If a capture API requires a separate companion app or explicit screen-capture consent, document that prerequisite. Avoid frequent full-resolution screenshots.
5. **Process/package signals:** useful for app closure and launch verification, but not sufficient for disconnect/kick detection.

### Classification and safety
- Maintain a versioned, configurable signature catalog for known Roblox disconnect, reconnect, kicked, and error screens.
- Distinguish a game-specific kick/disconnect dialog from Roblox app closure and from Roblox home/menu.
- Use positive and negative signatures, package/foreground context, stable repeated observations, and confidence thresholds.
- Avoid false positives from chat, game UI text, notifications, loading overlays, or old logs.
- When evidence is ambiguous, report UNKNOWN and wait/recheck; do not repeatedly force-stop or relaunch.
- Keep anonymized local evidence (matched signature IDs and source, not screenshots by default) for diagnostics.
- Provide a manual test/diagnostic mode that shows the observed classification without initiating recovery.
- Test against real captured examples from different Roblox experiences, Android versions, resolutions, and language settings before enabling automatic action by default.

If the accessibility bridge is required for reliable non-root screen detection, clearly state that it is an optional companion APK prerequisite. Do not market process-only mode as disconnect-screen detection.

## 7. Recovery semantics and accurate launch counters

Counters must have precise definitions and must never inflate because a launch intent was sent to an already-running Roblox app.

Maintain separate counters:
- `launches_started`: increment **only** when Rejoiner verified that the Roblox process was absent immediately before a launch action, initiated that launch, and subsequently observed a new Roblox process start within the configured verification window.
- `launch_requests_accepted`: Android accepted an activity/intent request. This is diagnostic only and is not a launch count.
- `recovery_attempts`: a confirmed recovery action was initiated.
- `process_restarts`: a previously absent process was observed to start after an action.
- `disconnects_detected`: confirmed disconnect screens/events.
- `kicks_detected`: confirmed kick/error screens/events.
- `joins_verified`: increment only if a reliable UI/bridge signal confirms the experience has returned to a healthy in-experience state. If no such signal exists, leave unverified and do not increment.
- `launch_failures`: process did not appear after a launch request within the timeout.

Before every launch:
1. Snapshot the process state.
2. If Roblox is already running, do not increment `launches_started`.
3. Do not count an intent delivered to an already-open app as a new launch.
4. After a launch request, observe the process for a bounded interval.
5. Increment `launches_started` only after observing absent -> present transition attributable to that launch attempt.
6. Record the evidence and outcome.

If a disconnect screen is shown while Roblox remains running, recovery must use the configured UI action/relaunch policy. If a process-level restart is required but non-root cannot force-stop, report the limitation and do not claim it succeeded.

## 8. Status, logs, and lifecycle

The live dashboard should show:
- Rejoiner version and runtime mode.
- Foreground/background state and PID when relevant.
- Current profile and target (redacted).
- Termux/device preflight summary.
- Root: detected vs permission granted, separately.
- Roblox process state.
- UI detection source and last observation age.
- Current classification and confidence/evidence source.
- Current action/phase and next scheduled check.
- Per-profile counters with exact meanings.
- Last recovery action/result and last error.
- Current backoff/cooldown.
- Log/report file locations.

The static `rejoiner status` command should show whether monitoring is active and always explain both stop methods: Ctrl+C in the original session (default), or open a second Termux session and run `rejoiner stop`. The stop command must work for the foreground monitor through the authenticated local control socket.

Persist status atomically and keep a small event history. Handle stale PID files and lock files safely. Logs must rotate/retain a bounded amount of data and redact secrets.

## 9. Rust implementation architecture

Use a modular, testable design. Keep Android command execution behind a capability interface so state-machine tests do not need a device.

Suggested modules:
- `cli`: clap command definitions and output modes.
- `app`: startup, shutdown, orchestration.
- `preflight`: Termux/device checks and diagnostic report.
- `config`: schema, validation, defaults, migrations, secret handling.
- `android`: command runner, package/process detection, root, intents, UI hierarchy probes.
- `bridge`: optional accessibility IPC client and protocol.
- `detection`: state model, signature catalog, signal aggregation, confidence.
- `monitor`: scheduler, profile lifecycle, backoff, hysteresis.
- `recovery`: actions, launch verification, counters.
- `notifications`: Discord delivery, rate limiting, redaction.
- `status`: live dashboard and machine-readable snapshot.
- `storage`: paths, locks, atomic writes, logs, reports.
- `migration`: import Python JSON config and explain dropped keys.

Prefer small, well-maintained crates. Choose sync vs async based on actual concurrency needs; do not add an async runtime solely for fashion. Bound all subprocess calls and HTTP requests. Avoid shell interpolation; execute validated argument vectors. Add tests around all OS boundaries using fake command runners.

## 10. Bash installer and upgrade behavior

Provide `install.sh` and `uninstall.sh`.

Installer requirements:
- Explicitly require Termux; detect unsupported shell/OS and exit with a useful message.
- Use Termux `pkg` for Rust and native dependencies; do not run upstream rustup inside Termux.
- Check architecture and available disk space before compiling.
- Explain packages it will install and ask before changes.
- Detect Git/repo existing state and preserve local modifications/configuration.
- Support fresh install, upgrade, failed-build rollback, and repeatable idempotent execution.
- Build with locked dependency versions when a Cargo.lock is committed.
- Install binary to `$PREFIX/bin/rejoiner`.
- Keep source/build cache separate from user data.
- Never overwrite user configuration.
- Run post-install self-check and offer setup.
- Add shell startup customization only if user opts in after being asked.
- Print exact next commands and explain Ctrl+C / second-session stop behavior.

Uninstaller must stop only a verified Rejoiner background instance, remove the binary/source only after confirmation, and offer to preserve or delete config/logs/reports separately. Never remove the Android APK.

## 11. Python-to-Rust migration

- Detect the legacy Python config and status files.
- Back up the original config before migration.
- Convert supported keys and profiles.
- Validate the migrated configuration before replacing anything.
- Preserve target links/access codes without displaying them.
- Remove anti-AFK configuration and clearly note that it is no longer supported.
- Map old polling/retry settings only when semantics match; otherwise use safe new defaults and report the difference.
- Keep the Python implementation untouched until Rust parity and real-device verification are complete.
- Do not silently run both monitors against the same Roblox package.

## 12. Documentation policy

Every code change must update the closest relevant documentation in the same commit/change set:
- `README.md`: user-facing install/use quick start and supported capabilities.
- `docs/INSTALLATION.md`: Termux prerequisites, source compatibility, installer behavior, optional add-ons.
- `docs/CONFIGURATION.md`: every setting, type, default, validation, and example.
- `docs/DETECTION.md`: state model, evidence sources, confidence, limitations, and test fixtures.
- `docs/DIAGNOSTICS.md`: checks, report schema, privacy/redaction, troubleshooting.
- `docs/ARCHITECTURE.md`: modules, interfaces, data flow, concurrency, lifecycle.
- `docs/MIGRATION.md`: Python-to-Rust conversion and rollback.
- `docs/CHANGELOG.md`: user-visible and internal changes.
- `docs/ROADMAP.md`: deferred work, rationale, dependencies, acceptance criteria.

For each implementation unit, add a short engineering note with:
1. What changed.
2. Why it was needed.
3. How it works.
4. Tests/verification performed.
5. Known limitations and next work.

Do not let docs claim features are implemented before code and tests support them.

## 13. Testing and release gates

No CI or GitHub Actions. Local verification only:
- `cargo fmt --check`
- `cargo check --locked`
- `cargo clippy --locked --all-targets -- -D warnings`
- `cargo test --locked`
- Shell syntax validation with `bash -n`.
- Unit tests for config validation/migration, signature classification, state transitions, counter semantics, backoff, command timeouts, PID/lock behavior, redaction, and status output.
- Integration tests with fake Android command adapters.
- Termux smoke tests on at least one non-root and one rooted device if available.
- Screen-detection test fixtures for disconnect, kick, Roblox home, loading, in-experience, and unrelated UI.
- Manual tests proving that an already-running Roblox process does not increment `launches_started`.
- Manual tests proving absent -> present after a Rejoiner-initiated launch increments exactly once.
- Background stop/restart and foreground Ctrl+C behavior.
- Fresh install, upgrade, failed install rollback, and uninstall preservation tests.

Do not release automatic UI recovery until screen detection has been validated on real devices. If reliable screen access is unavailable on a stock non-root Termux setup, expose the limitation and require the optional accessibility bridge for that capability rather than pretending it works.
