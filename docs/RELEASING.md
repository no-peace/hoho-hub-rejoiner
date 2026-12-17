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

The script produces:

| Asset | Target |
|---|---|
| `rejoiner-android-aarch64` | Android ARM64 |
| `rejoiner-android-armv7` | Android ARMv7 |
| `rejoiner-android-i686` | Android x86 |
| `rejoiner-android-x86_64` | Android x86_64 |
| `rejoiner-windows-x86_64.exe` | Windows x64 |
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
8. Only after the published assets are available, edit `updates/stable.json`:
   ```json
   {
     "schema_version": 1,
     "enabled": true,
     "channel": "stable",
     "version": "0.2.0",
     "tag": "v0.2.0"
   }
   ```

Set `enabled` to `false` to stop offering that release. The manifest is the maintainer's rollout switch. Do not set it to true before the release and all expected assets are published.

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
- [ ] No APK, Cargo target directory, NDK, or source build folder is uploaded.
- [ ] No CI or GitHub Actions workflow was run.
