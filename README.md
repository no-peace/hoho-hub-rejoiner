# Hoho Rejoiner

Hoho Rejoiner is a recovery tool for any Roblox experience on Android. It has two independent components: an Android APK that observes visible disconnect UI through Accessibility, and a Rust CLI that monitors configured Roblox app processes. The CLI runs locally in Termux and has an experimental Windows host mode for one already-connected ADB device (emulator, physical phone, or cloud phone). Both support configurable Roblox Place IDs and share/private-server links.

**Rust CLI version:** `0.1.0`  
**Android APK version:** `0.6.0`  
**CLI command:** `rejoiner`  
**Runtime:** Android/Termux is the established local mode. Windows has experimental single-device ADB monitoring in source, with MuMu as the first emulator target; build and device verification are pending.

Root is optional. The APK can use an explicitly enabled, verified root shell for force-stop. The Rust CLI does not request root during normal operation.

## What it does

- Saves multiple named Roblox game profiles, including public Place IDs, private/share links, and private-server access-code profiles.
- Opens an interactive profile picker when `rejoiner start` is run, so you choose which saved experience to launch and monitor.
- Validates package identifiers, Place IDs, supported Roblox links, and retry settings.
- Detects whether each configured Android app process is present.
- Requests a package-scoped Roblox launch when the process remains absent after the configured checks.
- Verifies a requested cold launch by waiting for the process to appear.
- Counts only confirmed cold starts. An already-running app, a rejected request, or a request that never produces an observed process does not increment the counter.
- Supports optional Discord webhook event notifications with bounded retries and duplicate suppression.
- Saves device diagnostics, monitor status, and operational logs with restrictive file permissions.
- Enforces a single active monitor in Termux, with graceful shutdown through Ctrl+C or `rejoiner stop` from another Termux session. The experimental Windows ADB mode is foreground-only and does not yet have a Windows-native single-instance lock.
- Provides an Android AccessibilityService that can detect selected disconnect/error UI and click visible reconnect controls.
- Offers optional root force-stop in the APK, with root checks and shell operations performed off the UI thread.

## Android APK

The APK is the graphical Android component. It supports one configured Roblox package and provides:

- Accessibility-based detection of selected disconnect/error messages.
- Bounded accessibility-tree traversal and reconnect-button matching.
- Automatic launch fallback when no supported reconnect control can be clicked.
- Explicit Start monitoring / Stop monitoring controls.
- Optional Discord webhook notifications.
- Optional libsu-based root force-stop; root is disabled by default.
- First-run guidance for Accessibility and battery settings.

See the [Android APK guide](android/README.md) for installation, setup, build instructions, and limitations.

## Detection limitations

The Rust CLI detects process presence only, both in local Termux mode and through ADB. It cannot detect a disconnect or kick screen while the Roblox process remains alive. The APK adds UI-level detection, but only for text and controls Roblox exposes through Android Accessibility. Neither component can prove that Roblox successfully joined a server merely because Android accepted a launch request.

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

## Prebuilt Android downloads

When a compiled Android/Termux binary is attached to a GitHub Release, download the asset matching your device architecture from the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases). The executable is named `rejoiner-android-<architecture>` and does not use a Windows `.exe` extension. Do not download an asset for a different architecture.

The source installer below remains available and builds the executable locally in Termux. A prebuilt download is optional; it is not required to install from source.

## First-time setup

Run:

```sh
rejoiner doctor
rejoiner setup
rejoiner validate
```

The setup wizard creates named game profiles. Multiple profiles may point to the same Roblox app package, so you can save many experiences for one Roblox installation. It detects installed Roblox packages and suggests one automatically. For each profile, choose one destination type:
- **Public experience:** enter a numeric Place ID or paste a public Roblox game URL such as `https://www.roblox.com/games/123456789/Game-Name`. Rejoiner extracts and stores the Place ID.
- **Private server link:** paste a supported Roblox share/private-server URL. The value is stored but never shown in the profile menu or ordinary listings.
- **Private server access code:** enter a Place ID or public game URL, then provide the private access code and optional Job ID.

Existing configurations are preserved by default: setup offers to add another profile, replace everything only after an explicit confirmation, or cancel. Recommended monitoring settings are used automatically; advanced tuning and Discord notifications are optional. Private links, access codes, and webhook URLs are entered without terminal echo. The supported previous-configuration import behavior remains available when the active config is missing.

## Commands

| Command | Description |
|---|---|
| `rejoiner` | Show current status and setup guidance |
| `rejoiner setup` | Add a profile, explicitly replace the configuration, or cancel |
| `rejoiner config show` | Show settings with private values redacted |
| `rejoiner config validate` | Validate the saved configuration |
| `rejoiner validate` | Validate the saved configuration |
| `rejoiner doctor` | Check Termux/device readiness and save a diagnostic report |
| `rejoiner doctor --check-root` | Explicitly request a root availability check |
| `rejoiner status` | Show monitor and configured-target status |
| `rejoiner status --json` | Print machine-readable status |
| `rejoiner paths` | Show configuration, data, log, report, and runtime paths |
| `rejoiner start` | Open the profile picker, then monitor the selected profile; Ctrl+C stops it |
| `rejoiner start --target NAME` | Start one profile directly by name; a package identifier works only when it maps to one profile |
| `rejoiner start --all` | Monitor all enabled profiles with distinct package IDs; no single profile is preselected |
| `rejoiner restart` | Gracefully stop the active monitor and start it again in the foreground |
| `rejoiner stop` | Request graceful shutdown from another Termux session |
| `rejoiner target list` | List saved profiles and destination types without exposing private values |
| `rejoiner target add` | Add a game profile through guided, secret-safe prompts |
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

