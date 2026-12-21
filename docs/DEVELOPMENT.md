# Development Guide

## Project Structure

- **Rust CLI (`src/`):** Package `hoho-rejoiner`, binary `rejoiner`, Rust MSRV `1.88`.
- **Android APK (`android/`):** Package `com.hohohub.rejoiner`, JDK 17, Gradle 8.5, Android SDK 34 (`minSdk 24`, `targetSdk 34`).
- **Release manifests (`updates/`):** `stable.json`, `stable.env` (synced by Rust unit test), and `rules.json` (live APK detection rules).
- **Scripts (`scripts/`):** `build-release.ps1`, `build-android-wsl.sh`, and `build-apk-wsl.sh`.

See [Architecture](ARCHITECTURE.md) for the full module map.

## Engineering Rules

- Support any Roblox experience; never hard-code one game.
- Scope every ADB command to `-s <serial>` and discover MuMu ADB endpoints from live inventory (never guess ports).
- Invoke external tools via argument vectors with bounded timeouts and output caps (no shell interpolation of user input).
- Treat device/ADB/package lookup errors as `device unavailable`, never as proof Roblox exited.
- Keep secrets (private links, access codes, Job IDs, Discord webhooks) out of logs, diagnostics, and terminal listings.
- Never add anti-AFK macros, gameplay input automation, credential/cookie extraction, or CAPTCHA/2FA bypass.
- All builds and verification are performed locally; no CI or GitHub Actions workflows are used.

## Local Verification

### Rust (Windows)

```powershell
cargo fmt --check
cargo check --locked --all-targets
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
git diff --check
```

### Android CLI Cross-Check & Shell Scripts (WSL)

```bash
cargo clippy --locked --target aarch64-linux-android -- -D warnings
bash -n install.sh uninstall.sh scripts/build-android-wsl.sh scripts/build-apk-wsl.sh
```

### Android APK (WSL)

```bash
bash scripts/build-apk-wsl.sh
```

See [Releasing](RELEASING.md) for building all release artifacts and [Versioning](VERSIONING.md) for version bumps.
