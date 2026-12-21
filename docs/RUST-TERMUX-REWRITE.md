# Hoho Rejoiner — Historical Android/Termux Rewrite Specification

> **Historical document — 2026-12-16 baseline.** This preserves the original Android/Termux Rust rewrite proposal and its status at that time. Its command lists, implementation labels, checkboxes, and remaining-work list are historical and may be stale; do not use them to determine current behavior or unfinished work. For the current product and commands, use [README](../README.md). For current technical behavior, use [Architecture](ARCHITECTURE.md) and [Runtime modes](MODES.md). For current remaining work, use [PLAN](PLAN.md). Source code and tests take precedence.

**Status:** Historical baseline; superseded for current implementation status  
**Scope:** Original Android/Termux rewrite only. The Windows/MuMu controller, Credential Manager integration, and read-only login inspection were added later and are documented in the current architecture and plan.  
**Command:** `rejoiner`  
**Version:** `0.1.0`  
**CI policy:** Do not add, trigger, or rely on GitHub Actions/CI.

## 1. Product goals

Build a polished, low-overhead Android/Termux utility that supports any Roblox experience through configurable Android package IDs, Place IDs, and supported Roblox links.

Core requirements:
- Guided first-run setup with safe defaults and strict validation.
- Multiple named game profiles, including public Place IDs, public game URLs, private/share links, and private-server access-code profiles. Multiple profiles may share one Roblox package.
- Process monitoring with repeated absence checks and bounded recovery.
- Clear distinction between process presence, launch acceptance, and a confirmed server join.
- Reliable stop behavior from Ctrl+C or a second Termux session.
- Device diagnostics and redacted reports.
- Optional Discord event notifications.
- Safe installation, upgrade, and uninstall behavior.
- No synthetic gameplay input.

## 2. Command interface

Implemented commands:
- `rejoiner` — status and first-run guidance.
- `rejoiner setup` — interactive configuration wizard.
- `rejoiner validate` — validate configuration.
- `rejoiner doctor` — Termux/device diagnostics and report.
- `rejoiner status [--json]` — monitor and target status.
- `rejoiner paths` — show storage paths.
- `rejoiner start` — interactive profile picker, launch the selected destination, then monitor that profile in the foreground.
- `rejoiner start --target NAME` — select one profile directly; package IDs work only when unique.
- `rejoiner start --all` — monitor enabled profiles with distinct package IDs without a selected initial launch.
- `rejoiner restart` — graceful stop followed by a new foreground monitor.
- `rejoiner config show` — redacted effective configuration.
- `rejoiner config validate` — configuration validation.
- `rejoiner version` — installed product version.
- `rejoiner stop` — authenticated stop request from another session.
- `rejoiner test TARGET` — one manual launch request.
- `rejoiner target list/add/remove/enable/disable` — safe per-target management.
- `rejoiner logs [--lines N]` — recent operational log entries.
- `rejoiner update` — read-only update check and safe upgrade instructions.
- `rejoiner --version` — installed version.

Profile list/add/remove/enable/disable commands are implemented. Adding uses the same guided destination choices as setup and hidden prompts for private values; removal requires an explicit `REMOVE` confirmation. Setup preserves existing profiles by default and offers add, explicit replace (type `REPLACE`), or cancel. Public `/games/<place-id>/` URLs are normalized to Place IDs. Existing settings can be imported from a previous checkout without modifying the source file.

## 3. Configuration

Configuration path: `$HOME/.config/hoho-rejoiner/config.json`.

The versioned JSON schema includes:
- `schema_version`
- `global.strictness`
- `global.healthy_poll_seconds`
- `global.suspect_poll_seconds`
- `global.loading_timeout_seconds`
- `global.recovery_cooldown_seconds`
- `global.max_backoff_seconds`
- `global.max_consecutive_failures`
- `global.backoff_multiplier`
- `global.webhook_url`
- `targets[]` with name, package, enabled, Place ID, access code, Job ID, and private/share link.

Configuration writes are validated, staged, synced, and atomically renamed. The config directory is owner-only on Unix-like systems. Private values are entered without terminal echo in the setup wizard.

## 4. Runtime behavior

The CLI does not request root access during normal operation. `rejoiner doctor --check-root` explicitly opts into a root availability check. Recovery uses non-root package-scoped Android launch intents; root force-stop is not currently implemented.

