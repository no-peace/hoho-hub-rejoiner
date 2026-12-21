# Installation and upgrades

Hoho Rejoiner ships as two platform-specific builds from one Rust codebase:

- **Android / Termux:** runs directly on the Android device, with optional root support.
- **Windows:** runs on the PC and controls MuMuPlayer instances through MuMu's CLI and ADB.

End users install prebuilt binaries. They do not need Rust, Cargo, Git, Clang, the Android NDK, or a compiler.

> **Current release status (2026-12-18):** The stable channel is disabled and no matching GitHub Release is published. Both public installers intentionally refuse installation until the maintainer publishes the required assets and enables the manifest. Local source builds are available to maintainers; this is not yet a public stable download.

## Android / Termux

Install the official Termux app, then run:

```sh
pkg install curl
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
```

The installer detects the Android ABI, reads the flat `updates/stable.env` release manifest, and stops immediately when the maintainer has disabled the stable channel. The Rust self-updater continues to read `updates/stable.json` for compatibility with already-installed builds; a Rust unit test verifies that both manifests contain identical values. When enabled, it downloads the matching binary from the configured stable GitHub Release, verifies SHA-256 and the executable version, then replaces the installed binary. If an installation attempt fails after the previous executable has been moved, the exit handler attempts to restore it. The installer does not build from source or overwrite the account configuration.

Supported Android ABIs are published only when matching release assets exist (versioned as `rejoiner-android-<abi>-v<version>`):

- ARM64: `rejoiner-android-aarch64-v0.1.0`
- ARMv7: `rejoiner-android-armv7-v0.1.0`
- x86: `rejoiner-android-i686-v0.1.0`
- x86_64: `rejoiner-android-x86_64-v0.1.0`

Optional in Termux for in-game disconnect-screen OCR (in addition to crash/exit recovery):

```sh
pkg install -y tesseract
```

If the current stable release does not contain the matching asset, installation stops with an error instead of downloading the wrong architecture.

After installation:

```sh
rejoiner setup
rejoiner doctor
rejoiner start
```

Root is optional. Non-root mode uses Android's supported launch mechanisms and does not pretend it can force-stop apps when Android denies that permission.

## Windows / MuMuPlayer

Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install-windows.ps1 | iex
```

The installer reads `updates/stable.json` first and refuses to install while `enabled` is false. When the channel is enabled, it requires a published GitHub Release matching the manifest tag, verifies the Windows x64 asset against `SHA256SUMS.txt`, checks the executable version, and installs it under:

```text
%LOCALAPPDATA%\\Programs\\HohoRejoiner
```

It adds that directory to the current user's PATH. Open a new terminal after installation.

### First-time MuMu setup

1. Install MuMuPlayer and create one emulator instance per Roblox account.
2. Open Roblox manually in each instance and sign into the intended account through Roblox's normal login UI.
3. In Rejoiner, open **Manage Accounts** and add an account for each instance.
4. Select **Assign MuMu instance** and choose the corresponding VM index.
5. Confirm the account/game/instance mapping with `rejoiner target list`.
6. Run `rejoiner mumu list` to inspect live MuMu inventory.
7. Start monitoring with `rejoiner start --all`.

Each enabled Windows account must have a distinct MuMu VM or ADB device assignment. Rejoiner resolves the ADB endpoint from MuMu's current inventory; it does not assume fixed port numbers.

Useful commands:

```powershell
rejoiner
rejoiner mumu list
rejoiner mumu endpoints
rejoiner target list
rejoiner start --all
rejoiner status
rejoiner stop
rejoiner doctor
```

Rejoiner can start an assigned stopped MuMu VM, wait for Android boot completion, connect to that instance's ADB endpoint, verify Roblox is installed, launch the saved destination, and monitor the Roblox process independently. It does not silently log into Roblox or copy authentication sessions between instances.

## Account configuration and migration

The configuration is stored outside the executable and is preserved across upgrades.

- Android: `$HOME/.config/hoho-rejoiner/config.json`
- Windows: `%APPDATA%\\hoho-rejoiner\\config.json`

The setup process can import the original Python `roblox_rejoin_noroot_config.json` accounts and game catalogue where compatible. It does not import anti-idle behavior or forced-restart settings.

Private-server links, access codes, and Job IDs are preserved in the account configuration. Keep the configuration file private; it may contain account-specific destination links.

## Updates

The application checks the GitHub stable manifest no more than once per 24 hours. The maintainer controls whether a new stable version is offered by editing `updates/stable.json`:

- `enabled: false`: clients do not offer the new update, and both the Termux and Windows installers refuse to install from the stable channel.
- `enabled: true`: clients compare the configured version/tag with their installed version and ask before installing. The matching published release and required platform assets must already exist.

The matching GitHub Release must be published with the correct platform assets and `SHA256SUMS.txt` before enabling the switch. Users can also run `rejoiner update` for a manual check.

## Troubleshooting

- `rejoiner doctor`: inspect the installation and platform capabilities.
- `rejoiner mumu list`: inspect the current MuMu VM inventory.
- `rejoiner adb list`: inspect ADB-connected devices.
- If a MuMu instance was cloned, verify its Roblox account manually before assigning it. Cloning can copy the source instance's app data and existing login state.
- If an Android ABI is missing from a release, wait for the maintainer to publish that architecture; do not install a different ABI's executable.

## Android background behavior

Foreground monitoring is the supported default. Android and OEM battery managers may stop background processes. Battery-unrestricted settings and a Termux wake lock may improve reliability but cannot guarantee continuous operation. Termux:Boot is optional and not required for normal use.
