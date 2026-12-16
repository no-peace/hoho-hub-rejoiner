# MuMu Windows controller

**Status:** Sprint 1 adds a serial-scoped ADB backend and one-device foreground monitoring for an already-running MuMu instance. Build/device verification is pending. Automatic MuMu boot, assignments UI, and multi-instance orchestration are not implemented.

## Separation of responsibilities

The existing Android/Termux build continues to run the current monitor directly on Android. The Windows build is being extended into a host-side ADB controller: MuMu is the first emulator target, while physical Android phones and cloud phones can use the same backend whenever they expose a normal ADB serial or host:port endpoint.

The Android profile configuration and Windows instance assignments are different concerns. A game profile describes a Roblox destination and package. A Windows assignment will associate that profile with one MuMu VM index. Do not treat `rejoiner start --all` as multi-instance support.

## Initial Rust commands

The Windows build now has these management commands:

```powershell
rejoiner mumu list
rejoiner mumu start 0
rejoiner mumu stop 0
```

- `mumu list` invokes `mumu-cli.exe info --vmindex all`.
- `mumu start N` invokes `mumu-cli.exe control --vmindex N launch`.
- `mumu stop N` invokes `mumu-cli.exe control --vmindex N shutdown`.

The wrapper searches common MuMu installation locations and supports an explicit executable path through `HOHO_MUMU_CLI`. It does not calculate ADB ports from VM indexes. The source now includes `mumu endpoints`, which extracts the host/port pairs from the current inventory; this parser has fixture tests but has not yet been checked against a fresh run on the user's machine.

These commands are a first host-management layer, not a complete controller. The source also includes an ADB backend for monitoring one already-running device. A successful CLI exit means only that MuMu accepted the management command; it does not prove Android boot completion, ADB readiness, Roblox launch, or a successful game join.

## Sprint 1 ADB commands

The Rust CLI now provides these source-level commands:

```powershell
rejoiner mumu endpoints
rejoiner adb list
rejoiner adb connect HOST:PORT
rejoiner target device "Profile name" SERIAL
rejoiner target device "Profile name"
rejoiner start --target "Profile name"
```

- `mumu endpoints` parses ADB host/port values from the current `mumu-cli info --vmindex all` output. It does not derive ports from VM indexes.
- `adb list` lists ADB serials and their states.
- `adb connect` connects a Wi-Fi/cloud-phone/MuMu endpoint.
- `target device PROFILE SERIAL` saves the exact serial on that profile. Omitting SERIAL clears the assignment and returns the profile to local Termux mode.
- `start --target PROFILE` uses the saved ADB serial when present; otherwise it uses the local Termux backend. An ADB-assigned profile can run on a Windows host when its device is already online.
- A selected serial is checked with `adb -s SERIAL get-state` before monitoring. All subsequent device shell commands include `-s SERIAL`.

Root is not required for package detection, process detection, or VIEW-intent relaunch. The optional backend force-stop capability tries `adb -s SERIAL root` with a short timeout and verifies `id`; if root is unavailable it skips force-stop rather than failing normal recovery. The normal absence-based recovery path does not require force-stop. The optional force-stop hook is not currently invoked by the monitor; ordinary ADB recovery remains non-root. ADB polling errors are propagated instead of being silently treated as process absence.

## Current one-device Windows `rejoiner start` flow

For a profile with an ADB serial, the source selects `AdbBackend` and enters the shared monitor in the foreground. The device must already be running and ADB must already report it as `device`. Rejoiner does not start MuMu automatically. The Windows executable and this workflow still require local build and device verification.

The monitor can be stopped with Ctrl+C. The current Windows build has no native single-instance lock or cross-session stop command; `rejoiner stop` and `rejoiner restart` remain unsupported on Windows.

## Planned automatic `rejoiner start` flow on Windows

The intended workflow is:

1. Load the Windows controller configuration.
2. Let the user choose a saved Roblox game profile, or use `--target`.
3. Resolve the profile's explicitly assigned MuMu VM.
4. Query MuMu's current inventory.
5. If the selected VM is stopped, request its launch.
6. Poll the MuMu inventory until Android is reported started and the player state is ready, with a bounded timeout.
7. Refresh the instance's current ADB host and port from the inventory.
8. Connect using MuMu's installed ADB executable and verify the exact serial.
9. Optionally request ADB root only when the user has enabled that setting; verify with `shell id` rather than trusting the root command's output.
10. Launch the configured Roblox destination through that exact ADB serial.
11. Monitor Roblox process presence independently for that instance and keep all force-stop/launch operations scoped to its ADB serial.

