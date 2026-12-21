# Windows / MuMuPlayer Controller

The Windows build (`rejoiner-windows-x86_64-v0.1.0.exe`) discovers MuMuPlayer VMs via `MuMuManager`, resolves live ADB endpoints from inventory, and monitors each assigned account independently.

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

1. **Startup stages:** Player process started → Android started → live ADB endpoint discovered → ADB connected & authorized → `sys.boot_completed=1` → Roblox installed → package-scoped launch sent → primary Roblox process observed.
2. **ADB reconnect:** Transient ADB errors trigger an inventory refresh and bounded reconnect. Ambiguous launch timeouts are not blindly repeated.
3. **Visual OCR recovery:** Captures the physical SurfaceFlinger display hosting Roblox (supporting multi-display MuMu Android 15) and runs native Windows OCR (`Windows.Media.Ocr`):
   - **Disconnect / network error:** Force-stops Roblox via ADB and relaunches after `disconnect_confirmations` consecutive matches.
   - **Kick (Error 268 / explicit kick):** Force-stops and relaunches; 3 distinct kicks within 10 minutes stop only that VM and notify.
   - **Ban (Error 267/600 / explicit ban):** Immediately stops only that VM and notifies.
   - **Unknown / Loading / Home / ADB loss:** Never triggers VM shutdown.
4. **Shutdown:** Stopping Rejoiner (`Ctrl+C` or `rejoiner stop`) leaves MuMu VMs running. Use `rejoiner mumu stop VM_INDEX` to stop a VM manually.

## Roblox Sign-In

Sign in manually inside each MuMu VM through the official Roblox app. `rejoiner login status ACCOUNT` performs read-only screen inspection on an already-running VM without starting MuMu or entering credentials.

See also: [Installation](INSTALLATION.md), [Configuration](CONFIGURATION.md), [Storage](STORAGE.md), [Security](SECURITY.md), and [Troubleshooting](TROUBLESHOOTING.md).
