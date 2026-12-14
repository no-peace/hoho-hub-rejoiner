# Hoho Rejoiner

Hoho Rejoiner is a configurable Android/Termux command-line utility that monitors Roblox app processes and requests a launch when a configured app is no longer detected. It supports any Roblox experience through configurable Place IDs and Roblox share/private-server links.

**Current development version:** `0.1.0`  
**Command:** `rejoiner`  
**Runtime:** Android + Termux

Root access is not required during normal operation. `rejoiner doctor --check-root` is the only opt-in root availability check; root-based force-stop is not currently implemented.

## What it does

- Configures multiple Roblox Android app targets.
- Validates package identifiers, Place IDs, supported Roblox links, and retry settings.
- Detects whether each configured Android app process is present.
- Requests a package-scoped Roblox launch when the process remains absent after the configured checks.
- Verifies a requested cold launch by waiting for the process to appear.
- Counts only confirmed cold starts. An already-running app, a rejected request, or a request that never produces an observed process does not increment the counter.
- Supports optional Discord webhook event notifications with bounded retries and duplicate suppression.
- Saves device diagnostics, monitor status, and operational logs with restrictive file permissions.
- Enforces a single active monitor, with graceful shutdown through Ctrl+C or `rejoiner stop` from another Termux session.

## Important detection limitation

The Termux monitor currently detects Android process presence. A Roblox disconnect or kick screen can remain visible while the app process is alive, so process monitoring alone cannot identify every disconnected session. Hoho Rejoiner does not claim that an accepted Android launch request means Roblox joined a server.

Screen-level observation requires a separately integrated and device-verified Android AccessibilityService bridge. It is not enabled by the Termux CLI at this stage.

## Installation

Install Termux from a trusted distribution source and keep Termux add-ons from the same source. Open Termux and run:

```sh
pkg update
pkg install git
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
bash install.sh
```

The installer:
1. Verifies that it is running inside Termux.
2. Checks device architecture and available storage.
3. Installs the Termux Rust toolchain and build requirements using `pkg`.
4. Fetches the selected repository ref and builds the release executable.
5. Verifies the executable before replacing the installed command.
6. Installs `rejoiner` into `$PREFIX/bin`.

No upstream `rustup` installer is used. The installer uses Termux's packaged Rust toolchain.

The installer runs initial device diagnostics, then offers first-time configuration if no configuration exists. It may also offer optional shell alias setup. It never edits shell startup files without your confirmation. It checks known command and alias conflicts, backs up the file, and edits only its own managed block.

To upgrade, run `bash install.sh` again from the repository checkout. The installer builds and verifies the new binary before replacing the current one.

## First-time setup

Run:

```sh
rejoiner doctor
rejoiner setup
rejoiner validate
```

The setup wizard supports multiple targets. When the new configuration file is missing, the application also checks the standard previous checkout locations for an existing configuration and imports supported settings into the new schema. The source file is left unchanged. Set `HOHO_REJOINER_IMPORT_CONFIG` to import from a custom path. For each target, provide:
- A unique friendly name.
- The Android package identifier installed on your device.
- A Place ID, or a supported Roblox HTTPS share/private-server link.
- Optional access code and Job ID when using a Place ID.

Private links, access codes, and the Discord webhook URL are entered without terminal echo. Keep the configuration file private.

## Commands

| Command | Description |
|---|---|
| `rejoiner` | Show current status and setup guidance |
| `rejoiner setup` | Create or replace the configuration |
| `rejoiner config show` | Show settings with private values redacted |
| `rejoiner config validate` | Validate the saved configuration |
| `rejoiner validate` | Validate the saved configuration |
| `rejoiner doctor` | Check Termux/device readiness and save a diagnostic report |
| `rejoiner doctor --check-root` | Explicitly request a root availability check |
| `rejoiner status` | Show monitor and configured-target status |
| `rejoiner status --json` | Print machine-readable status |
| `rejoiner paths` | Show configuration, data, log, report, and runtime paths |
| `rejoiner start` | Start foreground monitoring; Ctrl+C stops it |
| `rejoiner restart` | Gracefully stop the active monitor and start it again in the foreground |
| `rejoiner stop` | Request graceful shutdown from another Termux session |
| `rejoiner target list` | List configured targets without exposing private values |
| `rejoiner target add` | Add a target through guided, secret-safe prompts |
| `rejoiner target remove NAME` | Remove a target after explicit confirmation |
| `rejoiner target enable NAME` | Enable a configured target |
| `rejoiner target disable NAME` | Disable a configured target |
| `rejoiner test TARGET` | Send one manual launch request for a configured target |
| `rejoiner logs` | Show the latest operational log entries |
| `rejoiner logs --lines 250` | Show a chosen number of recent log entries |
| `rejoiner update` | Check the latest published version and show upgrade instructions |
| `rejoiner version` | Show the installed version |
| `rejoiner --version` | Show the installed version |

A manual `test` launch is not counted by the monitor and does not prove that a server join succeeded.

## Configuration

The configuration is stored at:

```
$HOME/.config/hoho-rejoiner/config.json
```

A complete example is available in [config.example.json](config.example.json). The file can contain private server access details and a Discord webhook URL. Do not commit your real configuration or share it publicly.

Use `rejoiner target add/list/remove/enable/disable` to manage targets without replacing the entire configuration. Target removal requires typing `REMOVE` to confirm. The main settings control:
- Detection strictness: aggressive, balanced, or conservative.
- Normal and suspect polling intervals.
- Launch verification timeout.
- Recovery cooldown and maximum backoff.
- Maximum consecutive failures.
- Exponential backoff multiplier.
- Optional Discord webhook notifications.

## Diagnostics and files

Run `rejoiner doctor` to inspect the Termux environment, Android properties, available storage, required commands, installed package identifiers containing `roblox`, and configuration validity. Use `rejoiner doctor --check-root` only if you explicitly want to request a root availability check. The command writes a timestamped JSON report without including private target links, access codes, or webhook credentials.

`rejoiner paths` prints the exact locations used by the application:

- Configuration: `$HOME/.config/hoho-rejoiner/config.json`
- Data/status: `$HOME/.local/share/hoho-rejoiner/`
- Logs: `$HOME/.local/state/hoho-rejoiner/logs/rejoiner.log`
- Reports: `$HOME/.local/state/hoho-rejoiner/reports/`
- Runtime control: `$HOME/.cache/hoho-rejoiner/`

Application directories use owner-only permissions on Unix-like systems. Configuration, reports, status, and logs are restricted to the current Termux user.

## Background operation

Foreground monitoring is the default. Android and device manufacturers may stop background processes; battery-unrestricted settings and an optional Termux wake lock can improve reliability but cannot guarantee uninterrupted operation. Termux:Boot is not required for normal foreground use.

## Uninstall

Run from the repository checkout:

```sh
bash uninstall.sh
```

The uninstaller attempts a graceful stop, removes the installed executable and the managed shell alias block, and preserves configuration, logs, and reports by default. User data deletion requires a separate explicit confirmation.

## Development and verification

See the [installation guide](docs/INSTALLATION.md), [configuration guide](docs/CONFIGURATION.md), [troubleshooting guide](docs/TROUBLESHOOTING.md), [development guide](docs/DEVELOPMENT.md), [implementation specification](docs/RUST-TERMUX-REWRITE.md), and [engineering plan](docs/PLAN.md).

Manual checks (do not run CI):

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
bash -n install.sh
bash -n uninstall.sh
```

A successful host build does not replace physical-device testing of Android process visibility, launch intents, battery behavior, and Roblox UI detection.