- Process inspection uses `pidof` and falls back to `ps -A`.
- Package installation is checked through Android's package manager.
- Process absence must persist for the configured strictness threshold before a launch is requested.
- The process is checked again immediately before launch.
- Launch requests use a package-scoped Android VIEW intent.
- Every external process has a bounded timeout.
- Recovery is sequential, with loading timeout, cooldown, exponential backoff, and a maximum failure threshold.
- The monitor runs in the foreground by default. A private Unix control socket enforces one active monitor and safely removes stale sockets.
- Ctrl+C and the authenticated local control socket both request graceful shutdown.
- The Launches counter increments only after Android accepts a cold-launch request for a confirmed-absent app and the process is subsequently observed. This includes a user-selected initial launch from `rejoiner start` and later monitor recovery launches. A launch request sent while the process was already running is not counted.

An accepted launch request is not evidence of a successful Roblox join.

## 5. Notifications

The optional Discord webhook client:
- Accepts only HTTPS webhook URLs on supported Discord hosts and expected webhook paths.
- Disables redirects.
- Uses bounded connection/request timeouts.
- Restricts allowed mentions to prevent accidental mass mentions.
- Truncates event content to Discord limits.
- Applies a minimum send interval and duplicate suppression.
- Retries a limited number of HTTP 429 and transient 5xx responses.
- Never includes the webhook URL in log messages or error output.

Notifications are best-effort. A failed webhook must not stop monitoring.

## 6. Diagnostics and storage

The doctor records Android build properties, device model/manufacturer, architecture, free storage, command availability, and installed package identifiers containing Roblox. It does not request root approval or change Android settings.

Storage locations:
- Configuration: `$HOME/.config/hoho-rejoiner/`
- Data/status: `$HOME/.local/share/hoho-rejoiner/`
- Logs: `$HOME/.local/state/hoho-rejoiner/logs/`
- Reports: `$HOME/.local/state/hoho-rejoiner/reports/`
- Runtime control: `$HOME/.cache/hoho-rejoiner/`

Configuration, status, report, and log data are owner-only on Unix-like systems.

## 7. Installer and uninstaller

The installer:
- Requires Termux and checks supported architecture/storage.
- Uses Termux's packaged Rust toolchain rather than upstream rustup.
- Clones a selected branch/tag, builds a release binary, verifies `--version`, and only then replaces the installed executable.
- Backs up the previous binary.
- Offers optional shell aliases after explicit consent.
- Checks PATH commands, shell built-ins/keywords, and common startup-file aliases/functions.
- Backs up edited shell files and modifies only a managed alias block.

The uninstaller requests a graceful stop, removes the installed executable and managed alias block, and preserves user data unless deletion is explicitly confirmed.

## 8. Detection boundary and remaining work

The CLI currently detects process presence only. It cannot detect disconnect/kick UI while Roblox remains open. A reliable solution requires a consent-based Android AccessibilityService bridge or another verified capture mechanism. Termux cannot directly invoke Android AccessibilityService APIs. UIAutomator/OCR must not be assumed available under ordinary Termux permissions.

Before automatic UI recovery is enabled, the bridge must:
- Authenticate local communication and validate peer identity.
- Expose a versioned, minimal state protocol.
- Report target package, visible text/signature, event timestamp, and confidence.
- Distinguish disconnect, kick, loading, normal gameplay, and unknown states.
- Apply hysteresis and cooldowns to prevent false recovery.
- Avoid collecting unrelated screen content.
- Be tested against real Roblox UI on supported Android versions and OEMs.

Other remaining work:
- Verify profile selection and initial deep-link dispatch when Roblox is closed and when it is already running; ensure a second start cannot dispatch a launch before the monitor lock is acquired.
- Verify current public game URLs and private/share links from real Roblox clients, including invite-link variants.
- [x] Add automated tests for ambiguous package selection and duplicate-package rejection in `--all` mode.
- Add a profile rename/edit command without requiring manual JSON changes.
- Consider optional root force-stop only after a verified screen-level recovery trigger exists. It must require explicit opt-in and must never request root permission automatically.
- [x] Add profile-specific add/remove/enable/disable commands.
- Expand permission and background restriction diagnostics.
- Generate Cargo.lock and complete local formatting/build/lint/test checks.
- Validate installer upgrade/rollback and uninstall flows on Termux.
- Perform real-device testing.

## 9. Verification policy

Run local checks only:
`cargo fmt --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test`, `bash -n install.sh`, and `bash -n uninstall.sh`.

No CI or GitHub Actions should be added or triggered. Every release must report actual verification results and retain a clear list of unverified device behavior.
