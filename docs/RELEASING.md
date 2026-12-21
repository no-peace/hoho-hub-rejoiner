# Building and publishing releases

Releases are built manually on the maintainer's Windows PC. Do not use GitHub Actions or CI for this workflow.

## Build requirements

- Rust toolchain installed on the maintainer PC or WSL 2.
- Android NDK installed locally.
- For the PowerShell all-in-one build: `cargo-ndk` (`cargo install cargo-ndk --locked`).
- For the WSL build path: NDK Linux x86_64 LLVM toolchain and Rust Android targets; `scripts/build-android-wsl.sh` installs missing Rust targets when required.

The Android NDK is required only on the maintainer's build machine. Rust's Android targets need the NDK's LLVM linker, Android sysroot, and target libraries. End users do not install the NDK or compile anything.

To keep the NDK removable, install it in a dedicated directory such as `tools/android-ndk` inside the repository, and set `ANDROID_NDK_HOME` only for the build session. Removing that directory and clearing the environment variable removes the temporary toolchain. Do not install it globally unless you want Android development tools for other projects.

## Build all release binaries

### PowerShell build

From the repository root in PowerShell:

```powershell
cargo install cargo-ndk --locked
$env:ANDROID_NDK_HOME = "C:\path\to\android-ndk"
.\scripts\build-release.ps1
```

The scripts produce versioned assets using the format `rejoiner-<os>-<arch/type>-v<version>[.<ext>]`:

| Asset | Target |
|---|---|
| `rejoiner-android-aarch64-v<version>` | Android ARM64 (Termux CLI) |
| `rejoiner-android-armv7-v<version>` | Android ARMv7 (Termux CLI) |
| `rejoiner-android-i686-v<version>` | Android x86 (Termux CLI) |
| `rejoiner-android-x86_64-v<version>` | Android x86_64 (Termux CLI) |
| `rejoiner-android-apk-v<apk_version>.apk` | Android Accessibility APK (built via `scripts/build-apk-wsl.sh`) |
| `rejoiner-windows-x86_64-v<version>.exe` | Windows x64 |
| `SHA256SUMS.txt` | SHA-256 checksums for all binaries |

Use `-AndroidOnly` to skip the Windows binary. Use `-WindowsOnly` to build the Windows binary without an NDK. The script checks that each target output exists and generates checksums from the actual artifacts.

### WSL build (without cargo-ndk)

When the NDK is installed inside WSL (default fallback: `$HOME/Android/android-ndk-r29`), build Windows first, then add Android assets without deleting the Windows executable:

```powershell
.\scripts\build-release.ps1 -WindowsOnly -OutputDirectory "dist\release"
```

```bash
cd /mnt/c/Users/<user>/path/to/hoho-hub-rejoiner
bash scripts/build-android-wsl.sh dist/release
```

The WSL script builds all four Android ABIs with the NDK's API-23 Clang wrappers, preserves existing files in the output directory, and regenerates one combined `SHA256SUMS.txt`. Set `ANDROID_NDK_HOME` or `ANDROID_API_LEVEL` to override its defaults.

## Publish a stable release

1. Update the package version in `Cargo.toml` and keep the repository's version metadata consistent.
2. Run the local quality gates:
   ```powershell
   cargo fmt --check
   cargo check --locked --all-targets
   cargo test --locked
   cargo clippy --locked --all-targets -- -D warnings
   ```
3. Build the release artifacts with `scripts/build-release.ps1`.
4. Verify each binary's version output and checksum.
5. Create a GitHub Release whose tag exactly matches the manifest tag (for example, `v0.2.0`).
6. Upload every built binary and `SHA256SUMS.txt`.
7. Publish the release.
8. Only after the published assets are available, edit `updates/stable.json` (and keep `updates/stable.env` synchronized):
   ```json
   {
     "schema_version": 1,
     "enabled": true,
     "channel": "stable",
     "version": "0.2.0",
     "tag": "v0.2.0",
     "apk_version": "0.7.0"
   }
   ```

Set `enabled` to `false` to stop offering that release. The manifest is the maintainer's rollout switch. Do not set it to true before the release and all expected assets are published.

### Zero-APK live rules updates (Android app)

To push new Roblox disconnect messages or reconnect button labels to Android app users **without** building or installing a new APK, increment `rules_version` and edit `updates/rules.json` on `main`. The Android app syncs `updates/rules.json` automatically in the background and applies it immediately.

### Full Android app auto-updates

When releasing a new Android app version (`apk_version`), keep a persistent Android release keystore outside the repository (for example `%USERPROFILE%\.hoho-rejoiner-signing\signing.env` with `HOHO_KEYSTORE_PATH`, `HOHO_KEYSTORE_PASSWORD`, `HOHO_KEY_ALIAS`, and `HOHO_KEY_PASSWORD`) so `scripts/build-apk-wsl.sh` produces a release-signed APK using the same certificate across upgrades. Upload `rejoiner-android-apk-v<apk_version>.apk` and include its SHA-256 entry in `SHA256SUMS.txt` (or `SHA256SUMS-apk.txt`) on the matching GitHub Release before enabling `updates/stable.json`. The Android app verifies SHA-256 in private cache and installs directly via Android's `PackageInstaller.Session` (or silently on rooted devices with root mode enabled).

## Rollback

To stop offering a problematic update, set `enabled` to `false`. Clients that already installed the update will not automatically downgrade; publish a higher version containing the fix.

During installation, clients keep the previous executable only as a temporary rollback copy. They restore it if verification fails and remove it after a successful install.

## Release checklist

- [ ] Windows x64 executable built and version-checked.
- [ ] Android binaries built for every ABI claimed in release notes.
- [ ] Every binary matches the tag's version.
- [ ] `SHA256SUMS.txt` includes all executable assets.
- [ ] GitHub Release is published, not draft or prerelease.
- [ ] Stable manifest version and tag exactly match the release.
- [ ] `enabled` remains false until all assets are confirmed available.
- [ ] No Cargo target directory, NDK, or source build folder is uploaded.
- [ ] No CI or GitHub Actions workflow was run.
