# Runtime Modes & Platform Support

| Mode | Runtime | Crash / Exit Recovery | Disconnect-Screen OCR | Root Needed |
| :--- | :--- | :--- | :--- | :--- |
| **1. Android APK (`v0.6.16`)** | Standalone Android app (`com.hohohub.rejoiner`) | Yes (event-driven wake-up + multi-clone queue) | Yes — bundled ML Kit OCR (Android 11+, optional center-crop & per-clone bounds) | No (non-root only) |
| **2. Windows + MuMuPlayer / LDPlayer (`v0.2.2`)** | Rust CLI host controller | Yes (per-VM ADB + auto-reopen on VM crash/close + auto-restart on 3 launch fails) | Yes — native Windows OCR (`Windows.Media.Ocr` + dark-modal 2× retry) + UIAutomator fallback | No |
| **3. Android Termux — Non-Root (`v0.2.2`)** | Rust CLI + Wireless Debugging (`adb`) | Yes (ADB over localhost/Wi-Fi + OS-level backgrounded crash check) | Optional — local `tesseract` (`pkg install -y tesseract`) | No |
| **4. Android Termux — Rooted (`v0.2.2`)** | Rust CLI local backend (`su`) | Yes (`pidof`/`ps` + `am` + OS-level backgrounded crash check) | Optional — local `tesseract` (`pkg install -y tesseract`) | Yes |

macOS and desktop Linux are not supported device-controller runtimes.

---

## What Each Type Gives You (CLI vs. APK & Non-Root vs. Root)

### 1. Android APK — Non-Root Only

| Capability | Android APK (`v0.6.14`) |
| :--- | :--- |
| **Setup & UI** | Graphical app, game search + Place ID verification, draggable floating status HUD, no PC or Termux needed. |
| **Disconnect & Home-Screen Recovery** | Automates **Settings → App Info → Force stop → OK** (locale-independent resource IDs, never touches app data/login), then relaunches fresh. Rare custom OEM skins fall back to Home + fresh-task relaunch. |
| **Disconnect-Screen OCR** | Built-in ML Kit OCR via `AccessibilityService.takeScreenshot()` (**Android 11+**, optional modal center-crop). Detects Error Codes 256–1026, `"lost connection due to"`, short modals, and Home/Charts/Roblox-VNG drops. |
| **In-App Updates** | SHA-256 verified download + standard Android install confirmation prompt (`REQUEST_INSTALL_PACKAGES`). Zero `libsu` or root dependencies. |
| **Multi-Account / Scope** | One Roblox package per installation (supports cloned Roblox packages). |

> **Multi-display HUD note:** On normal phones, both the launcher and Roblox run on Display 0 so the floating HUD always sits on top of Roblox. On multi-display emulators like **MuMuPlayer 12** or **Samsung DeX**, Roblox runs on a secondary virtual display while the HUD currently attaches to Display 0; monitoring and OCR still work normally, and Windows CLI (`rejoiner.exe`) is recommended on PC + MuMuPlayer.

### 2. Android Termux CLI — Non-Root vs. Rooted

| Capability | Termux CLI — Non-Root (Wireless Debugging) | Termux CLI — Rooted (`su`) |
| :--- | :--- | :--- |
| **Setup & Reboot Behavior** | Requires pairing Wireless Debugging once in Split Screen and reconnecting to the new ADB port after every phone reboot. Needs Wi-Fi active for Wireless Debugging. | Works immediately after granting root once — **no Wireless Debugging, no Wi-Fi requirement, and no port reconnect after reboots**. |
| **Process & Crash Detection** | Reads Roblox processes over local ADB (`adb shell pidof`/`ps`). Low RAM (~30–35 MB). | Direct local `pidof`/`ps` (automatically via `su` when `/proc` is hidden). Same low RAM footprint. |
| **Force-Stop & Relaunch** | Uses ADB `am force-stop` and `am start` (reliable, no Settings UI flash). | Uses `su` `am force-stop` and `am start` (with `LD_LIBRARY_PATH` cleared), bypassing Android 11–15 Background Activity Launch restrictions cleanly. |
| **Disconnect-Screen OCR** | Optional (`pkg install -y tesseract`); captures Roblox's display via `adb exec-out screencap` (supports HDR formats). | Optional (`pkg install -y tesseract`); verifies Roblox is foreground first and captures via `su -c screencap` on Roblox's display only. |
| **Multi-Account (`--all`)** | Supports multiple accounts across distinct ADB devices or distinct cloned Roblox packages. | Supports multiple cloned Roblox packages on the same device. |
| **Mid-Session Wi-Fi Drop** | Auto-reconnects Wireless Debugging TCP endpoints when Wi-Fi returns, though drops pause monitoring until Wi-Fi is back. | Unaffected by Wi-Fi toggling (no ADB transport needed). |

