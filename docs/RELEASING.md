# Building & Publishing Releases

Releases are built locally on the maintainer's PC (Windows + WSL 2). No CI or GitHub Actions are used.

## Build Requirements

- **Windows:** Rust `1.88+` (`cargo`), PowerShell.
- **WSL 2 (Android CLI + APK):**
  - Android NDK Linux x86_64 LLVM toolchain (default path: `$HOME/Android/android-ndk-r29`, override with `ANDROID_NDK_HOME`).
  - JDK 17, Gradle 8.5, and Android SDK 34 (default path: `$HOME/Android/apk-tools`, override with `ANDROID_APK_TOOLS`).
  - Persistent Android release signing keystore stored **outside** the repository (for example `%USERPROFILE%\.hoho-rejoiner-signing\signing.env` with `HOHO_KEYSTORE_PATH`, `HOHO_KEYSTORE_PASSWORD`, `HOHO_KEY_ALIAS`, and `HOHO_KEY_PASSWORD`).

## Release Asset Naming

All release assets use `rejoiner-<os>-<arch/type>-v<version>[.<ext>]`:

| Asset | Target |
| :--- | :--- |
| `rejoiner-windows-x86_64-v<version>.exe` | Windows x64 CLI |
| `rejoiner-android-aarch64-v<version>` | Android ARM64 Termux CLI |
| `rejoiner-android-armv7-v<version>` | Android ARMv7 Termux CLI |
| `rejoiner-android-i686-v<version>` | Android x86 Termux CLI |
| `rejoiner-android-x86_64-v<version>` | Android x86_64 Termux CLI |
| `rejoiner-android-apk-v<apk_version>.apk` | Release-signed Android APK |
| `SHA256SUMS.txt` | Unified SHA-256 checksums for all 6 files |

## Build Commands

1. Run Rust checks and build Windows x64:
   ```powershell
   cargo fmt --check
   cargo test --locked
   cargo clippy --locked --all-targets -- -D warnings
   .\scripts\build-release.ps1 -WindowsOnly
   ```
2. Build all 4 Android CLI ABIs and the release-signed Android APK in WSL:
   ```bash
   cd /mnt/c/Users/<user>/path/to/hoho-hub-rejoiner
   bash scripts/build-android-wsl.sh dist/release
   bash scripts/build-apk-wsl.sh dist/apk
   ```
   *(If running MuMu emulators on a 16 GB PC, run `wsl --shutdown` afterward to reclaim WSL RAM before booting any VM.)*
3. Stage all 6 artifacts into one upload folder (e.g. `dist/v<version>/`) and generate one unified `SHA256SUMS.txt` covering all 6 files.

## Publishing a Release (Public Release-Only Repo)

End-user binaries, installers (`install-windows.ps1`, `install.sh`, `uninstall.sh`), and update manifests (`updates/stable.json`, `updates/stable.env`, `updates/rules.json`) are published to the dedicated public release repository **`no-peace/hoho-hub-rejoiner-releases`** (zero source code), allowing this source repository to remain **private** while auto-updaters and one-line installers continue to work.

1. Sync `README.md`, `LICENSE`, `assets/hoho_logo.png`, `install-windows.ps1`, `install.sh`, `uninstall.sh`, and `updates/rules.json` to `no-peace/hoho-hub-rejoiner-releases` `main`.
2. Create and push the matching Git tag (e.g. `v0.1.7`) on `no-peace/hoho-hub-rejoiner-releases`.
3. Create a GitHub Release for that tag on `no-peace/hoho-hub-rejoiner-releases` (not draft, not pre-release), upload all 6 binaries + unified `SHA256SUMS.txt`, and publish.
4. Verify all 7 uploaded assets and SHA-256 digests on GitHub.
5. Update `updates/stable.json` and `updates/stable.env` with `"enabled": true` and matching `version`, `tag`, and `apk_version`, push to `no-peace/hoho-hub-rejoiner-releases` `main` (and keep the source repo's copy in sync + verified with `cargo test --locked`).

## Zero-APK Live Rules Updates (Android App)

To add new Roblox disconnect text patterns without releasing a new APK, increment `rules_version` and update `updates/rules.json` on `no-peace/hoho-hub-rejoiner-releases` `main`. The Android app syncs it automatically in the background.

## Rollback

Set `"enabled": false` in `updates/stable.json` and `enabled=false` in `updates/stable.env` on `no-peace/hoho-hub-rejoiner-releases` `main` to immediately pause installations and update prompts for a problematic release. Existing installs do not auto-downgrade; publish a fixed higher version to supersede it.
