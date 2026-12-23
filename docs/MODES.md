# Runtime Modes & Platform Support

| Mode | Runtime | Crash / Exit Recovery | Disconnect-Screen OCR | Root Needed |
| :--- | :--- | :--- | :--- | :--- |
| **1. Android APK (`v0.6.7`)** | Standalone Android app (`com.hohohub.rejoiner`) | Yes (event-driven wake-up + floating bounds) | Yes — window-scoped bundled ML Kit OCR (Android 11+) | No (optional force-stop) |
| **2. Windows + MuMuPlayer (`v0.1.4`)** | Rust CLI host controller | Yes (per-VM ADB) | Yes — native Windows OCR (`Windows.Media.Ocr`) + UIAutomator fallback | No |
| **3. Android Termux — Non-Root (`v0.1.4`)** | Rust CLI + Wireless Debugging (`adb`) | Yes (ADB over localhost/Wi-Fi) | Optional — local `tesseract` (`pkg install -y tesseract`) | No |
| **4. Android Termux — Rooted (`v0.1.4`)** | Rust CLI local backend (`su`) | Yes (`pidof`/`ps` + `am`) | Optional — local `tesseract` (`pkg install -y tesseract`) | Yes |

macOS and desktop Linux are not supported device-controller runtimes.

## 1. Android APK (`com.hohohub.rejoiner`)

- **Immediate start & floating HUD:** Tapping **Start monitoring** validates/saves your settings, attaches the draggable, minimizable on-screen status HUD and active notification (with a built-in **Stop monitoring** action), and immediately launches Roblox into your saved Place ID or URL. Both the HUD and `MainActivity` read from a shared timestamped event log so routine heartbeats never overwrite real recovery events. Stopping monitoring removes both the notification and HUD immediately.
- **Full force-stop + fresh relaunch & floating-window OCR:** Combines Accessibility tree checks with periodic low-memory on-device ML Kit OCR (`<= 960px`, recycled immediately). When Roblox runs in a floating/pop-up window while you use other apps, OCR captures **only** Roblox's window (`takeScreenshotOfWindow` on Android 14+, bounds-cropped capture on Android 11–13). On confirmed disconnect, Hoho Rejoiner force-stops Roblox cleanly (root `am force-stop` when enabled, or automated **App Info → Force stop → OK** on non-root devices, never touching app storage/login data) and relaunches fresh (preserving floating bounds via `ActivityOptions.setLaunchBounds()`).
- **Fast crash/exit auto-relaunch:** Wakes immediately when Roblox leaves the screen (using `SYSTEM_ALERT_WINDOW` for Android 10–15 background launch reliability) and relaunches automatically while pausing cleanly during Android Settings or brief in-app edits (with a 15-second cold-launch grace window so startup never double-launches).
- **Rolling safety limits:** Stops monitoring immediately on an explicit experience ban (Error 267/600), after 3 kicks within 10 minutes, or after more than 5 automatic recoveries within 15 minutes — logging the reason and sending a Discord webhook alert.
- **Updates:** Syncs `updates/rules.json` silently with no APK reinstall, and checks GitHub Releases for SHA-256 verified in-app updates.
- Supports one Roblox package per installation. Do not run alongside the Termux CLI on the same package.

## 2. Windows + MuMuPlayer (and Explicit ADB Devices)

- Discovers MuMu instances and live ADB host/port endpoints from `mumu-cli.exe` inventory (never guesses port numbers).
- Each account in `rejoiner start --all` runs its own independent backend and monitor state on a distinct MuMu VM (or explicit ADB serial).
- Can auto-start stopped assigned VMs, wait for Android boot completion, and reconnect after transient ADB failures.
- Runs asynchronous Windows-native OCR on the physical SurfaceFlinger display hosting Roblox:
  - **Disconnect / network error:** Force-stops Roblox via ADB and relaunches after `disconnect_confirmations` matches.
  - **Kick (Error 268 / explicit kick):** Force-stops and relaunches; 3 distinct kicks within 10 minutes stop only the assigned VM (or force-stop Roblox on non-MuMu ADB devices) and notify.
  - **Ban (Error 267/600 / explicit ban):** Immediately stops only the assigned VM (or force-stops Roblox on non-MuMu ADB devices) and notifies.
  - **Rolling recovery limit:** More than 5 automatic recoveries within 15 minutes stops monitoring that target and notifies.
  - **Unknown / Loading / Home / ADB error:** Never triggers VM shutdown.
- `rejoiner login status ACCOUNT` performs read-only screen inspection on an already-running device without starting MuMu or entering credentials.
- Stopping Rejoiner does not shut down MuMu VMs.
### MuMu Root vs Termux `su` (Windows path)

- Windows + MuMu recovers with **ADB `am force-stop`** — no app-level root required.
- Enabling MuMu **Root** only elevates ADB/`adbd`; it does not equal Magisk-style Termux `su`.
- Classic `su` is often absent on MuMu Root (KernelSU `dusk` may be present instead). Rejoiner does not depend on it.


## 3. Android Termux — Non-Root (Wireless Debugging)

- Modern non-root Android (10–15) hides other apps' `/proc` entries from Termux. When `/proc` is restricted and no root shell is available, Rejoiner fails closed instead of looping blindly and prints exact Wireless Debugging setup steps.
- Once paired (`rejoiner adb pair`) and connected (`rejoiner adb connect` + `rejoiner target device`), Rejoiner monitors Roblox via ADB, supports `rejoiner start --all` across distinct ADB devices or distinct cloned packages, recovers crashes/exits, and (when `tesseract` with `eng.traineddata` is installed) captures the Roblox display via `adb exec-out screencap` and runs streaming box-averaged inverted PGM preprocessing + single-threaded `tesseract` to detect disconnect modals.

## 4. Android Termux — Rooted

- Uses local Android process checks (`pidof`/`ps` — automatically using `su` when `/proc` visibility is restricted), package-scoped `am start`, and root `am force-stop` when recovering from disconnects.
- When `tesseract` with `eng.traineddata` is installed, captures raw screencaps via `su -c screencap` with clean environment (`LD_LIBRARY_PATH` unset) to detect in-game disconnect modals.

## Common Guarantees

- **Manual sign-in only:** Rejoiner never asks for, stores, or types Roblox passwords, cookies, or 2FA codes.
- **Foreground default:** On Android, enable **Unrestricted** battery usage (and `termux-wake-lock` for Termux) so OEM power managers do not pause monitoring.
- **No false claims:** An accepted Android launch intent is reported as a launch request, not proof of server connectivity.

