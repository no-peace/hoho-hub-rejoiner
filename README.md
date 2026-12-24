# Hoho Rejoiner

Hoho Rejoiner automatically detects Roblox crashes, exits, and disconnect screens and rejoins your saved experience. It works with **any Roblox game** using a numeric Place ID, public game URL, share link, private-server link, or access code.

**Latest Release:** [`v0.1.5`](https://github.com/no-peace/hoho-hub-rejoiner/releases) — CLI `v0.1.5` (Windows + Android/Termux) & Android APK `v0.6.8`
**License:** MIT

---

## Which Version Should I Use?

Pick the option that matches your device. You do **not** need Rust, Android Studio, or a compiler — prebuilt files are on the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases).

| Type | Best For | Requirements | Download / Install |
| :--- | :--- | :--- | :--- |
| **1. Android App (APK)** | Phone-only users (easiest setup, no terminal) | Android 7.0+ (Android 11+ for screen OCR), no root needed | `rejoiner-android-apk-v0.6.8.apk` from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases) |
| **2. Windows PC + MuMuPlayer** | Running 1 or more Roblox accounts on PC | Windows 10/11 x64 + MuMuPlayer (or ADB device) | PowerShell installer or `rejoiner-windows-x86_64-v0.1.5.exe` |
| **3. Android Termux (Non-Root)** | Phone-only CLI without root | Termux + Android 11–15 Wireless Debugging (`android-tools`, optional `tesseract`) | Termux installer (`install.sh`) |
| **4. Android Termux (Rooted)** | Rooted Android phones or rooted emulators | Termux + root manager (`su`, optional `tesseract`) | Termux installer (`install.sh`) |

> **Important:** Do **not** run the Android APK monitor and the Termux CLI monitor at the same time on the same Roblox package.
>
> Need help choosing? See **[Runtime Modes & Feature Comparison (CLI vs. APK & Non-Root vs. Root)](docs/MODES.md)** for what each mode gives you and where root improves recovery.

---

## Quick Setup by Type

Complete step-by-step instructions (install commands, first-time setup, speed presets, updates, and uninstall) are in **[Installation & Setup Guide](docs/INSTALLATION.md)**.

### 1. Android App (APK) — No PC, No Root, No Termux

1. Download and install the latest **`rejoiner-android-apk-v*.apk`** from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases).
2. Open **Hoho Rejoiner**, keep Android package `com.roblox.client` (or enter your cloned Roblox package), and enter **either** a numeric **Place ID** (example: `2753915549`) **or** a Roblox game / share / private-server link.
3. Pick a **Speed & Timing** preset (**Fast**, **Balanced**, or **Low RAM**), keep **Show on-screen status HUD** checked, and tap **Save settings**.
4. Tap **Step 1 · Enable Accessibility** and enable **Hoho Rejoiner**.
   - **Android 13–15 note:** If the toggle is greyed out as *"Restricted setting"*, open **Settings → Apps → Hoho Rejoiner → 3-dot menu (⋮) → Allow restricted settings**, then return and enable Accessibility.
5. Tap **Step 2 · Allow Unrestricted Battery** and **Step 3 · Allow Display Over Other Apps** (enables the draggable status HUD and prevents Android 10–15 from blocking background relaunches).
6. Tap **Start monitoring** — the app immediately opens Roblox into your saved experience, shows the minimizable status HUD + active notification (with one-tap Stop), and automatically supports Roblox in floating/pop-up windows while you use other apps.

Full details: [Android APK Guide](android/README.md)

### 2. Windows PC + MuMuPlayer