- Termux: `$HOME/.config/hoho-rejoiner/config.json`
- Windows: `%APPDATA%\hoho-rejoiner\config.json` by default

Use `rejoiner paths` to print the exact paths selected on the current platform.

A complete example is available in [config.example.json](config.example.json). The file can contain private server access details and a Discord webhook URL. Do not commit your real configuration or share it publicly.

Use `rejoiner target add/list/remove/enable/disable` to manage profiles without replacing the entire configuration. `rejoiner start` lists every saved profile, including disabled entries; disabled profiles must be enabled before they can be selected. Public Place IDs are safe to display, but private URLs and access codes are always redacted. Selecting one profile sends its saved destination to Android before process monitoring starts; Android accepting that request does not prove that the intended server join succeeded. Target removal requires typing `REMOVE` to confirm. The main settings control:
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

See the [installation guide](docs/INSTALLATION.md), [configuration guide](docs/CONFIGURATION.md), [profile menu and setup behavior](docs/PROFILE-MENU-AND-SETUP.md), [troubleshooting guide](docs/TROUBLESHOOTING.md), [development guide](docs/DEVELOPMENT.md), [implementation specification](docs/RUST-TERMUX-REWRITE.md), and [engineering plan](docs/PLAN.md).

Manual checks (do not run CI):

```sh
cargo fmt --check
cargo check --workspace
cargo clippy --all-targets -- -D warnings
cargo test
bash -n install.sh
bash -n uninstall.sh
```

A successful host build does not replace physical-device testing of Android process visibility, launch intents, battery behavior, root-manager behavior, and Roblox UI detection. The APK and CLI are independent; do not run both against the same Roblox package at the same time.

## Experimental Windows / ADB single-device mode

The Rust source includes a shared device backend for local Termux and one selected ADB device. This supports the same process-based recovery loop on a Windows host when an Android emulator, physical phone, or cloud phone is already running and reachable over ADB.

This mode is **experimental and not yet build-verified**. The commands below describe the current source implementation; use them after building the Windows executable locally.

```powershell
# List connected ADB devices
rejoiner adb list

# Connect a Wi-Fi phone, cloud phone, or MuMu endpoint
rejoiner adb connect HOST:PORT

# For MuMu, inspect the live endpoints reported by its CLI
rejoiner mumu endpoints

# Assign one exact ADB serial to an existing game profile
rejoiner target device "Profile Name" SERIAL

# Start the selected profile on that device
rejoiner start --target "Profile Name"
```

The selected serial is checked before monitoring, and every device-specific ADB command is scoped with `-s SERIAL`. Root is not required for package detection, process detection, or relaunch. Optional root-gated force-stop support exists in the backend but is not currently called by the monitor.

On Windows, stop the foreground monitor with Ctrl+C. Cross-session `rejoiner stop` / `restart`, automatic MuMu startup, profile-to-VM assignment, automatic reconnect after ADB loss, and multi-instance monitoring are not implemented. A visible Roblox process does not prove a healthy server session, and an accepted VIEW intent does not prove a successful join.

## MuMu Player and ADB testing

The Windows-hosted MuMu ADB investigation, reproducible commands, verified one-instance results, ARM64 build record, Termux smoke test, root-status caveats, and staged multi-instance design are documented in [Device Testing Record and MuMu ADB Integration](docs/DEVICE-TESTING-AND-MUMU-ADB.md). The Rust source now includes an **experimental single-device Windows/ADB mode** for an already-running emulator, physical Android phone, or cloud phone that exposes ADB. It is not yet a verified release: the Windows build and device smoke test are still pending. It does not automatically boot MuMu or manage multiple instances. See [MuMu Windows Controller](docs/MUMU-WINDOWS-CONTROLLER.md).


## Windows / MuMuPlayer controller

The Windows build is a separate host-side controller. It uses MuMu's own CLI to discover and start/stop emulator instances, then uses the ADB serial belonging to each live VM. It does not use Termux paths or require an Android `HOME` directory.

Install the published Windows binary from PowerShell:

```powershell
irm https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install-windows.ps1 | iex
```

For multiple Roblox accounts:

1. Create a separate MuMu instance for each account.
2. Sign into the intended Roblox account normally inside each instance.
3. Add the corresponding account in Rejoiner's **Manage Accounts** menu.
4. Choose **Assign MuMu instance** for each account.
5. Run `rejoiner start --all` to monitor the assigned instances.

Useful commands:

```powershell
rejoiner mumu list
rejoiner mumu endpoints
rejoiner target list
rejoiner start --all
rejoiner status
rejoiner stop
```

The controller waits for the assigned VM and Android boot to become ready, connects to its current ADB endpoint, verifies Roblox is installed, launches the configured experience, and monitors that VM independently. ADB endpoints are discovered from MuMu inventory and are never inferred from fixed VM-index port formulas.

Roblox sign-in remains user-controlled. Rejoiner does not extract cookies or session tokens, copy private app databases, or automate password/CAPTCHA entry. A cloned MuMu instance can inherit the source instance's Roblox login state, so verify the account shown in each clone before assigning it.

See [Windows MuMu Controller](docs/MUMU-WINDOWS-CONTROLLER.md), [Roblox session research](docs/ROBLOX-SESSION-RESEARCH.md), and [Installation](docs/INSTALLATION.md).
