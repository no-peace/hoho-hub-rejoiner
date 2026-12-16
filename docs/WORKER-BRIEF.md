# Engineering worker brief

**Audience:** coding agents and maintainers
**Repository:** https://github.com/no-peace/hoho-hub-rejoiner
**Planner:** [PLAN.md](PLAN.md)
**Product overview:** [README.md](../README.md)
**Architecture:** [ARCHITECTURE.md](ARCHITECTURE.md)
**Documentation map:** [docs/README.md](README.md)
**Decision records:** [docs/decisions/README.md](decisions/README.md)

## Read these first

Before changing source, inspect the current versions of:
1. The exact source files/functions involved.
2. [PLAN.md](PLAN.md) for remaining work.
3. [MODES.md](MODES.md) and [ARCHITECTURE.md](ARCHITECTURE.md) for platform boundaries.
4. [STORAGE.md](STORAGE.md) and [SECURITY.md](SECURITY.md) for data/secret handling.
5. The relevant device-testing record when touching MuMu/ADB behavior.

Do not implement a feature merely because an old audit or planning document mentions it. Source code and tests determine what is already implemented.

## Current product

- Android/Termux Rust CLI: established local runtime.
- Windows/MuMu controller: MuMu lifecycle, live endpoint discovery, account-to-VM assignment, per-account monitor runtime, and reconnect handling are implemented in source.
- Explicit Windows ADB serial support: available for devices already exposed through ADB.
- Android APK: separate product; do not expand it in the Windows/login workstream unless explicitly requested.
- Windows Credential Manager: optional credential storage exists, but retrieval is not integrated with Roblox login automation.

## Non-negotiable constraints

1. Support any Roblox experience; no game-specific logic.
2. No CI, GitHub Actions, or CI-dependent workflow.
3. No anti-AFK, macros, synthetic taps, movement, or gameplay input.
4. No cookie/session-token extraction, private app database copying, or session injection.
5. No CAPTCHA bypass or automated 2FA.
6. Roblox sign-in remains user-controlled.
7. Process alive does not prove server connection; launch accepted does not prove successful join.
8. Never hard-code MuMu ADB ports or derive them from VM indexes.
9. Scope each ADB command to the selected serial.
10. Do not run APK monitoring and CLI monitoring against the same Roblox package simultaneously.

## Work method

- Work incrementally; do not attempt unrelated refactors in one batch.
- Recheck every edit: inspect current source, make a minimal patch, re-fetch and review the changed file/diff.
- Keep all source edits in GitHub; use the authorized Windows machine for local pulls, builds, tests, and device checks.
- Run `cargo fmt --check`, `cargo check --locked`, `cargo test --locked`, and `cargo clippy --locked -- -D warnings` after Rust changes.
- Use real MuMu/ADB testing only when the device is online. Record the exact test and limits in [DEVICE-TESTING-AND-MUMU-ADB.md](DEVICE-TESTING-AND-MUMU-ADB.md).
- Check `git diff --check`, `git status`, and local/remote synchronization before reporting.
- Update user documentation, architecture/storage/security docs as applicable, [CHANGELOG.md](../CHANGELOG.md), and [PLAN.md](PLAN.md) in the same work batch.
- Never claim a check, device test, or feature is complete without evidence.

## Current next priorities

See [PLAN.md](PLAN.md). Password-buffer hardening and credential-storage rationale are documented and implemented. The next technical work is fail-closed login-state classification without automating password entry or bypassing Roblox challenges. See [PLAN.md](PLAN.md) for the exact remaining tasks.
