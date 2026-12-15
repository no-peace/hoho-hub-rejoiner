# Development Guide

## Product identity

- Product: **Hoho Rejoiner**
- Executable: `rejoiner`
- Current development version: `0.1.0`
- Version format: Semantic Versioning

## Version policy

The project begins in the 0.x development series:
- PATCH increments are for backward-compatible fixes.
- MINOR increments are for new functionality and compatible improvements.
- MAJOR 1.0.0 is reserved for a stable release after core behavior and device verification are complete.

Every release must update `Cargo.toml`, `VERSION`, and both changelogs together.

## Engineering requirements

- Keep platform detection, configuration, process control, monitoring, notifications, update checks, storage, and presentation in separate modules.
- Never infer a connected Roblox session from Android process presence alone.
- Count only confirmed cold starts; never count already-running apps or unconfirmed launch requests.
- Do not send synthetic gameplay input.
- Keep access codes, private links, and webhook credentials out of logs, terminal output, and diagnostic reports.
- Use atomic configuration/status writes and restrictive file permissions.
- Bound subprocess and network operations.
- Never interpolate user-controlled values into shell commands.
- Disable HTTP redirects for secret-bearing webhook requests.
- Update relevant documentation and the changelog in the same change as every feature or behavior change.

## Local verification

Run checks manually during development:

```sh
cargo fmt --check
cargo check --workspace
cargo clippy --all-targets -- -D warnings
cargo test
bash -n install.sh
bash -n uninstall.sh
```

Do not add or trigger CI/GitHub Actions. Device-specific behavior must be tested on-device. For the experimental Windows ADB mode, also build on Windows and test one already-running ADB device. A successful host build does not prove Android process visibility, launch intents, background execution, or UI observation work on a particular device.

## Release readiness

A release must state which checks were run, their results, and all unverified device behavior. Do not mark the product stable while the screen-level detection gap or required device checks remain open.
