# Publishing Android/Termux binaries

This guide describes how to publish compiled Rust CLI executables for users to download. GitHub Releases are used for binary downloads; build output under `target/` must stay out of the Git source tree.

## Important: these are Android executables

The Rust CLI uses Android/Termux facilities such as `pm`, `am`, and Android process inspection. It is not a Windows application. The binary is named `rejoiner` on-device and release assets use names such as:

- `rejoiner-android-aarch64`
- `rejoiner-android-armv7`
- `rejoiner-android-i686`
- `rejoiner-android-x86_64`

Only publish an architecture after building and verifying it for that exact Android/Termux target. Never rename one architecture's binary to make it appear compatible with another.

## Build a binary on a Termux device

On the Android device whose architecture you are building for:

```sh
pkg update
pkg install rust clang make git
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
cargo build --release --locked
```

Check the device architecture:

```sh
uname -m
```

Common mappings:

| `uname -m` | Release asset suffix |
|---|---|
| `aarch64` | `aarch64` |
| `armv7l` | `armv7` |
| `i686` | `i686` |
| `x86_64` | `x86_64` |

Prepare the asset and checksum:

```sh
mkdir -p dist
case "$(uname -m)" in
  aarch64) ARCH=aarch64 ;;
  armv7l) ARCH=armv7 ;;
  i686) ARCH=i686 ;;
  x86_64) ARCH=x86_64 ;;
  *) echo "Unsupported architecture"; exit 1 ;;
esac
install -m 755 target/release/rejoiner "dist/rejoiner-android-$ARCH"
"dist/rejoiner-android-$ARCH" --version
sha256sum "dist/rejoiner-android-$ARCH" > dist/SHA256SUMS.txt
```

The file in `dist/` is the actual executable to upload. Do not upload the entire `target/` directory. Do not commit generated binaries or build output to the source tree.

For other architectures, build on a matching Termux device or use a correctly configured Android NDK cross-compilation environment. A successful host build alone does not establish Android compatibility.

## Create a GitHub Release (website)

1. Open [Hoho Rejoiner Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases).
2. Select **Draft a new release**.
3. Choose an existing version tag, or create a new tag such as `v0.1.0` targeting the intended commit on `main`. Keep the tag consistent with `Cargo.toml`, `VERSION`, and the changelog.
4. Set the release title to the same version, for example `Hoho Rejoiner v0.1.0`.
5. Add a short summary of the changes and known limitations. Do not describe unverified device behavior as tested.
6. Under **Attach binaries by dropping them here or selecting them**, upload:
   - The architecture-specific `rejoiner-android-<architecture>` file(s) that were actually built and verified.
   - `SHA256SUMS.txt`.
7. Check the uploaded filenames and sizes. Do not upload private configuration files, logs, credentials, source build folders, or APKs from this CLI release process.
8. Select **Publish release**.

Users can then open the Releases page, download the asset matching their device architecture, and verify it with `sha256sum -c SHA256SUMS.txt` (run from the directory containing both files).

## Installer behavior

The current `install.sh` builds from source in Termux. This remains the reliable fallback and does not depend on a published release asset. Do not change it to require a prebuilt download until release assets exist for every architecture the installer claims to support.

## Release checklist

- [ ] Version in `Cargo.toml`, `VERSION`, and changelog agrees with the tag.
- [ ] `cargo fmt --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` were run locally and results recorded.
- [ ] Each uploaded binary was built for the architecture in its filename.
- [ ] Each binary's `--version` output matches the release.
- [ ] SHA-256 checksums were generated and uploaded.
- [ ] Real-device limitations and unverified behavior are stated.
- [ ] No CI or GitHub Actions workflow is needed for this manual release process.
