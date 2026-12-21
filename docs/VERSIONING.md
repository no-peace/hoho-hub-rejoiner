# Versioning policy

Hoho Rejoiner uses Semantic Versioning for the Rust CLI. The current development version is **0.1.0**.

## Version authority

The Rust package version in `Cargo.toml` is the compile-time source of truth. The CLI embeds it through `CARGO_PKG_VERSION` and reports it with `rejoiner version` and `rejoiner --version`.

The repository also keeps a plain-text `VERSION` mirror for tooling and maintainers. Keep it synchronized with `Cargo.toml`.

The Android APK has an independent version (currently documented as 0.6.0). Do not assume the APK version must match the Rust CLI version.

## Semantic Versioning

Format: `MAJOR.MINOR.PATCH`.

While the project is in the 0.x development series:

- **PATCH** — compatible bug fixes, reliability improvements, and documentation corrections that do not change the supported interface.
- **MINOR** — new functionality or compatible behavior improvements. The 0.x configuration/CLI interface may still evolve.
- **1.0.0** — reserved for a stable release after the core workflows, compatibility, and device verification requirements are complete.

Do not increment the product version for every commit. Ordinary implementation commits remain within the current development version. A version bump is a release-preparation change, not a commit counter.

## Files updated for a CLI release

For each release version change, update these together:

1. `Cargo.toml` — `[package].version`.
2. `VERSION` — exact matching numeric version.
3. `CHANGELOG.md` — release heading, date/status, user-visible changes, verification, and known limitations.
4. Git tag — `v<version>`, for example `v0.2.0`.
5. GitHub Release — title/tag and platform binary assets must match the tag.
6. `updates/stable.json` — update only after the release and all expected assets are published.

The stable update manifest is a rollout switch, not the version source for a local build. Keep `enabled: false` until all release assets and checksums are confirmed.

## Changelog discipline

Every behavior or feature change should update the Unreleased section in `CHANGELOG.md` in the same change. Group entries under Added, Changed, Fixed, Security, Verification, or Limitations. Record what was tested and what remains unverified. Documentation-only edits should be recorded when they materially clarify product behavior or correct misleading support claims.

## Release verification

Follow [RELEASING.md](RELEASING.md). Never claim a release is verified based only on compilation. Record host checks separately from real Termux, Android, MuMu, and Roblox behavior. No GitHub Actions or CI should be used for this project.
