# Troubleshooting

Start with built-in diagnostics:

```sh
rejoiner doctor
rejoiner config validate
rejoiner status
rejoiner logs --lines 200
rejoiner paths
```

## Android APK (`com.hohohub.rejoiner`)

### Android 13–15 says "Restricted setting" when enabling Accessibility

Android blocks Accessibility for sideloaded APKs until unlocked once:
1. Open **Settings → Apps → Hoho Rejoiner**.
2. Tap the **3-dot menu (⋮)** in the top-right corner → tap **Allow restricted settings** and authenticate.
3. Return to **Settings → Accessibility → Hoho Rejoiner** and enable it.

### Tapping "Start monitoring" shows a message instead of opening Roblox

`Start monitoring` requires:
- Roblox installed (`com.roblox.client` or your configured cloned package).
- A valid Place ID **or** Roblox URL (not both).
- **Accessibility** enabled and **Monitoring service: Connected** (if enabled in Settings but not connected, toggle Hoho Rejoiner off and back on once in Accessibility settings).

### Disconnect modal stays on screen (APK)

- On-device screen OCR requires **Android 11+**.
- Tap **Check & install update now** to pull the latest `updates/rules.json` patterns (no APK reinstall needed).
- Check your **Speed & Timing** settings — **Fast** scans every `6s` with `1` check; **Balanced** scans every `12s` with `2` checks.
- On confirmed disconnect, Hoho Rejoiner force-stops Roblox cleanly via automated **App Info → Force stop → OK** (never touching app storage or login data) and relaunches fresh. If an OEM Settings skin uses unusual labels, it falls back automatically to Home + fresh-task relaunch.

### Roblox does not relaunch after closing on Android 10–15 (APK)

Modern Android and OEM ROMs (MIUI/HyperOS, ColorOS/OxygenOS, One UI, Vivo) block background activity launches unless overlay permission is granted:
1. Tap **Step 3 · Allow Display Over Other Apps** inside Hoho Rejoiner and enable it.
2. On Xiaomi/HyperOS, Vivo, or OPPO/Realme phones, also check **Settings → Apps → Hoho Rejoiner → Permissions / Other permissions** and allow **Display pop-up windows while running in the background**.
3. Confirm your chosen preset (for example **Fast**) was saved by checking the `Speed:` line in the top readiness box.

### Android stops the APK in the background

Tap **Step 2 · Allow Unrestricted Battery** inside Hoho Rejoiner and lock the app in your OEM's recents/background settings if your phone vendor kills background Accessibility services aggressively.

### Floating status HUD appears on my phone, but not inside MuMuPlayer

This is expected on multi-display emulators like MuMuPlayer 12 (Android 15). Normal phones render both the launcher and Roblox on **Display 0**, where the HUD attaches. MuMu opens each app tab (like Roblox) on its own secondary virtual display (for example `displayId=2`), while the HUD remains attached to Display 0 in the background. Monitoring, OCR, and crash/disconnect recovery still run normally; on PC + MuMuPlayer, the Windows CLI (`rejoiner.exe`) is recommended instead of running the APK inside a VM.

### Stopping monitoring and clearing the notification / HUD

Tap **Stop monitoring** inside the app, tap **■** on the floating status HUD, or tap **Stop monitoring** on the active notification. Both the foreground notification and floating HUD disappear immediately.

---

## Android / Termux CLI (Root & Non-Root)

### "Requirements Not Met (Non-Root Phone)" or `/proc` restricted warning

On non-root Android 10–15, Termux cannot read other apps' `/proc` entries directly. Instead of looping blindly, Rejoiner requires Android's built-in **Wireless Debugging** (`pkg install -y android-tools`):
1. Pair once in Split Screen: `rejoiner adb pair IP:PAIR_PORT`
2. Connect using the main port: `rejoiner adb connect IP:MAIN_PORT`
3. Assign to your profile: `rejoiner target device "Main Phone" IP:MAIN_PORT`

See [Non-Root Android Setup Guide](NON-ROOT-ANDROID-GUIDE.md) for full steps.

### Non-root Termux says ADB device is offline after a phone reboot

Android assigns a new Wireless Debugging port on every reboot. You do **not** need to pair again:
1. Turn ON **Developer options → Wireless debugging** and note the new `IP:PORT`.
2. Run:
   ```sh
   rejoiner adb connect IP:NEW_PORT
   rejoiner target device "Main Phone" IP:NEW_PORT
   rejoiner start
   ```

### Disconnect modal stays on screen while Roblox is open (Termux CLI)

Install `tesseract` (with `eng.traineddata`) so Termux CLI can run local disconnect-screen OCR:

```sh
pkg install -y tesseract
rejoiner doctor
```

If `rejoiner doctor` reports `eng.traineddata is missing`, reinstall Tesseract (`pkg reinstall -y tesseract`) or point `TESSDATA_PREFIX` to the directory containing `eng.traineddata`. Without `tesseract`, Termux CLI runs in process-only crash-recovery mode.

