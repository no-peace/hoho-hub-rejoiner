<div align="center">
  <img src="assets/hoho_logo.png" alt="Hoho Hub Rejoiner Logo" width="120" />
  <h1>◈ Hoho Rejoiner</h1>
  <p><strong>Automatic Roblox crash, zombie-process, Home-screen, disconnect, and VM-closure recovery for Android &amp; Windows.</strong><br/>Works with any Roblox experience via Place ID, game URL, share link, private-server link, or access code — with built-in game search and live engine-log detection.</p>

  <p>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases/latest">
      <img src="https://img.shields.io/github/v/release/no-peace/hoho-hub-rejoiner?style=for-the-badge&label=RELEASE&color=0EA5E9&labelColor=0A0D14&logo=github&logoColor=38BDF8" alt="Latest Release" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/total?style=for-the-badge&label=TOTAL%20DOWNLOADS&color=22C55E&labelColor=0A0D14&logo=github&logoColor=4ADE80" alt="Total Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/stargazers">
      <img src="https://img.shields.io/github/stars/no-peace/hoho-hub-rejoiner?style=for-the-badge&label=STARS&color=F59E0B&labelColor=0A0D14&logo=github&logoColor=FBBF24" alt="GitHub Stars" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/network/members">
      <img src="https://img.shields.io/github/forks/no-peace/hoho-hub-rejoiner?style=for-the-badge&label=FORKS&color=38BDF8&labelColor=0A0D14" alt="GitHub Forks" />
    </a>
  </p>

  <p>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases/latest">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/latest/total?style=flat-square&label=Latest%20Downloads&color=0EA5E9&labelColor=111622" alt="Latest Release Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/commits/main">
      <img src="https://img.shields.io/github/last-commit/no-peace/hoho-hub-rejoiner?style=flat-square&label=Last%20Commit&color=38BDF8&labelColor=111622" alt="Last Commit" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/issues">
      <img src="https://img.shields.io/github/issues/no-peace/hoho-hub-rejoiner?style=flat-square&label=Issues&color=F59E0B&labelColor=111622" alt="Open Issues" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MITNC--1.0-22C55E?style=flat-square&labelColor=111622" alt="License MITNC-1.0" />
    </a>
    <img src="https://img.shields.io/badge/Platforms-Windows%20%C2%B7%20Android%20APK%20%C2%B7%20Termux-0EA5E9?style=flat-square&labelColor=111622" alt="Platforms" />
  </p>
</div>

- **Latest Release:** [`v0.2.2`](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest) — Rust CLI `v0.2.2` (Windows + Android/Termux) &amp; Android APK `v0.6.16`
- **License:** [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)
- **No compiler needed:** Prebuilt binaries and the signed Android APK are ready on the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).

## Which Version Should I Use?

| Type | Best For | Requirements | Download / Install |
| :--- | :--- | :--- | :--- |
| **1. Android App (APK)** | Phone-only users — easiest setup, no PC or terminal | Android 7.0+ (Android 11+ for screen OCR), no root needed | `rejoiner-android-apk-v0.6.16.apk` from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest) |
| **2. Windows PC + MuMuPlayer / LDPlayer** | Running 1 or more Roblox accounts on PC | Windows 10/11 x64 + MuMuPlayer, LDPlayer (14/9/4), or any ADB device | PowerShell one-liner or `rejoiner-windows-x86_64-v0.2.2.exe` |
| **3. Android Termux (Non-Root)** | Low-RAM phone CLI without root | Termux + Android 11–15 Wireless Debugging (`android-tools`, optional `tesseract`) | Termux one-liner (`install.sh`) |
| **4. Android Termux (Rooted)** | Rooted phones or rooted emulators (no reboot reconnects) | Termux + root manager (`su`, optional `tesseract`) | Termux one-liner (`install.sh`) |

> **Important:** Do **not** run the Android APK monitor and the Termux CLI monitor at the same time on the same Roblox package.

## Quick Setup

Full walkthroughs are in **[Installation &amp; Setup Guide](docs/INSTALLATION.md)**.

### 1. Android App (APK) — No PC, No Root, No Termux

1. Download and install **`rejoiner-android-apk-v0.6.16.apk`** from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).
2. Open **Hoho Rejoiner**, keep package `com.roblox.client` (or enter your cloned Roblox package), and search for a game or enter a **Place ID** / Roblox game / share / private-server link.
3. Choose a **Speed &amp; Timing** preset (**Fast**, **Balanced**, or **Low RAM**), keep **Show on-screen status HUD** enabled, and tap **Save settings**.
4. Complete the 3 permission steps shown in the app:
   - **Step 1 · Enable Accessibility** (Android 13–15 *"Restricted setting"* unlock: **Settings → Apps → Hoho Rejoiner → ⋮ → Allow restricted settings**, then enable Accessibility).
   - **Step 2 · Allow Unrestricted Battery**.
   - **Step 3 · Allow Display Over Other Apps** (powers the draggable HUD and Android 10–15 background relaunches).
