# Hoho Rejoiner

A configurable Roblox experience recovery tool for Android and Termux.

**Development release: v0.1.0**

Hoho Rejoiner is designed for multiple Roblox Android app targets and is not limited to a specific game or experience.

## Quick start

Install Git and run the installer from Termux:

```sh
pkg update
pkg install git
git clone -b rust-termux-rewrite https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
bash install.sh
```

The installer checks the Termux environment, architecture, and free storage; offers to install Rust and native build tools using Termux packages; builds a release executable; and installs `rejoiner` into `$PREFIX/bin`. The command is then available from any directory.

During installation, you can optionally configure a shell alias. The installer checks PATH commands, shell built-ins/keywords, and known startup-file aliases/functions before adding it. It refuses detected conflicts, backs up the shell configuration, and changes only its own managed block. Alias setup is optional; `rejoiner` works without it.

You can change or replace the managed alias later by running `bash install.sh` again and choosing a new name. The installer removes only its own previous alias block, checks the new name again, and backs up the startup file before updating it.

Uninstall the command with:

```sh
bash uninstall.sh
```

The uninstaller attempts a verified graceful stop, removes only the Rejoiner-managed alias block, and preserves configuration, logs, and reports by default. Deleting user data requires a separate explicit confirmation.

For development builds, set `HOHO_REJOINER_REF` to the branch or tag to install. The current development default is `rust-termux-rewrite`.

## Commands

| Command | Purpose |
|---|---|
| `rejoiner` | Show current status and setup guidance |
| `rejoiner setup` | Create or replace target configuration |
| `rejoiner validate` | Validate saved configuration |
| `rejoiner doctor` | Check Termux/device readiness and save a diagnostic report |
| `rejoiner status` | Show monitor and configured-target status |
| `rejoiner status --json` | Print machine-readable status |
| `rejoiner paths` | Show configuration, data, log, report, and runtime paths |
| `rejoiner start` | Start foreground process monitoring. Press Ctrl+C to stop |
| `rejoiner stop` | Request a graceful stop from another Termux session using the authenticated local control channel |

## Configuration

The configuration file is stored at:

```
$HOME/.config/hoho-rejoiner/config.json
```

Each target has:
- A friendly name.
- An Android package identifier.
- An optional Place ID.
- An optional private-server/share link.
- Optional access code and Job ID.
- An enabled/disabled setting.

You can configure multiple targets for different Roblox apps and experiences. The setup wizard collects Place IDs, links, access codes, Job IDs, and global retry settings; private values are entered without terminal echo. See [config.example.json](config.example.json) for every supported field. Keep private links and access codes private.

## Device diagnostics

Run `rejoiner doctor` inside Termux. It checks Termux markers, Android system properties, and required Android/Termux commands. A timestamped JSON report is saved under:

```
$HOME/.local/state/hoho-rejoiner/reports/
```

The report does not include target access codes or private server links. Root access is optional and is not requested by the diagnostic.

## Product behavior

- Any Roblox experience can be configured by its Place ID or supported Roblox link.
- Process presence alone does not prove that a Roblox session is connected.
- Disconnect/kick-screen detection must be validated using an actual UI observation capability before it can be considered reliable.
- Foreground operation is the default; Ctrl+C is the normal stop method.
- The current monitor detects whether the configured Android app process exists and can request a cold launch when it is absent. It does not yet detect disconnect or kick overlays while Roblox remains open. Cross-session stop and managed installation are available. Accessibility observation and notification delivery are still in progress.

## Development

See:
- [Rust implementation plan](docs/RUST-TERMUX-REWRITE.md)
- [Screen-detection research](docs/audit/2026-12-14-roblox-screen-detection-research.md)
- [Development and release policy](docs/DEVELOPMENT.md)
- [Changelog](CHANGELOG.md)

Local verification commands:

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

Device-specific behavior must also be verified on Termux. No CI workflow is used.