### Monitoring stopped with "recovery limit"

Both the Rust CLI and Android APK stop monitoring a target if it triggers more than **5 automatic recoveries within 15 minutes** (or **3 kicks within 10 minutes**, or an explicit **experience ban**) to avoid infinite relaunch loops. Check your internet connection, target Place ID/link, or account status, then restart monitoring manually.

### Termux pauses monitoring in the background

Keep Termux in the foreground when possible, run `termux-wake-lock`, and set Termux battery usage to **Unrestricted** in Android Settings.

---

## Windows + MuMuPlayer / LDPlayer
### MuMu Root is on, but Termux has no `su`

This is expected on MuMu Player.

- MuMu's **Root** toggle makes **ADB run as root** (`adbd is already running as root`, `persist.nemu.root_state=open`). It often includes KernelSU userspace (`dusk` / `ksud`), not Magisk.
- It does **not** install a classic app-facing `su` binary for Termux.
- Windows Rejoiner force-stops Roblox with **`adb shell am force-stop`**, which does **not** need Termux `su` or Magisk.
- Live recovery path: launch Roblox → observe PID → `am force-stop` → PID gone → cold relaunch → new PID.

Do not chase Termux `su` for the Windows + MuMu workflow. If you need in-guest Termux root for other tools, grant it via KernelSU app profiles (or install a root manager that provides classic `su`); that is separate from Rejoiner.


### MuMu or LDPlayer is not detected

- **MuMuPlayer:** Run `rejoiner mumu list`. If MuMuPlayer is installed in a custom path, set `HOHO_MUMU_CLI` to the full path of `mumu-cli.exe` (usually under `Netease\MuMuPlayer\nx_main\`).
- **LDPlayer:** Run `rejoiner ldplayer list`. Rejoiner auto-discovers `ldconsole.exe` / `dnconsole.exe` across `LDPlayer14`, `LDPlayer9`, `LDPlayer4`, `LDPlayer3.0`, and `PATH` (plus LDPlayer's bundled `adb.exe`). If installed in a custom folder, set `HOHO_LDPLAYER_CLI` to the full path of `ldconsole.exe`.

### Assigned account has no VM or duplicate VM error

Every enabled account in `rejoiner start --all` needs a unique `(VM/device, package)` pair:

```powershell
# MuMuPlayer
rejoiner mumu list
rejoiner target mumu "Account 1" 0

# LDPlayer
rejoiner ldplayer list
rejoiner target ldplayer "Account 1" 0
```

### ADB shows no connected device or `device unavailable`

Run `rejoiner mumu endpoints`, `rejoiner ldplayer list`, and `rejoiner adb list`. The VM may still be booting or ADB may have refreshed its port — Rejoiner queries live MuMu inventory and LDPlayer `emulator-(5554+2*N)` / `127.0.0.1:(5555+2*N)` endpoints automatically. Make sure ADB debugging is enabled in LDPlayer settings (**Settings → Other settings → ADB debugging → Open local connection**). For other ADB devices, reconnect with `rejoiner adb connect HOST:PORT`.

### Windows OCR does not detect disconnect screens

Windows CLI uses the native `Windows.Media.Ocr` API (with a center-cropped 2× dark-modal retry pass) and automatically falls back to `tesseract.exe` on Windows N/KN, LTSC, or stripped gaming ISOs where WinRT OCR is absent. Run `rejoiner doctor` to see your active OCR engine; if WinRT OCR is missing, install the fallback with `rejoiner config ocr --install-fallback` (or install an English/supported language pack under Windows Settings → Time & language → Language & region).

### Roblox crashed to the launcher (or MuMu VM closed/crashed) mid-session

- **Roblox crashed to launcher while its background PID stayed alive:** Rejoiner `v0.1.9+` verifies active Android displays via `dumpsys` before OCR (even with OCR turned off). After the 20s startup grace and 2 consecutive backgrounded checks, it automatically force-stops the stale PID and relaunches fresh (transient Android Settings / permission dialogs fail closed to `Unknown`).
- **MuMu VM itself closed or crashed:** Ensure `mumu_auto_start` is enabled (default `true`). Rejoiner enters `◌ REOPENING VM`, automatically launches the VM via `mumu-cli.exe` (retrying every 30s up to 300s), and launches Roblox immediately once Android finishes booting.

### Two MuMu instances disconnect each other's Roblox session

Do not sign into the **same** Roblox account in two VMs simultaneously (common if a VM was cloned). Open Roblox in the cloned VM, sign out, and sign into a separate account.

---

## Discord Webhooks & Safe Log Sharing

- Only HTTPS `discord.com`, `canary.discord.com`, `ptb.discord.com`, and `discordapp.com` webhook URLs are accepted. Webhook failures never stop monitoring.
- Before sharing logs or `doctor` reports, review them and never paste `config.json`, private-server links, webhook URLs, or Roblox account credentials.

See also: [Installation](INSTALLATION.md), [Storage](STORAGE.md), and [Security](SECURITY.md).

