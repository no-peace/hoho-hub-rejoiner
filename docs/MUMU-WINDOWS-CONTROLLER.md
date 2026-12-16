# Windows / MuMuPlayer controller

**Status date:** 2026-12-17
**Implementation status:** MuMu lifecycle management, VM assignment, ADB readiness/reconnect, and independent per-account monitor runtimes are implemented in the Rust source. Local Windows Rust verification has passed. Live Roblox session isolation across different accounts still requires dedicated verification.

## Responsibilities

The Windows build is a host-side controller. It runs on Windows, discovers MuMu through MuMu's management CLI, and controls each Android VM through its current ADB endpoint. It does not use Termux paths.

A configured account/profile contains a Roblox destination and package. Its Windows device assignment selects one MuMu VM index or an explicit ADB serial. Do not copy secrets into VM metadata.

## Commands

```powershell
# MuMu inventory and current ADB endpoints
rejoiner mumu list
rejoiner mumu endpoints

# Start or stop one MuMu VM explicitly
rejoiner mumu start 0
rejoiner mumu stop 0

# ADB device management
rejoiner adb list
rejoiner adb connect HOST:PORT

# Assign/clear an account's MuMu VM
rejoiner target mumu "Account name" 0
rejoiner target mumu "Account name"

# Assign/clear an explicit ADB serial for a profile
rejoiner target device "Profile name" SERIAL
rejoiner target device "Profile name"

# Run assigned accounts independently
rejoiner start --all
rejoiner status
rejoiner stop
```

The interactive main menu also provides **Manage Accounts** and **Assign MuMu instance**.

## Assignment behavior

- Every enabled Windows account must have a distinct MuMu VM or ADB device assignment when using `start --all`.
- Explicit assignments are reserved first.
- Unassigned enabled accounts are assigned the lowest available VM index in sorted inventory order.
- A VM already assigned to another account cannot be assigned again.
- Assigning a MuMu VM clears the profile's explicit ADB serial.
- Assigning an explicit ADB serial clears its MuMu assignment.
- The selected MuMu instance's current ADB endpoint is obtained from live inventory. Do not hard-code ports or infer them from the VM index.
- A stopped assigned VM can be started when its auto-start setting is enabled.

## Startup and readiness

The controller distinguishes these stages:

1. MuMu player process started.
2. MuMu reports Android started.
3. ADB endpoint is discovered from the latest inventory.
4. ADB transport is connected and authorized.
5. Android reports boot completed.
6. Roblox package is installed.
7. Launch request is accepted.
8. Roblox process is observed.

A timeout at one stage is not success at a later stage. Startup uses bounded deadlines and reports the last observed state. ADB failures trigger a refresh of the assigned VM's live endpoint and a bounded reconnect attempt.

Read-only backend operations may be retried after reconnect. A launch request is not blindly repeated after an ambiguous timeout because Android may already have accepted it.

## Monitoring and shutdown

Each account has a separate backend and monitor runtime. `rejoiner start --all` validates that enabled accounts do not share a device assignment. A device becoming unavailable is treated as a device error with cooldown/recovery handling; it is not treated as proof that Roblox exited.

Stopping Rejoiner does not automatically shut down MuMu. Use `rejoiner mumu stop VM_INDEX` only when you explicitly want to stop that VM.

## Roblox login and credentials

Sign into Roblox manually in each MuMu instance, or use Roblox's official Quick Login. A cloned VM may inherit the source instance's login state; inspect the account shown in Roblox before assigning it.

Windows-only credential commands are available:

```powershell
rejoiner credentials set "Account name"
rejoiner credentials status "Account name"
rejoiner credentials remove "Account name"
```

They store optional username/password data in the current Windows user's Credential Manager. The retrieval function is not yet consumed by a login workflow. These commands do **not** perform automatic sign-in. The retrieved password wrapper uses zeroizing application-owned buffers and redacted debug formatting, but this is not a guarantee that every operating-system or runtime copy is erased. The login-state detector is not implemented yet. Do not use cookies, session-token injection, password typing into an uncertain foreground window, CAPTCHA bypass, or automated 2FA.

## Verification boundary

Local Windows checks have passed for formatting, compilation, the unit suite, and Clippy. The credential-vault round-trip test used a temporary test credential and removed it afterward.

Live device testing has confirmed that MuMu inventory and ADB endpoints can be discovered on the user's Windows machine. A prior same-account/two-instance experiment caused a Roblox session conflict, so it does not prove independent account isolation. A dedicated different-account test is still required before claiming that Roblox sessions are isolated across VMs.

See [MuMu tooling research](MUMU-TOOLING-RESEARCH.md) for the third-party wrapper review and the 2026-12-17 UIAutomator experiment. Also see [device testing record](DEVICE-TESTING-AND-MUMU-ADB.md), [storage map](STORAGE.md), [security model](SECURITY.md), and [troubleshooting](TROUBLESHOOTING.md).
