# Roblox account sessions and Rejoiner automation

**Research baseline:** 2026-12-16  
**Implementation status updated:** 2026-12-17  
**Scope:** Roblox account/session handling, Android app storage, MuMu multi-instance operation, and safe automation boundaries.

## Findings

### 1. Roblox account switching

Roblox documents an Account Switcher for the **website**. It supports up to five accounts on one device, but Roblox does not document it as a way to switch accounts inside the Android client or provision independent Android emulator sessions.

Roblox also provides a session-management page under account security settings. Users can inspect active sessions and log out individual sessions or other sessions.

Sources:
- [Roblox Support — Account Switching](https://en.help.roblox.com/hc/en-us/articles/21037888001044-Account-Switching)
- [Roblox Support — Session Management](https://en.help.roblox.com/hc/en-us/articles/14482664311060-Session-Management)

### 2. Where Android app state lives

Android gives each application private internal storage and an application identity. Other applications cannot normally read that private internal storage. Android 10 and later also encrypt app-specific internal storage.

This means Roblox login state is not a supported public configuration file that Rejoiner can safely edit. Its exact on-disk schema, token format, encryption and key-management behavior are not public contracts. Rejoiner must not depend on guessed filenames, private databases, cookies, refresh tokens, Android Keystore material, or reverse-engineered session formats.

Sources:
- [Android Developers — Access app-specific files](https://developer.android.com/training/data-storage/app-specific)
- [Android Developers — Data and file storage overview](https://developer.android.com/training/data-storage)

### 3. MuMu multi-instance isolation

MuMu officially supports multiple independent emulator instances. Its multi-instance guide documents creating, starting, stopping, copying and managing instances. MuMu also documents that copying an instance copies installed apps and cached data.

This has an important operational consequence: a copied instance may inherit the source instance's Roblox app state. Before assigning a copied instance to a different Roblox account, the user should open Roblox in that instance and sign out / sign in through Roblox's normal UI. Rejoiner should not assume that a cloned VM is already authenticated as a different account.

MuMu documents an ADB interface and a CLI inventory. Rejoiner should resolve each VM's current ADB endpoint from live MuMu inventory, then scope every device command with the exact ADB serial. VM index-to-port formulas and hard-coded ports are not acceptable.

Sources:
- [MuMu Player — Multi-instance function tutorial](https://www.mumuplayer.com/help/win/multi-instance-guide.html)
- [MuMu Player — Developers' Essentials: ADB manual](https://www.mumuplayer.com/help/win/developers-essentials-manual.html)
- [Android Developers — Android Debug Bridge](https://developer.android.com/tools/adb)

## Product decisions

1. Ship two platform builds from the same Rust codebase:
   - Android/Termux build: local Android process detection and launch; root is optional.
   - Windows build: Windows-native paths and process management, MuMu CLI lifecycle control, and ADB device operations.
2. Keep account records separate from the reusable game catalogue.
3. On Windows, assign each saved Roblox account to one explicit MuMu VM index. Resolve its current ADB serial from live MuMu inventory at runtime.
4. Start a stopped assigned VM only when the account is selected or the user explicitly enables auto-start for it.
5. Wait for MuMu's Android-ready state, then ADB device state, then Android boot completion before issuing app commands. An ADB device state alone does not prove Android has finished booting.
6. Launch the configured Place ID or supported Roblox link in the assigned instance. Detect app process state independently for every instance.
7. Keep Roblox sign-in user-controlled. On first setup, if Roblox is not signed in, launch the app and ask the user to complete sign-in normally. Once signed in, the separate MuMu instance retains its own app state.
8. Do not read, export, modify, copy, or inject Roblox cookies, session tokens, private databases, or Android Keystore material.
9. Optional Windows username/password storage was later implemented using the current user's Credential Manager. Retrieval is internal groundwork only and is not connected to sign-in. Do not automate password entry, repeated login attempts, CAPTCHA handling, or synthetic UI taps. This protects user accounts and avoids relying on undocumented authentication internals.
10. Report what is actually known: VM running, ADB connected, Android boot completed, Roblox package installed, Roblox process running, and launch intent accepted. None of these alone proves that a game server join succeeded.

## Windows controller design

The Windows controller should use a typed inventory record, not a sorted list of ADB endpoints. Each record needs at least:

- MuMu VM index
- MuMu instance name
- player process state
- Android started/ready state
- reported ADB host and port, when available
- resolved ADB serial and connection state

The controller must preserve the relationship between VM index and endpoint. It must never pair endpoints to VM indexes based only on sorting.

Suggested workflow for one account:

1. Resolve account-to-VM assignment.
2. Query mumu-cli info for all VM indexes.
3. Start the assigned VM if configured and currently stopped.
4. Poll inventory until the VM and Android are ready, with a bounded timeout.
5. Read the current ADB host and port from that VM's inventory.
6. Connect using MuMu's device-specific ADB executable.
7. Verify the exact serial and wait for sys.boot_completed=1.
8. Verify Roblox is installed in that VM.
9. Launch the configured Roblox destination through that serial.
10. Monitor that VM independently; recover only that VM's Roblox process.
11. On ADB loss or MuMu restart, rediscover the endpoint and reconnect before issuing further commands.

For multiple accounts, run one independent monitor state machine per assigned VM. A monitor must never use a serial resolved for another VM. Stopping Rejoiner should not shut down MuMu instances unless the user explicitly requests that behavior.

## Limitations and account-safety notes

- Roblox public documentation does not provide a supported Android API for silent login or session transfer between emulator instances.
- ADB can launch apps and inspect permitted process state; it cannot reliably tell whether Roblox is displaying a disconnect screen while its process remains alive.
- MuMu instance cloning can copy existing app data. Verify the account shown inside each cloned instance before assigning it.
- Roblox notes that enforcement against one account can affect alternate accounts it determines belong to the same user. Multiple accounts are not an isolation boundary from Roblox moderation.
- This project is a device/app lifecycle utility. It must not add gameplay macros, anti-AFK input, CAPTCHA automation, credential harvesting, or mechanisms to bypass Roblox security controls.

This document began as research/design input and is not a current implementation status report. The Windows multi-instance controller was implemented later; consult [Architecture](ARCHITECTURE.md), [MuMu controller](MUMU-WINDOWS-CONTROLLER.md), and the [device-testing record](DEVICE-TESTING-AND-MUMU-ADB.md) for current source and runtime evidence.


## Additional verified findings from the December 2026 implementation review

### 4. Supported mobile login path

Roblox's official mobile support instructions describe opening the Roblox mobile app and entering the account username/password in the app's login screen. Roblox's Account Switcher documentation explicitly describes the feature as a web account switcher, not an Android-client API.

No official supported interface was found for silently signing into the Roblox Android app from a third-party controller. The product should therefore use a one-time manual sign-in per MuMu instance, then preserve that instance's app data across normal monitoring and recovery.

Sources:
- [Roblox Support — Mobile: Logging In and Out](https://en.help.roblox.com/hc/en-us/articles/203313450-Mobile-Logging-In-and-Out)
- [Roblox Support — Account Switching](https://en.help.roblox.com/hc/en-us/articles/21037888001044-Account-Switching)

### 5. MuMu clone semantics and ADB identity

MuMu's multi-instance documentation says a copied instance duplicates the source device's settings and data. That confirms that cloning an already-authenticated instance can duplicate its Roblox state; it does not create a new Roblox identity. The correct setup is to create or clone the Android environment, then sign into the intended Roblox account separately in each instance.

MuMu's Windows developer guide documents connecting ADB to the emulator's reported port and using adb -s <serial> when multiple devices are connected. The implementation was also checked against the installed MuMu version's live JSON inventory: the host address field is 'adb_host_ip', paired with 'adb_port'. Do not replace this with a guessed VM-index-to-port formula.

Sources:
- [MuMu Player — Multi-instance function tutorial](https://www.mumuplayer.com/help/win/multi-instance-guide.html)
- [MuMu Player — Developers' Essentials: ADB manual](https://www.mumuplayer.com/help/win/developers-essentials-manual.html)

### 6. Session-preservation rules

- Use Android package force-stop/relaunch only when necessary; do not clear package data or uninstall Roblox as a recovery action.
- Never transfer Roblox's private app data between instances as a login mechanism.
- Treat a copied VM as potentially carrying the source account's session until the user verifies and changes it.
- If Roblox opens to its login screen, report that sign-in is required and wait for the user. Do not store passwords or attempt automated credential entry.
- Keep each MuMu VM assigned to one account and prevent two account records from sharing the same VM index.
- On ADB failure, rediscover the assigned VM's current endpoint and reconnect; do not keep using a stale endpoint.

### 7. Limits of process-only monitoring

The Android process being alive is not evidence that Roblox is connected to a game server. Reliable detection of an in-game disconnect screen would require a separate, version-sensitive UI observation layer (for example, screenshots plus image/OCR classification). That feature should be optional, tested against current Roblox UI versions, and report uncertainty. It must not claim a successful rejoin solely because an activity launch or process start was accepted.

A future UI-observation feature must not read credential screens, scrape account tokens, or automate login. It should focus narrowly on identifying known Roblox connection/error states and requesting a normal relaunch when confidence is high.


## Implementation update — 2026-12-17

The Windows credential-storage groundwork now exists in `src/credentials.rs`:

- `credentials set/status/remove` operate on the current Windows user's Credential Manager.
- Password retrieval is represented by a redacted `SecretString` backed by `zeroize::Zeroizing<String>`.
- Credential retrieval is not called by the monitor and does not sign into Roblox.
- No login-state classifier has been implemented yet. The next step is a separate, fail-closed state observer; it must not inspect or retain unrelated account information from the UI hierarchy.

See [ADR-0001](decisions/0001-windows-credential-storage.md) for the rationale and [Security](SECURITY.md) for memory-handling limitations.
