# Hoho Rejoiner

Hoho Rejoiner is a device-side Roblox experience recovery utility. It supports **any Roblox experience** configured by Place ID, public game URL, private-server link, or private-server access code.

The repository contains two separate applications:

- **Rust CLI/controller** — runs locally in Android/Termux or on Windows. On Windows it manages MuMuPlayer instances and uses ADB to control their Android environments.
- **Android APK** — a separate app with best-effort Accessibility-based disconnect-screen observation. It has an independent version and lifecycle; APK work is outside the current Windows/login-recovery workstream.

**Rust CLI version:** `0.1.0` (development series)
**Android APK version:** `0.6.0` (independent)
**Executable:** `rejoiner`
**Rust MSRV:** 1.75

## Current support

| Runtime | Status | Notes |
|---|---|---|
| Android / Termux CLI | Primary runtime | Local package/process monitoring and launch recovery; root not required |
| Windows + MuMuPlayer | Implemented controller | VM discovery/start/stop, per-account VM assignment, ADB readiness/reconnect, and independent account monitor runtimes; continue to treat live Roblox session behavior as device-test dependent |
| Windows + explicit ADB serial | Supported backend path | For a device already reachable through ADB; MuMu assignment is preferred for MuMu-managed instances |
| Android APK | Separate product | Accessibility-based UI detection; not integrated with the Rust CLI monitor |

The project does not use CI/GitHub Actions. Verification is performed locally and on available devices.

## What it does

- Stores multiple named game/account profiles for any Roblox experience.
- Supports Place IDs, public game URLs, private/share-server links, and private-server access-code profiles.
- Provides guided setup, validation, profile selection, and profile management.
- Detects Roblox process presence and requests a launch when the configured recovery policy determines it is absent.
- Verifies cold launches by observing the process appear; launch acceptance alone is not counted as a confirmed cold start.
- Uses configurable polling, repeated absence checks, cooldowns, exponential backoff, and bounded retries.
- Supports optional Discord event notifications with bounded requests and duplicate suppression.
- Writes operational logs, status snapshots, and diagnostic reports.
- On Windows, discovers MuMu instances and their current ADB endpoints from MuMu inventory rather than guessing ports.
- Assigns each Windows account to a distinct MuMu VM and monitors separate devices independently.
- Reconnects to a refreshed MuMu ADB endpoint after recoverable transport failures.
- On Windows, `rejoiner login status ACCOUNT` performs read-only inspection of the assigned device's Roblox UI. It never starts MuMu or enters credentials, and reports `Unknown` when evidence is insufficient.

## Detection and recovery limits

The Windows/MuMu Rust monitor combines primary Roblox process checks with periodic visual session inspection. It captures the Android display actually hosting Roblox, runs Windows-native OCR, and uses UIAutomator as a fallback. Visual checks run asynchronously every 15 seconds so they do not block the fast process poll.

The Windows monitor checks the primary Roblox process and periodically inspects the Roblox screen for explicit disconnect, network-error, kick, and ban evidence. Disconnect/network errors require two consecutive observations before recovery. An accepted Android launch intent is only a request; it is not proof that Roblox rejoined. The monitor reports **FIXED** only after positive visual evidence of an active experience. If that evidence is not observed before the recovery deadline, it reports **NOT FIXED**; a later positive observation can still confirm recovery. Process presence, Loading, Home, Unknown, stale observations, and ADB/device errors are not treated as proof of an active experience.

An explicit experience ban, or three distinct kick-screen transitions within ten minutes, stops only the assigned MuMu VM and prevents automatic restart. The kick detector retains its latch across inconclusive visual probes so one persistent kick screen is not counted repeatedly. Loading, Home, Unknown, stale observations, and ADB/device errors do not trigger VM shutdown. A user-reported test suggested that disconnect recovery worked, but a reproducible live validation record for the current recovery flow is still outstanding. Kick/ban shutdown behavior has local classifier/state-machine tests but still needs controlled live validation. The APK's separate best-effort AccessibilityService is not used by the Rust monitor and has no state bridge into it.

## Install

**Release status (2026-12-18):** The stable channel is disabled and no matching GitHub Release is published yet. The public installers intentionally stop until the release assets are published and the maintainer enables the stable manifest. See [Installation and upgrades](docs/INSTALLATION.md).

### Android / Termux

Use the supported Termux installation procedure in [Installation and upgrades](docs/INSTALLATION.md). The installer uses the Termux package/tooling model; it does not run the upstream `rustup` installer.

### Windows / MuMuPlayer

Use the Windows installer documented in [Installation and upgrades](docs/INSTALLATION.md). Create and sign into each MuMu instance manually before assigning it. Rejoiner does not copy Roblox sessions or sign into Roblox automatically.

## Quick start

After installing, create profiles:

```sh
rejoiner doctor
rejoiner setup
rejoiner target list
```

Android / Termux:

```sh
rejoiner start
```

Windows:

```powershell
rejoiner mumu list
rejoiner
# Add accounts in Manage Accounts and assign a MuMu instance to each.
rejoiner start --all
```

Useful commands:

| Command | Purpose |
|---|---|
| `rejoiner` | Open the interactive menu on a terminal |
| `rejoiner setup` | Add or replace profiles through guided setup |
| `rejoiner start` | Select one profile and monitor it |
| `rejoiner start --target NAME` | Start one named profile |
| `rejoiner start --all` | Monitor all enabled profiles on distinct devices |
| `rejoiner stop` | Request graceful monitor shutdown |
| `rejoiner restart` | Restart the foreground monitor |
| `rejoiner status` | Show monitor status |
| `rejoiner status --json` | Machine-readable status |
| `rejoiner doctor` | Check platform/device readiness |
| `rejoiner paths` | Print resolved storage paths |
| `rejoiner target list` | List configured profiles |
| `rejoiner target add` | Add a profile |
| `rejoiner target remove NAME` | Remove a profile after confirmation |
| `rejoiner target enable/disable NAME` | Change profile state |
| `rejoiner test TARGET` | Send one manual launch request |
| `rejoiner logs` | View recent operational logs |
| `rejoiner update` | Check for a published stable update |
| `rejoiner version` | Show the installed version |

Windows-only commands:

```powershell
rejoiner mumu list
rejoiner mumu start VM_INDEX
rejoiner mumu stop VM_INDEX
rejoiner mumu endpoints
rejoiner adb list
rejoiner adb connect HOST:PORT
rejoiner target mumu "Account name" VM_INDEX
rejoiner target device "Profile name" SERIAL
```

`rejoiner login status ACCOUNT` requires the assigned device to already be running and performs read-only inspection with no input. Its likely-logged-in label is a UI indication, not proof of a server session. Roblox sign-in is manual; Rejoiner does not request, collect, or store Roblox usernames or passwords. Do not send passwords, cookies, recovery codes, or 2FA codes to anyone.

## Data and privacy

Use `rejoiner paths` to inspect the exact resolved paths. Defaults:

- Termux configuration: `$HOME/.config/hoho-rejoiner/config.json`
- Termux logs/reports: `$HOME/.local/state/hoho-rejoiner/`
- Windows configuration: `%APPDATA%\hoho-rejoiner\config.json`
- Windows logs/reports: `%LOCALAPPDATA%\HohoRejoiner\State\hoho-rejoiner\`

The JSON configuration may contain private-server URLs/access codes and a Discord webhook URL. Treat it as sensitive. See [Storage map](docs/STORAGE.md) and [Security model](docs/SECURITY.md).

## Documentation

Start at the [documentation index](docs/README.md).

- [Architecture](docs/ARCHITECTURE.md) — modules, platform boundaries, and runtime flow.
- [Storage map](docs/STORAGE.md) — where configuration, logs, reports, and runtime files live.
- [Security](docs/SECURITY.md) — secret handling and prohibited automation.
- [Architecture decisions](docs/decisions/README.md) — why major implementation and security choices were made.
- [Installation](docs/INSTALLATION.md) and [configuration](docs/CONFIGURATION.md).
- [Runtime modes](docs/MODES.md), [MuMu controller](docs/MUMU-WINDOWS-CONTROLLER.md), and [troubleshooting](docs/TROUBLESHOOTING.md).
- [Development](docs/DEVELOPMENT.md), [versioning](docs/VERSIONING.md), [releasing](docs/RELEASING.md), and [roadmap](docs/PLAN.md).
- [Device testing record](docs/DEVICE-TESTING-AND-MUMU-ADB.md) and [historical audit archive](docs/audit/README.md).
- [Windows + MuMu recovery-first release plan](docs/WINDOWS-MUMU-RECOVERY-RELEASE-PLAN.md) — kick/ban policy, VM-scoped shutdown, sign-in automation, and the three release tracks.

## Build and verify locally

Requirements: Rust 1.75 or newer. On the Windows host, MuMu Player and its ADB executable are needed for live MuMu testing. On Termux, use the Termux-packaged Rust toolchain.

```sh
cargo fmt --check
cargo check --locked
cargo test --locked
cargo clippy --locked -- -D warnings
bash -n install.sh
bash -n uninstall.sh
```

For Windows-specific source and runtime checks, build and run the commands on Windows. A successful compile/test suite does not replace a live device test. **Do not run CI or GitHub Actions.**

## Scope and safety

- No game-specific assumptions; any Roblox experience can be configured.
- No anti-AFK, macros, synthetic taps, movement, or gameplay input.
- No cookie/session-token extraction, private app-database copying, or session injection.
- No CAPTCHA bypass or 2FA automation.
- Roblox sign-in remains user-controlled.
- Do not claim a successful server join from process presence or launch acceptance.
- Do not run the APK and CLI monitor against the same Roblox package simultaneously.

## License

MIT. See [LICENSE](LICENSE).