### 3. Windows PC + MuMuPlayer / LDPlayer CLI (`rejoiner.exe`)

- **Best for multi-account PC farming:** Runs `rejoiner start --all` across multiple MuMuPlayer VMs, LDPlayer VMs, or cloned Roblox packages in parallel with non-blocking background VM connection workers (one booting, reopening, or stalled VM never freezes other VMs or `Ctrl+C`).
- **Zero-setup native OCR + OS-level zombie crash recovery:** Uses `grep`-filtered Android `dumpsys` display-presence checks before OCR (catching zombie/backgrounded crashes even when OCR is disabled) plus Windows's built-in `Windows.Media.Ocr` (with a 2× dark-modal retry pass and optional Tesseract fallback).
- **Full VM lifecycle control:** Automatically starts stopped assigned VMs, **reopens a MuMu or LDPlayer VM and relaunches Roblox immediately if the VM crashes or is closed mid-session** (`◌ REOPENING VM`), auto-restarts a stuck VM after 3 consecutive launch failures (max 1 per 30 minutes), resolves live ADB endpoints automatically (`mumu-cli.exe` inventory for MuMu, deterministic `emulator-(5554+2*i)` / `127.0.0.1:(5555+2*i)` for LDPlayer), and shuts down only the affected VM on a ban, 3 kicks in 10 minutes, or >5 recoveries in 15 minutes.
- **No root needed:** Recovers via host ADB `am force-stop` (never needs Magisk or Termux `su`).

### Quick Picker: Which One Should I Use?

- **Phone only, easiest setup (no terminal):** **Android APK** (non-root only, zero terminal or `libsu` needed).
- **Phone only, want lowest RAM or CLI automation:** **Rooted Termux CLI** if rooted (zero reboot hassle), or **Non-Root Termux CLI** if unrooted on Android 11–15 with Wi-Fi.
- **Windows PC running 1 or more Roblox accounts:** **Windows + MuMuPlayer / LDPlayer CLI** (`rejoiner.exe`).

---

## Detailed Mode Behavior

### 1. Android APK (`com.hohohub.rejoiner`)

- **Immediate start & floating HUD:** Tapping **Start monitoring** validates/saves your settings, attaches the draggable, minimizable on-screen status HUD and active notification (with a built-in **Stop monitoring** action), and immediately launches Roblox into your saved Place ID or URL. Both the HUD and `MainActivity` read from a shared timestamped event log so routine heartbeats never overwrite real recovery events. Stopping monitoring removes both the notification and HUD immediately.
- **Full force-stop + fresh relaunch & on-device OCR:** Combines Accessibility tree checks with periodic low-memory on-device ML Kit OCR (`<= 960px`, optional modal center-crop, recycled safely after ML Kit completes). On confirmed disconnect or 2-scan Home/Charts/Roblox-VNG drop, Hoho Rejoiner force-stops Roblox cleanly via automated **App Info → Force stop → OK** (never touching app storage/login data) and relaunches fresh.
- **Fast crash/exit auto-relaunch:** Wakes immediately when Roblox leaves the screen (using `SYSTEM_ALERT_WINDOW` for Android 10–15 background launch reliability) and relaunches automatically while pausing cleanly during Android Settings or brief in-app edits (with a 15-second cold-launch grace window so startup never double-launches).
- **Rolling safety limits:** Stops monitoring immediately on an explicit experience ban (Error 267/600), after 3 kicks within 10 minutes, or after more than 5 automatic recoveries within 15 minutes — logging the reason and sending a Discord webhook alert.
- **Updates:** Syncs `updates/rules.json` (currently `rules_version: 6`) silently with no APK reinstall, and checks GitHub Releases for SHA-256 verified in-app updates.
- Supports one Roblox package per installation. Do not run alongside the Termux CLI on the same package.

