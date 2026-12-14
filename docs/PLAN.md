# Engineering plan

This plan describes the Android APK maintenance track and the Rust replacement for the legacy Python Termux CLI.

## Rust / Termux rewrite — active specification

The implementation contract, product decisions, research, and acceptance criteria are in [RUST-TERMUX-REWRITE.md](RUST-TERMUX-REWRITE.md). Roblox UI detection research is recorded in [2026-12-14 screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md).

Confirmed user requirements:
- Replace the Python Termux script with Rust. Keep the existing Android APK as a separate product; an optional accessibility bridge may be required for UI-level disconnect/kick detection.
- The command is `rejoiner`; install to `$PREFIX/bin` so `rejoiner start` works from any directory without `./`. Ask during setup whether the user wants optional shell completions/shortcuts; never silently edit shell startup files.
- `rejoiner start` runs in the foreground by default. Ctrl+C is the default stop action. `rejoiner stop` must also work from a second Termux session using a safe local control channel, and the live status must explain this.
- `rejoiner doctor` checks Termux setup, Android/device capabilities, packages, permissions, root, storage, and background constraints. It automatically saves a timestamped, redacted report and prints its path.
- Provide a modern live terminal dashboard with clear phases, useful event messages, readable colors, and a non-TTY/plain fallback.
- Remove Anti-AFK completely from the Rust product, configuration, wizard, status, and docs. Do not port synthetic gameplay input.
- Make Roblox joining and recovery configurable for multiple packages/experiences, Place IDs, supported share/private-server links, error/disconnect/kick signatures, UI actions, root strategy, delays, retries, backoff, cooldowns, and notifications.
- Process monitoring alone cannot detect a disconnect overlay while Roblox remains open. Prove an optional AccessibilityService bridge before advertising UI-level detection; UIAutomator/OCR are not assumed to work from ordinary Termux permissions.
- The visible Launches counter increments only for a confirmed cold start: package absent before a Rejoiner launch request, then a new process is observed. Accepted intents to an already-running app do not count.
- Update the relevant docs in the same change as every code change: what changed, why, how, defaults, migration, tests, and remaining risks.
- No CI or GitHub Actions.

## Existing Android APK remediation track

- Replace hand-written `su` process handling with libsu 6.0.0; use RootBeer 0.1.2 only for heuristic device-root indicators.
- Root access is optional, checked on demand, and retryable after denial.
- Move root work off the UI thread; add explicit monitoring controls and clearer setup labels.
- Validate package IDs, Place IDs, Roblox links, and Discord webhook URLs.
- Move accessibility-tree traversal off the service callback and bound its work.
- Disable app backup and cleartext traffic; reduce package visibility.
- Document free required/optional apps and source-specific installation.

## Current limitations and release gates

- The accessibility bridge is not implemented. Do not claim Termux can detect disconnect/kick UI until it is proven on a physical device.
- Roblox accessibility UI may expose only partial text; if it does not expose the disconnect/kick dialog, the detector must report unavailable/unknown rather than infer healthy.
- Ordinary Termux may not be able to inspect other apps through UIAutomator, logcat, or screenshots; each capability must be probed and accurately reported.
- Root is optional; non-root mode must not pretend it can force-stop another app.
- Android background execution and OEM battery management vary; no 24/7 guarantee.
- No CI or Actions are to be used.

## Next implementation sequence

1. Establish the Rust crate, CLI command contract, configuration schema, and local OS-command abstraction.
2. Implement `rejoiner doctor` and the timestamped redacted report before the monitoring engine, so setup problems are visible early.
3. Implement PATH installation, installer safety, optional shell integration prompt, and the first-run wizard.
4. Implement Android package/process/root/launch primitives with bounded commands and tests.
5. Prototype the optional accessibility bridge in observe-only mode and verify real Roblox disconnect/kick screens.
6. Implement the state machine, recovery actions, cold-start counter, and dashboard.
7. Add notifications, Python config migration, and safe upgrade/uninstall.
8. Run local Rust checks and manual Termux/device verification; retire Python only after parity and migration are confirmed.

## Documentation rule

Every implementation change updates the closest relevant documentation in the same change set. Planned behavior must never be described as implemented. Update README, installation, configuration, detection, diagnostics, architecture, migration, modes, roadmap, and changelog as each feature becomes real.