5. Tap **Start monitoring** — Roblox opens immediately with the floating status HUD and notification (both clear immediately on Stop).

Full details: [Android APK Guide](android/README.md)

### 2. Windows PC + MuMuPlayer / LDPlayer (or ADB Emulator)

Install in **PowerShell** (SHA-256 verified, installs to `%LOCALAPPDATA%\Programs\HohoRejoiner` and updates `PATH`):

```powershell
irm https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install-windows.ps1 | iex
```

*(Or download **`rejoiner-windows-x86_64-v0.2.2.exe`** directly from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).)*

Reopen PowerShell, sign into Roblox inside each emulator instance, then run:

```powershell
rejoiner setup
# MuMuPlayer:
rejoiner mumu list
rejoiner target mumu "Account 1" 0
# OR LDPlayer (auto-discovers LDPlayer 14/9/4 & bundled adb.exe):
rejoiner ldplayer list
rejoiner target ldplayer "Account 1" 0

rejoiner doctor
rejoiner start --all
```

For other ADB emulators or USB phones, assign the device serial directly with `rejoiner target device "Account 1" <adb-serial>`. Full details: [Windows Emulator Controller (MuMuPlayer &amp; LDPlayer)](docs/MUMU-WINDOWS-CONTROLLER.md).

### 3. Android Phone (Non-Root) — Termux + Wireless Debugging

Install **Termux** from F-Droid or GitHub (avoid the outdated Play Store build), then run:

```bash
pkg update -y && pkg install -y curl android-tools tesseract
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
```

Enable **Developer options → Wireless debugging**, open **Settings** and **Termux** in **Split Screen**, pair once, then connect with the main port:

```bash
rejoiner adb pair <device-ip>:<pair-port>
rejoiner setup
rejoiner adb connect <device-ip>:<main-port>
rejoiner target device "Main Phone" <device-ip>:<main-port>
rejoiner doctor
rejoiner start
```

Full walkthrough (including reconnecting after a reboot): [Non-Root Android Guide](docs/NON-ROOT-ANDROID-GUIDE.md).

### 4. Android Phone (Rooted) — Termux CLI

```bash
pkg update -y && pkg install -y curl tesseract
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
rejoiner setup
rejoiner doctor
rejoiner start
```

Grant root when prompted. No Wireless Debugging or post-reboot ADB reconnect is required.

## Key Features

- **Game-Agnostic Engine Detection (`logcat`-first):** Reads Roblox's native `[FLog::...]` lifecycle and live Place ID from `adb logcat` across Windows MuMu/ADB, Non-Root Termux, and Root Termux — confirming active sessions (`Replicator created`) and Home-screen drops (`stage:LuaApp`) for **any** game and **any** language with zero hardcoded HUD words.
- **OS-Level Crash &amp; Zombie Recovery:** Detects hard crashes/exits and zombie/backgrounded processes (alive PID with no active foreground window) via Android ActivityManager/WindowManager display checks — even when OCR is disabled, while failing closed on transient system UI dialogs.
- **Visual Error-Modal Safety Net:** Uses on-device OCR (`Windows.Media.Ocr` with optional Tesseract fallback, Termux `tesseract`, or Android APK bundled ML Kit) strictly for numeric Roblox error modals (`256`, `257`, `260–262`, `264`, `266`, `268–279`, `291–292`, `517`, `529`, `769`, `772`, `1026`), kicks, bans (`267`/`600`), login screens, and CAPTCHA prompts.
- **Staggered Multi-VM Launch Queue &amp; Offline Guard:** Serializes `--all` cold launches (`launch_stagger_seconds`, default 15s, releasing early once `Replicator created` fires) and pauses cleanly in `waiting for network` when Roblox is unreachable instead of burning retry limits.
- **Automatic VM Reopen (Windows — MuMuPlayer &amp; LDPlayer):** If an assigned MuMuPlayer or LDPlayer VM crashes or is closed mid-session, Rejoiner automatically reopens the VM in the background, waits for Android boot, and relaunches Roblox immediately.
- **Live In-Monitor Controls (CLI):** Inside `rejoiner start`, use **↑/↓** (or **1–9**) to select an account, **P** to pause/resume just that account, **G** to switch its game live, and **S/Q/Esc/Ctrl+C** to stop.
- **Rolling Safety Limits:** Stops a target automatically on an explicit ban (`267`/`600`), **3 kicks in 10 minutes**, or **&gt;5 recoveries in 15 minutes**, with optional async Discord webhook alerts.
- **Floating Status HUD (APK):** Lightweight native HUD with live status badge, shared event log, **Minimize**, and **Stop**.
- **SHA-256 Verified Auto-Updates &amp; Clean Uninstall:** `rejoiner update` (CLI) and the in-app GitHub Releases updater (APK) verify SHA-256 against `SHA256SUMS.txt`. `rejoiner uninstall` removes binaries, config, logs, and PATH entries cleanly.

