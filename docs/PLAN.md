# Engineering plan

This document tracks the Rust Termux CLI implementation. The Android APK remains a separate product and is not part of the current implementation work.

## Active specification

The implementation contract, product decisions, research, and acceptance criteria are in [RUST-TERMUX-REWRITE.md](RUST-TERMUX-REWRITE.md). Roblox UI detection research is recorded in [2026-12-14 screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md).

Confirmed requirements:
- Build a polished Rust Termux CLI for any Roblox experience.
- The command is `rejoiner`; install to `$PREFIX/bin` so it works from any directory without `./`.
- Offer optional, user-configurable shell aliases. Check PATH commands, shell built-ins/keywords, startup-file aliases, and functions before adding one. Never overwrite an existing command or alias; back up startup files and preserve content outside the managed block.
- `rejoiner start` runs in the foreground by default. Ctrl+C is the normal stop action. `rejoiner stop` must work from a second Termux session using an authenticated local control channel.
- `rejoiner doctor` checks Termux setup and device capabilities and saves a timestamped diagnostic report.
- Provide a modern terminal dashboard with clear operational phases and a plain-output fallback.
- Do not send synthetic gameplay input.
- Make Roblox joining and recovery configurable for multiple packages/experiences, Place IDs, supported share/private-server links, error/disconnect/kick signatures, recovery actions, root strategy, delays, retries, backoff, cooldowns, and notifications.
- Process monitoring alone cannot detect a disconnect overlay while Roblox remains open. Prove an optional AccessibilityService bridge before advertising UI-level detection; UIAutomator/OCR are not assumed to work from ordinary Termux permissions.
- The visible Launches counter increments only for a confirmed cold start: package absent before a Rejoiner launch request, then a new process is observed. Already-running apps and unconfirmed launches do not count.
- Update relevant docs in the same change as every code change: what changed, why, how, defaults, tests, and remaining risks.
- Do not run CI or GitHub Actions.

## Current implementation status

- Rust CLI, configuration validation, multi-target setup, diagnostics, process monitoring, authenticated cross-session stop, and the initial Termux installer/uninstaller are implemented.
- The monitor currently observes Android process presence only. It cannot identify disconnect or kick overlays while Roblox remains open.
- Notification delivery, AccessibilityService observation, richer target management, and expanded device checks remain in progress.
- No Termux device verification has been completed for the current Rust implementation.

## Next implementation sequence

1. Add a Cargo lockfile and complete local formatting, build, lint, and unit-test verification.
2. Improve target management and configuration editing without requiring a full configuration replacement.
3. Implement notification delivery with secret-safe logging and bounded retries.
4. Define and implement the optional accessibility bridge protocol; validate it on real Roblox disconnect/kick screens before enabling automatic UI recovery.
5. Expand diagnostics for permission, battery, background execution, and optional capability checks.
6. Harden upgrade rollback, alias lifecycle, and uninstall verification.
7. Perform manual Termux/device verification and document exact results.

## Documentation rule

Every implementation change updates the closest relevant documentation in the same change set. Planned behavior must never be described as implemented. Update README, installation, configuration, detection, diagnostics, architecture, modes, roadmap, and changelog as each feature becomes real.
