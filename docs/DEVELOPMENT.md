# Development guide

## Product identity

- Product: **Hoho Rejoiner**
- Rust package: `hoho-rejoiner`
- Executable: `rejoiner`
- Current Rust development version: `0.1.0`
- Rust MSRV: `1.75`
- Version policy: Semantic Versioning; see [VERSIONING.md](VERSIONING.md).

The Android APK is a separate product with an independent version. Do not couple APK version changes to Rust CLI commits unless the APK itself changes.

## Source layout

See [ARCHITECTURE.md](ARCHITECTURE.md) for the module map and platform flow. Keep CLI dispatch, configuration, device backends, monitoring, process execution, storage, diagnostics, update logic, notifications, and presentation separated.

## Engineering invariants

- Support any Roblox experience; do not add Blox Fruits or other game-specific assumptions.
- Preserve Android/Termux behavior while improving Windows/MuMu support.
- Keep account/profile configuration separate from MuMu VM metadata where possible.
- Scope every ADB operation to the selected serial.
- Discover MuMu endpoints from live inventory; never hard-code port numbers or derive them from VM indexes.
- Treat device errors as unavailable/unknown, not as process absence.
- Do not retry an ambiguous non-idempotent launch request.
- Do not infer server-session health from process presence.
- Do not send synthetic gameplay input.
- Keep passwords, cookies, access codes, private links, and webhook URLs out of logs, diagnostics, and ordinary output.
- Never extract/replay Roblox cookies or session tokens, copy private app databases, bypass CAPTCHA, or automate 2FA.
- Bound subprocess and network operations.
- Use argument vectors; never interpolate user-controlled values into shell commands.
- Preserve configuration compatibility and add explicit migrations when schema changes.

## Documentation ownership

Documentation is part of each implementation change.

| Change | Documentation to update |
|---|---|
| User-visible command or workflow | README and the relevant command/platform guide |
| Configuration field or migration | CONFIGURATION and STORAGE; include compatibility behavior |
| New module or architectural boundary | ARCHITECTURE |
| New data or secret storage | STORAGE and SECURITY |
| Platform support or runtime behavior | MODES and TROUBLESHOOTING |
| Feature/fix/limitation | CHANGELOG Unreleased section |
| Remaining work or priority change | PLAN |
| Device/emulator test | DEVICE-TESTING-AND-MUMU-ADB with environment, exact steps, observed result, and limits |
| Version or published release | VERSIONING and RELEASING |

Use [docs/README.md](README.md) as the documentation map. Historical audits belong under `docs/audit/`; do not silently rewrite old findings as though they describe the current source.

## Local verification

Run checks locally. Do not run GitHub Actions or CI.

Windows PowerShell:

```powershell
cargo fmt --check
cargo check --locked
cargo test --locked
cargo clippy --locked -- -D warnings
git diff --check
```

Termux should additionally be tested with its packaged Rust toolchain. Installer scripts should be syntax-checked with `bash -n install.sh` and `bash -n uninstall.sh` where Bash is available.

For each change:
1. Fetch the latest default-branch source and inspect the exact functions/files first.
2. Make the smallest coherent change.
3. Re-fetch the edited source and inspect the resulting diff.
4. Run formatting, compilation, tests, and Clippy locally.
5. Run relevant live device checks when the required device is available.
6. Check `git status`, diff whitespace, and local/remote synchronization.
7. Report what was verified and what remains unverified.

Do not claim a live MuMu/Roblox result when no device was connected. A unit test for a parser or state machine is not a device smoke test.

## Release readiness

Follow [RELEASING.md](RELEASING.md). A release note must distinguish local build/test results from Termux, Android, MuMu, and Roblox behavior. Do not label the product stable until its release gates and relevant device tests are complete.