## CLI Command Reference

<details>
<summary><strong>Click to view all CLI commands</strong></summary>

| Command | Purpose |
| :--- | :--- |
| `rejoiner` | Open the interactive menu |
| `rejoiner setup` | Guided profile and destination setup |
| `rejoiner start` / `start --target NAME` / `start --all` | Start monitoring one or all enabled profiles |
| `rejoiner stop` / `rejoiner restart` | Stop or restart the active monitor |
| `rejoiner status` (`--json`) | Show live monitor status |
| `rejoiner config show` / `validate` | Inspect or validate saved configuration |
| `rejoiner config speed <fast\|balanced\|conservative>` | Apply a speed preset (or custom timing flags) |
| `rejoiner config ocr --engine <auto\|windows\|tesseract\|off> --region <full\|center>` | Configure OCR engine, center-crop, or fallback |
| `rejoiner search <query>` | Search Roblox experiences by name |
| `rejoiner verify <place_id>` | Verify a Place ID and show its title &amp; live player count |
| `rejoiner target list` / `add` / `remove` / `enable` / `disable` | Manage account profiles |
| `rejoiner target mumu NAME VM_INDEX` | Assign a MuMu VM (Windows) |
| `rejoiner target ldplayer NAME VM_INDEX\|clear` | Assign or clear an LDPlayer VM (Windows) |
| `rejoiner target device NAME SERIAL` | Assign an ADB / Wireless Debugging endpoint |
| `rejoiner mumu list` / `start` / `stop` / `endpoints` | Manage MuMuPlayer VMs (Windows) |
| `rejoiner ldplayer list` / `start` / `stop` | Manage LDPlayer VMs (Windows) |
| `rejoiner adb list` / `pair` / `connect` | Manage ADB / Wireless Debugging devices |
| `rejoiner login status TARGET` | Read-only screen and engine state check |
| `rejoiner test TARGET` | Send one manual Roblox launch request |
| `rejoiner doctor` | Check device, ADB, OCR, and package readiness |
| `rejoiner guide` | Print built-in setup guides |
| `rejoiner logs` / `paths` | View recent logs or print local storage paths |
| `rejoiner update` | Check and install SHA-256 verified stable releases |
| `rejoiner uninstall` | Cleanly remove Hoho Rejoiner |

</details>

## Privacy &amp; Safety Boundaries

- **Manual sign-in only:** Never asks for, stores, or types Roblox passwords, cookies, or 2FA codes, and never bypasses CAPTCHAs or runs anti-AFK/gameplay macros.
- **Strictly on-device inspection:** Screenshots, OCR text, and engine logs are processed locally in memory and discarded immediately — nothing is uploaded.
- **Private local config** (`rejoiner paths` prints exact locations):
  - Termux: `$HOME/.config/hoho-rejoiner/config.json`
  - Windows: `%APPDATA%\hoho-rejoiner\config.json`
  - Never share `config.json` publicly (it may contain private-server links or a Discord webhook URL).

## Documentation

| Guide | What It Covers |
| :--- | :--- |
| [Installation &amp; Setup Guide](docs/INSTALLATION.md) | Full setup instructions for all 4 runtime types |
| [Runtime Modes &amp; Feature Comparison](docs/MODES.md) | CLI vs. APK, Non-Root vs. Root, and recovery policies |
| [Android APK Guide](android/README.md) | Standalone Android app setup, floating HUD, OCR, and auto-updates |
| [Non-Root Android Guide](docs/NON-ROOT-ANDROID-GUIDE.md) | Phone-only Wireless Debugging &amp; APK walkthrough |
| [Windows Emulator Controller (MuMuPlayer &amp; LDPlayer)](docs/MUMU-WINDOWS-CONTROLLER.md) | Multi-instance MuMuPlayer &amp; LDPlayer setup and ADB details |
| [Configuration Reference](docs/CONFIGURATION.md) | Profiles, speed presets, device assignments, and webhooks |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Fixes for Android, Termux, Windows, and MuMu issues |
| [Architecture](docs/ARCHITECTURE.md) &amp; [Storage](docs/STORAGE.md) | Module map, runtime topology, and file locations |
| [Security](docs/SECURITY.md), [Development](docs/DEVELOPMENT.md) &amp; [Releasing](docs/RELEASING.md) | Security boundaries, local builds, and release signing |
| [Changelog](CHANGELOG.md) | Release history |

## Build &amp; Verify Locally

Requirements: Rust 1.88+ (Windows host or Termux toolchain) and WSL + JDK 17 / Android SDK 34 for the APK.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash -n install.sh uninstall.sh scripts/build-android-wsl.sh scripts/build-apk-wsl.sh
```

Build the Android APK via WSL:

```sh
bash scripts/build-apk-wsl.sh dist/apk
```

## License

See [LICENSE](LICENSE) — **MIT + NO CLAUDE License (MITNC-1.0)**. Copyright (c) 2026 no-peace.