### 2. Windows + MuMuPlayer / LDPlayer (and Explicit ADB Devices)

- Discovers MuMu instances and live ADB host/port endpoints from `mumu-cli.exe` inventory, and LDPlayer instances (LDPlayer 14, 9, 4, 3.0) via `ldconsole.exe` / `dnconsole.exe` `list2` with deterministic ADB serial resolution (`emulator-(5554 + 2*index)` / `127.0.0.1:(5555 + 2*index)`).
- Each account in `rejoiner start --all` runs its own independent backend and monitor state on a distinct `(VM/device, package)` pair.
- Can auto-start stopped assigned VMs, wait for Android boot completion, and reconnect asynchronously after transient ADB failures.
- Runs asynchronous Windows-native OCR on the physical SurfaceFlinger display hosting Roblox:
  - **Disconnect / network error:** Force-stops Roblox via ADB and relaunches after `disconnect_confirmations` matches.
  - **Kick (Error 268 / explicit kick):** Force-stops and relaunches; 3 distinct kicks within 10 minutes stop only the assigned VM (or force-stop Roblox on non-MuMu ADB devices) and notify.
  - **Ban (Error 267/600 / explicit ban):** Immediately stops only the assigned VM (or force-stop Roblox on non-MuMu ADB devices) and notifies.
  - **Rolling recovery limit:** More than 5 automatic recoveries within 15 minutes stops monitoring that target, stops the assigned VM (or force-stops Roblox), and notifies.
  - **Unknown / Loading / Home / ADB error:** Never triggers VM shutdown.
- `rejoiner login status ACCOUNT` performs read-only screen inspection on an already-running device without starting MuMu or entering credentials.
- Stopping Rejoiner does not shut down MuMu VMs.

#### MuMu Root vs. Termux `su` (Windows path)

- Windows + MuMu recovers with **ADB `am force-stop`** — no app-level root required.
- Enabling MuMu **Root** only elevates ADB/`adbd`; it does not equal Magisk-style Termux `su`.
- Classic `su` is often absent on MuMu Root (KernelSU `dusk` may be present instead). Rejoiner does not depend on it.

### 3. Android Termux — Non-Root (Wireless Debugging)

- Modern non-root Android (10–15) hides other apps' `/proc` entries from Termux. When `/proc` is restricted and no root shell is available, Rejoiner fails closed instead of looping blindly and prints exact Wireless Debugging setup steps.
- Once paired (`rejoiner adb pair`) and connected (`rejoiner adb connect` + `rejoiner target device`), Rejoiner monitors Roblox via ADB, auto-reconnects Wireless Debugging after transient Wi-Fi drops, supports `rejoiner start --all` across distinct ADB devices or distinct cloned packages, recovers crashes/exits, and (when `tesseract` with `eng.traineddata` is installed) captures the Roblox display via `adb exec-out screencap` and runs streaming box-averaged inverted PGM preprocessing + single-threaded `tesseract` to detect disconnect modals.

### 4. Android Termux — Rooted

- Uses local Android process checks (`pidof`/`ps` — automatically using `su` when `/proc` visibility is restricted), package-scoped `am start`, and root `am force-stop` when recovering from disconnects.
- When `tesseract` with `eng.traineddata` is installed, verifies Roblox is in the foreground first and captures raw screencaps via `su -c screencap` with clean environment (`LD_LIBRARY_PATH` unset) to detect in-game disconnect modals.

## Common Guarantees

- **Manual sign-in only:** Rejoiner never asks for, stores, or types Roblox passwords, cookies, or 2FA codes.
- **Foreground default:** On Android, enable **Unrestricted** battery usage (and `termux-wake-lock` for Termux) so OEM power managers do not pause monitoring.
- **No false claims:** An accepted Android launch intent is reported as a launch request, not proof of server connectivity.