1. Install using the one-line PowerShell command in [Installation & Setup Guide](docs/INSTALLATION.md#2-windows-pc--mumuplayer), or download **`rejoiner-windows-x86_64-v0.1.5.exe`** directly from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases).
2. Close and reopen PowerShell so `rejoiner` is available on your `PATH`.
3. In **MuMuPlayer**, create one VM per Roblox account, open Roblox in each VM, and sign in manually.
4. Configure and start monitoring:
   ```powershell
   rejoiner setup
   rejoiner mumu list
   rejoiner target mumu "Account 1" 0
   rejoiner doctor
   rejoiner start --all
   ```
   - Discovers live MuMu ADB endpoints automatically (never guesses ports).
   - Uses native Windows OCR (`Windows.Media.Ocr`) to detect disconnect, network-error, kick, and ban screens.

### 3. Android Phone (Non-Root) — Termux + Wireless Debugging

1. Install **Termux** from F-Droid or GitHub (avoid the outdated Play Store build).
2. Install dependencies (`pkg update -y && pkg install -y curl android-tools tesseract`) and run the Termux installer from [Installation & Setup Guide](docs/INSTALLATION.md#3-android-phone-non-root--termux--wireless-debugging).
   - `tesseract` is optional — it enables in-game disconnect-screen OCR; without it, crash/exit recovery still works.
3. Turn on **Developer options → Wireless debugging**, open **Settings** and **Termux** in **Split Screen**, tap **Pair device with pairing code**, and run:
   ```bash
   rejoiner adb pair IP:PAIR_PORT
   ```
4. Close the pairing dialog, read the **main IP:PORT** on the Wireless debugging screen, connect, assign your account, and start:
   ```bash
   rejoiner setup
   rejoiner adb connect IP:MAIN_PORT
   rejoiner target device "Main Phone" IP:MAIN_PORT
   rejoiner doctor
   rejoiner start
   ```

Full walkthrough (including reconnecting after a phone reboot): [Non-Root Android Guide](docs/NON-ROOT-ANDROID-GUIDE.md)

### 4. Android Phone (Rooted) — Termux CLI

1. Install **Termux** (F-Droid or GitHub build), install `curl` and optional `tesseract` (`pkg update -y && pkg install -y curl tesseract`), and run the Termux installer from [Installation & Setup Guide](docs/INSTALLATION.md#4-android-phone-rooted--termux-cli).
2. Grant root permission when your root manager prompts, then configure and start:
   ```bash
   rejoiner setup
   rejoiner doctor
   rejoiner start
   ```

---

## Key Features & Commands

- **Rolling Safety Limits:** Stops monitoring a target automatically on an explicit ban (Error 267/600), 3 kicks in 10 minutes, or more than 5 automatic recoveries in 15 minutes, logging the event and sending a Discord webhook alert if configured.
- **Speed Presets:** Tune recovery speed vs. RAM/CPU usage anytime:
  - CLI: `rejoiner config speed fast` / `balanced` / `conservative` (or **Settings → Speed** in the menu).
  - Android APK: **Fast** / **Balanced** / **Low RAM** buttons + labeled timing fields.
- **Auto-Updates:**
  - CLI: `rejoiner update` downloads SHA-256 verified stable releases from GitHub.
  - Android APK: Checks GitHub Releases in-app (SHA-256 verified) and silently syncs `updates/rules.json` for new Roblox error messages without needing a new APK.
- **Clean Uninstall:**
  - Windows / Termux CLI: `rejoiner uninstall` removes the binary, config/logs/state, and PATH/alias entries.
  - Android APK: Uninstall normally from Android Settings.

| Command | Purpose |
| :--- | :--- |
| `rejoiner` | Open the interactive menu |
| `rejoiner setup` | Guided profile and destination setup |
| `rejoiner start` / `start --target NAME` / `start --all` | Start monitoring one or all profiles |
| `rejoiner stop` / `rejoiner restart` | Stop or restart the active monitor |
| `rejoiner status` (`--json`) | Show monitor status |
| `rejoiner config speed <fast\|balanced\|conservative>` | Apply a speed preset (or custom timing flags) |
| `rejoiner doctor` | Check device, ADB, OCR, and package readiness |
| `rejoiner search <query>` | Search Roblox experiences by name (public API + offline fallback) |
| `rejoiner verify <place_id>` | Verify a Roblox Place ID and show its title & live player count |
| `rejoiner guide` | Print built-in setup guides in the terminal |
| `rejoiner target list` / `add` / `remove` / `enable` / `disable` | Manage account profiles |
| `rejoiner target mumu NAME VM_INDEX` | Assign a MuMu VM (Windows) |
| `rejoiner target device NAME SERIAL` | Assign an ADB / Wireless Debugging endpoint |
| `rejoiner adb list` / `pair` / `connect` | Manage ADB / Wireless Debugging devices |
| `rejoiner mumu list` / `start` / `stop` / `endpoints` | Manage MuMuPlayer VMs (Windows) |
| `rejoiner test TARGET` | Send one manual Roblox launch request |
| `rejoiner logs` | View recent operational logs |
| `rejoiner update` | Check and install stable GitHub releases |
| `rejoiner uninstall` | Cleanly remove Hoho Rejoiner from the device |

---

## Data, Privacy & Safety Boundaries

- **Local config paths** (`rejoiner paths` prints exact locations):
  - Termux: `$HOME/.config/hoho-rejoiner/config.json`
  - Windows: `%APPDATA%\hoho-rejoiner\config.json`
- Treat `config.json` as private (it may contain private-server links or a Discord webhook URL).
- All screenshots and OCR text are processed strictly on-device and discarded immediately — nothing is uploaded.
- **What Hoho Rejoiner never does:** no anti-AFK macros, no gameplay automation, no Roblox password/cookie extraction or session copying, and no CAPTCHA/2FA bypass. Roblox sign-in is always manual.

## Documentation

- [Installation & Setup Guide (All 4 Types)](docs/INSTALLATION.md)
- [Non-Root Android Setup Guide](docs/NON-ROOT-ANDROID-GUIDE.md)
- [Android APK Guide](android/README.md)
- [Configuration Reference](docs/CONFIGURATION.md)
- [Runtime Modes & Platform Support](docs/MODES.md)
- [MuMu Windows Controller](docs/MUMU-WINDOWS-CONTROLLER.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [Security Model](docs/SECURITY.md) & [Storage Map](docs/STORAGE.md)
- [Development](docs/DEVELOPMENT.md) & [Releasing](docs/RELEASING.md)

## Build & Verify Locally

Requirements: Rust 1.88+ (Windows host or Termux Rust toolchain).

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash -n install.sh
bash -n uninstall.sh
```

## License

MIT. See [LICENSE](LICENSE).
