# Versioning Policy

Hoho Rejoiner uses Semantic Versioning (`MAJOR.MINOR.PATCH`).

- **Rust CLI (`rejoiner`):** Currently `0.1.3`. The compile-time source of truth is `Cargo.toml` (`[package].version`), mirrored in `VERSION`.
- **Android APK (`com.hohohub.rejoiner`):** Independently versioned in `android/app/build.gradle.kts` (`versionCode` / `versionName`, currently `12` / `0.6.6`).
- **Live APK rules (`updates/rules.json`):** Independently versioned integer `rules_version` (currently `4`). Incrementing `rules_version` delivers updated disconnect text and button labels to existing APKs without a new release.

## Files to Update for a Release

1. `Cargo.toml` and `VERSION` (for CLI releases) and/or `android/app/build.gradle.kts` (`versionCode` + `versionName` for APK releases).
2. `CHANGELOG.md` — release heading, date, and user-visible changes.
3. Build and verify all release artifacts + unified `SHA256SUMS.txt` (see [Releasing](RELEASING.md)).
4. Create and push the matching Git tag (`v<version>`) and publish the GitHub Release with all assets.
5. Update `updates/stable.json` and `updates/stable.env` (keep both synchronized; covered by a Rust unit test) and set `enabled` to `true` only after all assets are live on GitHub.
