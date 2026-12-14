# Development Guide

## Product identity

- Product: **Hoho Rejoiner**
- Executable: `rejoiner`
- Current version: `0.1.0`
- Version format: Semantic Versioning (`MAJOR.MINOR.PATCH`)

## Version policy

The project begins in the `0.x` development series:
- PATCH increments are for backward-compatible fixes.
- MINOR increments are for new functionality and compatible improvements.
- MAJOR `1.0.0` is reserved for a stable release after core behavior and device verification are complete.

Every release must update `Cargo.toml`, `VERSION`, and `CHANGELOG.md` together. Keep the changelog grouped by exact release version. Use an Unreleased section only for changes not yet assigned to a release.

## Engineering requirements

- Keep modules small and separate platform detection, configuration, process control, monitoring, screen observation, storage, and presentation.
- Never infer a connected Roblox session from Android process presence alone.
- Do not increment a launch counter for an already-running Roblox process. Count only a Rejoiner-initiated cold launch after the process was confirmed absent and Android accepted the launch request.
- Do not add synthetic gameplay input or anti-idle behavior.
- Keep secrets such as access codes, private links, and webhook tokens out of terminal output and diagnostic reports.
- Make configuration writes atomic and restrictive on Unix-like systems.
- Bound subprocess execution and never interpolate user-controlled values into shell commands.
- Update relevant documentation and the changelog in the same change as every feature or behavior change.

## Local verification

Run checks manually during development:

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
bash -n install.sh
bash -n uninstall.sh
```

Device-specific behavior must be tested on-device. A successful host build is not evidence that Android permissions, process inspection, launch intents, or accessibility observation work on a particular device.

## Release readiness

A release must state which checks were run, their results, and any unverified device behavior. Never describe an untested capability as working.