A process being present does not prove Roblox is connected to a server. An accepted launch intent does not prove a successful join.

## Configuration direction

The Windows controller will have its own configuration under the Windows per-user application-data directory. It will contain:

- MuMu CLI and ADB executable overrides when automatic discovery is insufficient.
- A list of profile-to-VM assignments.
- Whether an assigned instance should be started automatically.
- Bounded boot and ADB readiness timeouts.
- An explicit ADB-root preference per instance.

Secrets such as private-server links, access codes, and Discord webhook URLs must not be copied into instance metadata or logs. The controller should reuse the existing validated game profile data where practical rather than duplicating credentials.

## Current test evidence

On the user's Windows 11 machine with MuMu Player 15.0:

- `mumu-cli.exe info --vmindex all` listed VM indexes 0 and 1.
- The observed ADB endpoints were `127.0.0.1:16384` and `127.0.0.1:16416`.
- Both endpoints accepted independent ADB commands and both were verified as root after an explicit ADB root request.
- With Roblox open in both instances, `pidof com.roblox.client` returned PID 2802 on VM 0 and PID 2419 on VM 1.
- A force-stop targeted at VM 0 closed Roblox there, but the user reported Roblox also kicked the other session because both instances were signed into the same Roblox account. This means the ADB command was scoped to VM 0, but account-session behavior prevented a clean isolation conclusion. A separate-account test is still pending.

The ADB ports above are observations, not constants. Re-query MuMu after every start/restart.

## Verification still required

- Build the current Rust source on Windows and run the Cargo checks before treating these commands as available.
- Run the new Rust `rejoiner mumu list` and `rejoiner mumu endpoints` commands on the user's Windows machine.
- Confirm `rejoiner mumu start 0` starts only VM 0, and `rejoiner mumu stop 0` stops only VM 0.
- Inspect real inventory output after a cold boot and after an emulator restart.
- Verify ADB readiness polling and refreshed serials.
- Repeat Roblox stop/launch isolation with different Roblox accounts.
- Build and manually test the Windows binary locally. No CI or GitHub Actions should be run.


## Current Rust controller implementation

The shared Rust CLI now has a Windows host path and a typed MuMu inventory model.

- `rejoiner mumu list` displays the live VM index, instance name, MuMu player state, Android-ready state, and any ADB endpoint reported by MuMu.
- `rejoiner mumu endpoints` displays endpoints alongside their VM identity rather than sorting endpoints and guessing which VM they belong to.
- `rejoiner target mumu ACCOUNT VM_INDEX` assigns a specific account to a MuMu VM. The Manage Accounts menu also exposes **Assign MuMu instance**.
- A VM index cannot be assigned to multiple accounts.
- Starting a selected account can start its MuMu VM, wait for MuMu/Android readiness, connect ADB, and wait for `sys.boot_completed=1`.
- The monitor now uses a separate device backend per account. Windows accounts can therefore monitor different MuMu instances concurrently.
- The MuMu backend rechecks Android readiness after ADB failures, rediscovers the assigned VM's current endpoint, and reconnects before retrying an operation. It does not keep using a stale endpoint after an emulator restart.
- Windows has its own AppData paths and an authenticated loopback control channel for single-instance locking and `stop` requests.

### Current verification boundary

The typed inventory parser has unit tests for preserving VM-to-endpoint identity. The Windows code still requires a complete local compile/test pass and live MuMu validation after these changes. In particular, verify the real JSON inventory fields emitted by the installed MuMu version when VMs are running and after a cold boot. If MuMu does not expose the endpoint in that inventory, the controller must use a documented MuMu API/CLI method to resolve it; it must not fall back to guessed port formulas.

The current machine test previously found two MuMu instances, but both were stopped at the time of that inspection. Live ADB readiness and separate-account Roblox behavior remain unverified. Do not treat the code as a production-ready multi-account release until those tests pass.
