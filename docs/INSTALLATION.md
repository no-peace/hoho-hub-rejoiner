# Installation & Setup Guide (All 4 Types)

Pick the section below that matches your device. End users install prebuilt binaries or the Android APK — you do **not** need Rust, Cargo, Git, Android Studio, or a compiler.

| Type | Best For | Jump To |
| :--- | :--- | :--- |
| **1. Android App (APK)** | Phone-only users — easiest setup, no PC, no root, no Termux | [1. Android App (APK)](#1-android-app-apk--no-pc-no-root-no-termux) |
| **2. Windows PC + MuMuPlayer / LDPlayer** | Running 1 or more Roblox accounts on Windows | [2. Windows PC + MuMuPlayer / LDPlayer](#2-windows-pc--mumuplayer--ldplayer) |
| **3. Android Phone (Non-Root) — Termux** | Phone-only CLI using Android 11–15 Wireless Debugging | [3. Android Phone (Non-Root) — Termux + Wireless Debugging](#3-android-phone-non-root--termux--wireless-debugging) |
| **4. Android Phone (Rooted) — Termux** | Rooted phones or rooted emulators using Termux CLI | [4. Android Phone (Rooted) — Termux CLI](#4-android-phone-rooted--termux-cli) |

> **Important:** Do **not** run the Android APK monitor and the Termux CLI monitor at the same time on the same Roblox package.

---

## 1. Android App (APK) — No PC, No Root, No Termux

Best choice for most Android users. Works on Android 7.0+ (on-device disconnect-screen OCR works automatically without root on Android 11+).

### Install & First-Time Setup

1. Download the latest **`rejoiner-android-apk-v*.apk`** (`v0.6.16`) from the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases) and install it on your phone.
2. Open **Hoho Rejoiner**.
3. Under **YOUR ROBLOX TARGET**:
   - Keep **Android package** as `com.roblox.client` (or enter your cloned Roblox package name).
   - Enter **either** a numeric **Place ID** (example: `2753915549`) **or** a Roblox game URL / share link / private-server link (not both). Standard public game URLs are automatically converted to direct experience joins.
4. Under **SPEED & TIMING** and **RECOVERY & FLOATING HUD**:
   - Tap a preset (**Fast**, **Balanced**, or **Low RAM**) or edit the 4 labeled number boxes directly.
   - Keep **Show on-screen status HUD** checked for live status logs, Minimize, and one-tap Stop.
5. Tap **Save settings**.
6. Tap **Step 1 · Enable Accessibility** and turn on **Hoho Rejoiner**.
   - **Android 13–15 "Restricted setting" fix:** If the Hoho Rejoiner toggle is greyed out, open **Settings → Apps → Hoho Rejoiner → 3-dot menu (⋮) in the top right → Allow restricted settings**, authenticate, then return to Accessibility and turn it on.
7. Tap **Step 2 · Allow Unrestricted Battery** so Android does not pause monitoring in the background.
8. Tap **Step 3 · Allow Display Over Other Apps** so the draggable status HUD works and Android 10–15 allows reliable background Roblox relaunches.
9. Confirm the top readiness card shows `Accessibility: Enabled`, `Monitoring service: Connected`, and `Display over other apps: Allowed`.
10. Tap **Start monitoring** — the app immediately opens Roblox into your saved experience, shows the floating status HUD + active notification (with a built-in **Stop monitoring** action), and watches for disconnects (Error Codes 256, 257, 260–262, 264, 266, 268–279, 291–292, 517, 529, 610, 769, 772, 1026), Home-screen/Roblox-VNG drops, and crashes automatically. Stopping monitoring clears both the notification and HUD immediately.

### Updating & Uninstalling the APK

- **Updates:** Leave **Auto-update from GitHub** checked (default) or tap **Check & install update now**. Live error-screen rules sync silently with no reinstall; full app updates verify SHA-256 and install in-app.
- **Uninstall:** Uninstall **Hoho Rejoiner** normally from Android Settings → Apps.

---

## 2. Windows PC + MuMuPlayer / LDPlayer

Open **PowerShell** and run:

```powershell
irm https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install-windows.ps1 | iex
```

*(Alternatively, download **`rejoiner-windows-x86_64-v0.2.2.exe`** directly from the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases).)*

The installer reads `updates/stable.json`, verifies the Windows x64 binary's SHA-256 checksum against `SHA256SUMS.txt`, checks `--version`, installs it under `%LOCALAPPDATA%\Programs\HohoRejoiner`, and adds that folder to your user `PATH`. **Close and reopen PowerShell** after installation so `rejoiner` is recognized.

### First-Time MuMuPlayer / LDPlayer Setup

1. Install **MuMuPlayer** or **LDPlayer** (LDPlayer 14, 9, 4, or 3.0 — bundled `adb.exe` is auto-detected) and create one emulator instance per Roblox account (or install cloned Roblox packages inside an instance).
2. Open Roblox manually in each instance and sign into each account through Roblox's normal login screen.
3. Run `rejoiner` to open the menu (or run `rejoiner setup` directly) and add an account profile for each instance.
4. Inspect live emulator instances and assign each account to its VM index:
   ```powershell
   # MuMuPlayer:
   rejoiner mumu list
   rejoiner target mumu "Account 1" 0

   # OR LDPlayer:
   rejoiner ldplayer list
   rejoiner target ldplayer "Account 1" 0

   rejoiner target list
   ```
5. Verify readiness and start monitoring:
   ```powershell
   rejoiner doctor
   rejoiner start --all
   ```

Each enabled Windows account must have a distinct `(VM, package)` or `(ADB serial, package)` pair (so multiple distinct cloned Roblox packages can run on the same VM, or standard `com.roblox.client` across separate VMs). For non-MuMu/non-LDPlayer ADB devices, use `rejoiner adb connect HOST:PORT` + `rejoiner target device "Profile" SERIAL`. Rejoiner resolves live ADB endpoints automatically and uses native Windows OCR (`Windows.Media.Ocr`) to detect disconnect, network-error, kick, and ban screens.

---

## 3. Android Phone (Non-Root) — Termux + Wireless Debugging

Install the official **Termux** app (F-Droid or GitHub build — not the outdated Play Store build), then run:

```sh
pkg update -y && pkg install -y curl android-tools tesseract
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
```

- `android-tools` (`adb`) is required on non-root Android 10–15 so Rejoiner can inspect Roblox safely over Wireless Debugging.
- `tesseract` is optional — it enables low-memory on-device OCR for in-game disconnect modals (Error Codes 256, 257, 260–262, 264, 266, 268–279, 291–292, 517, 529, 610, 769, 772, 1026) and Home/Charts drops. Without it, crash/exit recovery still works.

The installer detects your Android CPU architecture, verifies SHA-256 against `SHA256SUMS.txt`, checks `--version`, and installs `rejoiner` into `$PREFIX/bin/rejoiner` without touching your saved configuration.

Supported Android ABIs (versioned as `rejoiner-android-<abi>-v<version>`):

- ARM64 (most modern phones): `rejoiner-android-aarch64-v0.2.2`
- ARMv7 (older 32-bit phones): `rejoiner-android-armv7-v0.2.2`
- x86: `rejoiner-android-i686-v0.2.2`
- x86_64: `rejoiner-android-x86_64-v0.2.2`

### First-Time Non-Root Setup (Android 11–15)

1. Open **Settings → About phone** and tap **Build number** 7 times to unlock Developer options.
2. Connect to Wi-Fi, open **Settings → Developer options**, and turn ON **Wireless debugging**, then tap **Wireless debugging** to open its details screen.
3. Put **Settings (Wireless debugging)** and **Termux** in **Split Screen** (or a floating window) so the pairing code stays visible.
4. In Settings, tap **Pair device with pairing code** and note the `IP:PAIR_PORT` and 6-digit code.
5. In Termux, pair once:
   ```sh
   rejoiner adb pair IP:PAIR_PORT
   ```
   *(Enter the 6-digit pairing code when prompted.)*
6. Close the pairing dialog and read the **main `IP:MAIN_PORT`** shown on the Wireless debugging screen (the port is different from the pairing port).
7. Create your account profile, connect ADB, assign the device, verify, and start:
   ```sh
   rejoiner setup
   rejoiner adb connect IP:MAIN_PORT
   rejoiner target device "Main Phone" IP:MAIN_PORT
   rejoiner doctor
   rejoiner start
   ```
8. *(Optional)* Run `termux-wake-lock` and set Termux battery usage to **Unrestricted**.
9. **After a phone reboot:** Android assigns a new Wireless Debugging port. You do **not** need to pair again — just run `rejoiner adb connect IP:NEW_PORT`, `rejoiner target device "Main Phone" IP:NEW_PORT`, and `rejoiner start`.

See also: [Non-Root Android Setup Guide](NON-ROOT-ANDROID-GUIDE.md)

---

## 4. Android Phone (Rooted) — Termux CLI

If your phone or Android emulator is rooted:

1. Install **Termux** (F-Droid or GitHub build), then install Hoho Rejoiner and optional `tesseract` (for disconnect-screen OCR):
   ```sh
   pkg update -y && pkg install -y curl tesseract
   curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
   ```
2. Grant superuser (`su`) permission to Termux when prompted by Magisk / KernelSU / your root manager.
3. Create your profile, check readiness, and start monitoring:
   ```sh
   rejoiner setup
   rejoiner doctor
   rejoiner start
   ```

---

## Speed & Timing Presets (All Types)

Every version defaults to **Balanced** and lets you switch to faster detection or lower RAM/CPU usage anytime:

- **CLI (Windows, Non-Root Termux, Rooted Termux):**
  ```sh
  rejoiner config speed fast          # fastest reaction (0.8s poll, 6s OCR, 1 check, 5s cooldown)
  rejoiner config speed balanced      # default
  rejoiner config speed conservative  # lowest CPU/RAM usage
  ```
  Or open `rejoiner` → **Settings → Speed**.
- **Android APK:** Tap **Fast**, **Balanced**, or **Low RAM** under **SPEED & TIMING** (or edit the 4 labeled boxes), then tap **Save settings**.

---

## Account Configuration & Migration

Your configuration is stored outside the executable and preserved across upgrades:

- **Android / Termux:** `$HOME/.config/hoho-rejoiner/config.json`
- **Windows:** `%APPDATA%\hoho-rejoiner\config.json`

`rejoiner setup` can also import compatible accounts from the legacy Python `roblox_rejoin_noroot_config.json` file. Keep `config.json` private because it may contain private-server links or a Discord webhook URL.

---

## Updating & Uninstalling

### Updating

- **Windows / Termux CLI:** Run `rejoiner update` (or accept the automatic once-per-24h prompt when a new stable release is published). Binaries are SHA-256 verified before replacing the installed command.
- **Android APK:** Leave **Auto-update from GitHub** enabled or tap **Check & install update now**. Live disconnect-rule updates (`updates/rules.json`) apply silently without reinstalling; full app updates verify SHA-256 and install in-app.

### Uninstalling

- **Windows / Termux CLI:** Run:
  ```sh
  rejoiner uninstall
  ```
  This stops any running monitor, removes the binary, clears config/logs/state/cache, and removes PATH or shell alias entries.
- **Android APK:** Uninstall **Hoho Rejoiner** normally from Android Settings → Apps.

---

## Troubleshooting

- Run `rejoiner doctor` (CLI) or check the top **DEVICE READINESS** card (APK) first.
- On Windows, run `rejoiner mumu list`, `rejoiner ldplayer list`, and `rejoiner adb list` to inspect VM and ADB state.
- On Android 13–15, if the APK's Accessibility toggle is greyed out, enable **Allow restricted settings** in **Settings → Apps → Hoho Rejoiner → ⋮**.
- On non-root Termux, remember that Android assigns a new Wireless Debugging port after a phone reboot (`rejoiner adb connect IP:NEW_PORT` + `rejoiner target device`).
- Foreground monitoring is the default on Android; enable **Unrestricted** battery usage (and `termux-wake-lock` in Termux) so OEM power managers do not pause monitoring.

See [Troubleshooting](TROUBLESHOOTING.md) for detailed fixes.
