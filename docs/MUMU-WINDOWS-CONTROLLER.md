# Windows / MuMuPlayer Controller

The Windows build (`rejoiner-windows-x86_64-v0.1.9.exe`) discovers MuMuPlayer VMs via `mumu-cli.exe`, resolves live ADB endpoints from inventory, and monitors each assigned account independently (using non-blocking background VM connection workers so a booting, reopening, or stalled VM does not freeze other VMs or `Ctrl+C`).

## Commands

```powershell
# Inspect MuMu VMs and live ADB endpoints
rejoiner mumu list
rejoiner mumu endpoints

# Start or stop a specific MuMu VM
rejoiner mumu start 0
rejoiner mumu stop 0

# Assign or clear an account's MuMu VM (omit VM_INDEX to clear)
rejoiner target mumu "Account 1" 0
rejoiner target mumu "Account 1"

# Or assign a non-MuMu ADB device
rejoiner adb connect HOST:PORT
rejoiner adb list
rejoiner target device "Account 1" HOST:PORT

# Verify readiness and monitor all enabled accounts
rejoiner doctor
rejoiner start --all
rejoiner status
rejoiner stop
```

You can also configure accounts and VM assignments interactively from `rejoiner` → **Manage Accounts**.

## Multi-Instance Rules

- Every enabled account in `rejoiner start --all` must have a distinct MuMu VM index or ADB serial.
- Explicit assignments are reserved first; unassigned enabled accounts are allocated the lowest free VM index in sorted inventory order.
- Assigning a MuMu VM clears `adb_serial`, and assigning an `adb_serial` clears `mumu_vm_index`.
- ADB host/port endpoints are always read from live MuMu inventory — never derived from VM index formulas.
- **Cloned MuMu VMs:** Cloning copies the source VM's Roblox app data. Open Roblox manually inside any cloned VM and sign into the intended separate Roblox account before monitoring. Do not run the same Roblox account in two VMs simultaneously.

## Startup, Monitoring & Recovery

1. **Startup stages:** Player process started → Android started → live ADB endpoint discovered → ADB connected & authorized → `sys.boot_completed=1` → Roblox installed → package-scoped launch sent → primary Roblox process observed (ignoring `Z`/`X` zombie/dead entries in `ps -A`).
2. **Automatic VM reopen on crash / close:** If a MuMu VM crashes or is closed mid-session (with `mumu_auto_start: true`), Rejoiner transitions that target to `◌ REOPENING VM` in the HUD (emitting a one-time activity log entry and Discord webhook alert without burning `consecutive_failures`), spawns a non-blocking 300s recovery worker that automatically calls `mumu-cli.exe control --vmindex <id> launch` (retrying every 30s if still stopped), and launches Roblox **immediately** on the first tick once Android finishes booting.
3. **Automatic VM restart on repeated launch failures:** If Roblox fails to launch 3 times in a row on a running VM, Rejoiner initiates a non-blocking background `mumu-cli.exe control --vmindex <id> restart` (max 1 auto-restart per 30 minutes per VM).
4. **OS-level zombie / backgrounded crash recovery (works even with OCR off):** Before OCR, each session probe queries `grep`-filtered `dumpsys activity activities` / `dumpsys window` to check whether Roblox has a resumed or focused activity on any display. If Roblox's process is still alive in the background while another non-system app (such as MuMu Launcher) is foreground for 2 consecutive checks past the 20s startup grace, Rejoiner cleanly force-stops the zombie PID and relaunches fresh. Transient system UIs (`com.android.settings`, `com.android.settings.root`, permission dialogs, `systemui`) and unreadable `dumpsys` outputs fail closed to `Unknown`.
5. **Visual OCR recovery:** Captures the physical SurfaceFlinger display hosting Roblox (supporting multi-display MuMu Android 15) and runs native Windows OCR (`Windows.Media.Ocr` with a center-cropped 2× dark-modal inverted retry pass and automatic Tesseract fallback):
   - **Disconnect / network error:** Force-stops Roblox via ADB and relaunches after `disconnect_confirmations` consecutive matches.
   - **Home / Charts / Roblox-VNG drop:** Force-stops and relaunches after 2 consecutive scans past the 20s startup grace window.
   - **Kick (Error 268 / explicit kick):** Force-stops and relaunches; 3 distinct kicks within 10 minutes stop only that VM (or force-stop Roblox on non-MuMu ADB devices) and notify.
   - **Ban (Error 267/600 / explicit ban):** Immediately stops only that VM (or force-stop Roblox on non-MuMu ADB devices) and notify.
   - **Rolling recovery limit:** More than 5 automatic recoveries within 15 minutes stops monitoring that target and sends a notification.
   - **Unknown / Loading / Home / Backgrounded / ADB loss:** Never triggers VM shutdown.
6. **Shutdown:** Stopping Rejoiner (`S` / `Esc` / `Enter` / `Ctrl+C` or `rejoiner stop`) leaves MuMu VMs running. Use `rejoiner mumu stop VM_INDEX` to stop a VM manually.

## Force-stop and MuMu "Root" (important)

Windows Rejoiner **never needs Termux `su` or Magisk** on MuMu.

| Mechanism | What it is | Needed for Rejoiner? |
| :--- | :--- | :--- |
| **ADB `am force-stop`** | Host-authorized shell command over ADB (`adb shell am force-stop com.roblox.client`) | **Yes — this is the recovery path** |
| **MuMu device Root setting** | Turns on ADB-as-root (`adbd` already root, `persist.nemu.root_state=open`). Often ships KernelSU userspace (`dusk` / `ksud`) | **No** for force-stop; optional system feature |
| **Classic `su` / Magisk for apps** | Per-app root binary so Termux or other apps can run as uid 0 | **Not present** on typical MuMu Root; not used by the Windows CLI |
| **Termux `su` inside the VM** | Requires a root manager that installs a classic `su` and grants Termux a profile | **Not required** and often unavailable on MuMu Root without extra KernelSU profile setup |

Live checks on MuMu Android 15 with Root enabled showed:

- `adb root` → `adbd is already running as root`
- `adb shell id` → `uid=0(root)`
- No classic `/system/xbin/su` for apps
- KernelSU CLI present at `/system/xbin/dusk` and `/data/adb/ksud`
- `am force-stop com.roblox.client` succeeds **without** app-level `su` (PID gone after stop; new PID after cold relaunch)

The Rust `AdbBackend::force_stop` path is intentionally **not root-dependent**: ADB's shell UID is allowed to issue `am force-stop`. Enabling MuMu Root does not change that path and does not give Termux a Magisk-style `su` automatically.

If you only use **Windows + MuMu**, ignore Termux root entirely. If you later run the **Termux CLI inside a MuMu VM**, treat it like any other Android device: use Wireless Debugging / ADB (non-root path) or a real per-app root grant if your root stack provides one.

## Roblox Sign-In

Sign in manually inside each MuMu VM through the official Roblox app. `rejoiner login status ACCOUNT` performs read-only screen inspection on an already-running VM without starting MuMu or entering credentials.

See also: [Installation](INSTALLATION.md), [Configuration](CONFIGURATION.md), [Storage](STORAGE.md), [Security](SECURITY.md), and [Troubleshooting](TROUBLESHOOTING.md).
