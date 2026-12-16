# Device Testing Record and MuMu ADB Integration

**Last updated:** 2026-12-17
**Project:** Hoho Rejoiner
**Scope:** Rust/Termux CLI, Android ARM64 executable, Windows/MuMu controller, ADB integration, and local Rust verification.
**Status:** This is an evidence log. It distinguishes source/unit verification from live device and Roblox session verification. It does not claim that separate Roblox accounts have been proven isolated across MuMu instances.

This document preserves reproducible test evidence and design decisions. Add the exact environment, command, observed result, and limitations for every new device test. Never include passwords, private-server links, access codes, cookies, or session tokens.

## 1. Current conclusions

1. The Rust CLI has previously been cross-compiled from WSL for Android ARM64 and the executable ran in MuMu's Termux environment.
2. MuMu Player's device-specific ADB executable can connect to running emulator instances. MuMu inventory exposes live ADB endpoints; the controller must refresh this inventory rather than derive ports from VM indexes.
3. Earlier manual tests confirmed that the selected ADB endpoint could be queried and, after an explicit root request, returned `uid=0(root)`. This does not imply that Termux itself has root access or that root is required by the current monitor.
4. The Windows controller now includes MuMu list/start/stop, typed inventory parsing, live endpoint discovery, account-to-VM assignment, readiness waits, ADB refresh/reconnect, per-account backends, and independent monitor runtimes.
5. The latest local Windows verification for commit `81d6b3d` passed `cargo fmt --check`, `cargo check --locked`, `cargo test --locked` (55 passed), `cargo clippy --locked -- -D warnings`, and `git diff --check`.
6. The Credential Manager round-trip test stored, read, verified, and removed a temporary dummy credential. It did not use a real Roblox password.
7. A live two-instance experiment used the same Roblox account in both MuMu instances and produced a Roblox session conflict (reported as error 276). This is evidence that concurrent use of the same account is unsafe for the test; it is **not** evidence of independent-account isolation.
8. On the latest inspection, both MuMu instances were stopped and `adb devices -l` showed no connected devices. Therefore no live MuMu readiness/reconnect test was performed as part of the 2026-12-16 credential-vault verification.
9. Windows Credential Manager commands are implemented, but credential retrieval is not integrated with Roblox login recovery. Automatic password entry, CAPTCHA/2FA automation, cookie extraction, and session-token injection are not implemented.
10. Process presence still does not prove a healthy Roblox server session. Launch acceptance and process observation must be reported as separate stages.

## 2. Test environment

### Windows host

- Operating system: Windows 11.
- Emulator: MuMu Player 15.0.
- MuMu Android image: Android 15.
- MuMu's device-specific ADB executable:
  `C:\Program Files\Netease\MuMuPlayer\nx_device\15.0\shell\adb.exe`
- Another ADB executable was found at:
  `C:\Program Files\Netease\MuMuPlayer\nx_main\adb.exe`

The tests in this record used the **device-specific** executable under `nx_device\15.0\shell\adb.exe`. Do not assume the other executable has identical behavior or targets the same server.

### Emulator / Android

- Android release: 15.
- Android SDK reported by the earlier device checks: API 35.
- Termux was installed inside the MuMu instance.
- Roblox package: `com.roblox.client`.
- Emulator architecture observations:
  - `uname -m` returned `aarch64`.
  - `getprop ro.product.cpu.abi` returned `x86_64`.
  - `getprop ro.product.cpu.abilist` reported x86_64 and ARM64 support (the complete value observed in the session also included x86).
- The ARM64 Rejoiner executable nevertheless ran in Termux. The ABI discrepancy is important: do not infer the emulator's complete execution model from `uname -m` or a single ABI property.

### WSL build environment

- WSL 2, Ubuntu 26.04.1 LTS (reported by the user).
- Linux username: `peace`.
- Rust: `rustc 1.100.1`, `cargo 1.100.1`.
- Android NDK: r29, extracted to `$HOME/Android/android-ndk-r29`.
- Rust target: `aarch64-linux-android`.
- Linker configured as `aarch64-linux-android24-clang`.

The toolchain versions are a historical snapshot, not a permanent minimum-version requirement.

## 3. Android ARM64 cross-compilation record

### Installed WSL packages

The following packages were installed:

```bash
sudo apt update
sudo apt install -y build-essential curl git unzip zip pkg-config libssl-dev
```

Rust was installed through rustup in WSL (this is the Linux build host, **not Termux**):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

The Android target was added:

```bash
rustup target add aarch64-linux-android
```

The WSL Cargo linker configuration was:

```toml
[target.aarch64-linux-android]
linker = "aarch64-linux-android24-clang"
```

The build environment was set with:

```bash
export ANDROID_NDK_HOME="$HOME/Android/android-ndk-r29"
export PATH="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
```

The repository was cloned into `~/hoho-hub-rejoiner`, then built using:

```bash
cargo build --release --locked --target aarch64-linux-android
```

The build completed successfully. The binary was copied to:

```text
dist/rejoiner-android-aarch64
```

Reported binary inspection:

```text
ELF 64-bit LSB pie executable, ARM aarch64, dynamically linked,
interpreter /system/bin/linker64, for Android 24, built by NDK r29
```

Reported SHA-256:

```text
03cfb8a845c3e45d44d238d2747d2fbb277c9152a3486018c7f258e0c3db8e54
```

**Interpretation:** this establishes that an Android ARM64 executable was produced. It does not establish compatibility with every Android device or emulator.

## 4. Termux executable smoke test

The binary was copied into the MuMu instance's Termux environment. The following commands were run there:

```bash
chmod +x rejoiner-android-aarch64
./rejoiner-android-aarch64 --version
```

Observed output:

```text
rejoiner 0.1.0
```

This confirms that the executable started and printed its version in the tested Termux environment. It is a smoke test, not a complete functional or stability test.

## 5. Rejoiner configuration and monitor observations

The setup wizard was run:

```bash
./rejoiner-android-aarch64 setup
```

A profile was created with these non-secret settings:

- Profile name: `Bf`.
- Roblox package: `com.roblox.client`.
- Public Place ID: `2753915549`.

A Discord webhook was also entered during setup. Its value is intentionally not recorded here. Never add real webhook URLs, private server links, access codes, or other credentials to this document.

Configuration validation returned:

```text
Configuration is valid (1 target(s)).
```

The profile listing showed:

```text
PROFILE                PACKAGE                              DESTINATION                    STATE
Bf                     com.roblox.client                    public Place ID                enabled
```

The monitor was started in the foreground:

```bash
./rejoiner-android-aarch64 start
```

During the earlier test, the monitor did not observe the Roblox process before its launch timeout and Android accepted a cold-launch request. The user confirmed that Roblox opened. The monitor was stopped with Ctrl+C.

**Important test caveat discovered later:** an earlier round of process-detection tests was performed while the MuMu instance was powered off. Those empty process results were invalid as evidence about Roblox process visibility. The instance was subsequently started, and the ADB process tests below succeeded. Do not reuse the earlier powered-off results as proof that MuMu hides Roblox processes.

## 6. MuMu ADB connection and root test

Use PowerShell on the Windows host. The commands below intentionally use the device-specific ADB path found on this machine:

```powershell
$ADB = "C:\Program Files\Netease\MuMuPlayer\nx_device\15.0\shell\adb.exe"
& $ADB devices
```

The connected instance was listed as:

```text
emulator-5554   device
```

The serial above is the serial observed in this test only. It is not a guaranteed or hard-coded MuMu serial.

### Initial shell identity

After an emulator instance had been restarted, the first shell identity check returned:

```text
uid=2000(shell) gid=2000(shell) ... context=u:r:shell:s0
```

This shows that the ADB shell initially had the Android shell identity, not root.

### Request root ADB

The following command was run:

```powershell
& $ADB root
```

Observed output:

```text
restarting adbd as root
```

A subsequent identity check:

```powershell
& $ADB shell id
```

returned:

```text
uid=0(root) gid=0(root) groups=0(root),... context=u:r:su:s0
```

This verifies root ADB for that running MuMu instance at that point in time. After an instance restart, ADB had returned to the shell identity and `adb root` had to be requested again. Therefore, future tooling must detect and verify the current ADB identity instead of assuming root persists across emulator restarts.

## 7A. Two-instance MuMu discovery and ADB root verification (2026-12-15)

The user created the second instance using MuMu's built-in **Copy** action with **Copy Info** enabled. The original/main instance was turned off before copying. The user reports that this copied device information, including IMEI-related information. Do not record or display actual IMEI values; none were collected for this test.

### MuMu CLI inventory

The management CLI was found at:

```text
C:\\Program Files\\Netease\\MuMuPlayer\\nx_main\\mumu-cli.exe
```

The inventory command was:

```powershell
& "C:\\Program Files\\Netease\\MuMuPlayer\\nx_main\\mumu-cli.exe" info --vmindex all
```

Relevant observed output (timestamps, window handles, and process IDs omitted):

| Field | VM index 0 | VM index 1 |
|---|---|---|
| Name | Android Device | Android Device-1 |
| Android version | 15.0 | 15.0 |
| ADB host | 127.0.0.1 | 127.0.0.1 |
| ADB port | 16384 | 16416 |
| Android started | true | true |
| Player process started | true | true |
| Player state | start_finished | start_finished |

### Connect both ADB endpoints

```powershell
& $ADB connect 127.0.0.1:16384
& $ADB connect 127.0.0.1:16416
& $ADB devices -l
```

Observed device list:

```text
127.0.0.1:16384        device product:p3q model:SM_G9980 device:p3q transport_id:6
127.0.0.1:16416        device product:p3q model:SM_G9980 device:p3q transport_id:7
emulator-5554          device product:p3q model:SM_G9980 device:p3q transport_id:5
```

The two TCP endpoints are the instance-specific connections reported by MuMu. `emulator-5554` was also present as an existing/default connection; do not infer which VM index it represents without checking MuMu's current inventory.

### Independently targeted shell identity and root

Both endpoints initially returned `uid=2000(shell)` when queried using `adb -s HOST:PORT shell id`.

ADB root was then requested separately:

```powershell
& $ADB -s 127.0.0.1:16384 root
& $ADB -s 127.0.0.1:16384 shell id
& $ADB -s 127.0.0.1:16416 root
& $ADB -s 127.0.0.1:16416 shell id
```

Both root requests produced no stdout. The subsequent identity checks independently returned `uid=0(root)` and `context=u:r:su:s0` for each endpoint.

**Verified:** both endpoints accept independently targeted commands and both reached ADB root after an explicit per-instance request. Empty stdout from `adb root` was not a failure; the subsequent `shell id` output is the verification evidence.

### Roblox process check on both instances

```powershell
& $ADB -s 127.0.0.1:16384 shell "pidof com.roblox.client"
& $ADB -s 127.0.0.1:16416 shell "pidof com.roblox.client"
```

The user reported no output from either command. No Roblox PID was returned by either check at that time. This does not prove Roblox is installed, nor does it prove process lookup is broken; Roblox may simply not have been open in either instance.

No two-instance force-stop or launch-isolation test was performed.

### Verified versus pending

- **Verified:** MuMu reports two running Android instances and distinct ADB ports: `16384` and `16416`.
- **Verified:** both endpoints appear in ADB after explicit `adb connect`.
- **Verified:** each endpoint can be targeted separately.
- **Verified:** ADB root was separately confirmed on both endpoints.
- **Observed:** both instances report identical Android product/model/device properties after Copy Info was enabled.
- **Not yet tested:** Roblox is installed and open in both instances.
- **Not yet tested:** stopping Roblox in one instance leaves Roblox running in the other.
- **Not yet tested:** launching Roblox in one instance leaves the other unchanged.
- **Not yet tested:** port stability after instance restart, MuMu restart, or instance reordering.
- **Not implemented:** Rejoiner host-side discovery, setup, profile-to-instance mapping, or independent monitoring.

## 7. Roblox process, force-stop, and launch tests through ADB

With Roblox open in the running MuMu instance, the following command was run:

```powershell
& $ADB shell "pidof com.roblox.client"
```

Observed PID:

```text
1919
```

The process details were inspected with:

```powershell
& $ADB shell "ps -p 1919 -o USER,PID,NAME,ARGS"
```

Observed output:

```text
USER           PID NAME                        ARGS
u0_a60        1919 com.roblox.client           com.roblox.client
```

The package was force-stopped:

```powershell
& $ADB shell am force-stop com.roblox.client
```

The command produced no useful stdout, but the user observed that Roblox closed. This is a successful behavior observation; do not interpret empty stdout as failure for this Android command.

Roblox was launched again:

```powershell
& $ADB shell monkey -p com.roblox.client 1
```

Observed output:

```text
Events injected: 1
```

The user confirmed that Roblox reopened.

### What this proves

For one running MuMu instance, the Windows host's ADB connection could:

- Reach the Android instance.
- Elevate adbd to root using MuMu's `adb root` support.
- Verify the resulting root identity.
- Find the Roblox process and inspect its process details.
- Force-stop the Roblox package.
- Request a package launch and observe Roblox reopen.

### What this does not prove

- That ADB root is available on physical Android devices.
- That every MuMu version or instance supports `adb root`.
- That Roblox joined the configured Place ID or private server.
- That process presence indicates a healthy Roblox session.
- That the commands work against multiple instances concurrently.
- That the same serial remains stable across restarts.
- That Termux itself has root permission.

## 8. Termux `sudo` / root experiment

A `sudo` command was invoked without arguments and printed usage information. The subsequent `sudo id` experiment was reported by the user as failing and asking for root authorization.

This is **not a verified successful Termux root test**. The exact final authorization result and resulting identity were not captured in the record.

Important distinctions:

- MuMu host-side `adb root` changes the ADB daemon identity for the selected emulator instance.
- Termux `su` or a Termux `sudo` wrapper asks Android's root-management mechanism to grant root to the Termux process.
- These are separate privilege paths. A successful `adb root` result does not imply that Termux has root.
- Rejoiner's current `doctor --check-root` implementation checks `su -c id`, not `sudo`.
- Root is optional for the existing Termux CLI. Do not ask the user to grant root just to run ordinary Rejoiner commands.

If this is retested, record the exact command, the prompt text with personal details removed, whether the user approved or denied it, and the full output of the resulting identity check. A root result is only confirmed when the command output actually identifies `uid=0`.

## 9. ADB integration and remaining multi-instance work

The successful one-instance test motivated a Windows-side ADB backend. The current Rust source now supports one selected ADB serial through the same monitor state machine used by Termux. This is a different execution model from the Android-local CLI; compilation and live-device verification are still pending.

The user has confirmed that multi-instance management is a desired direction. The goal is to let Rejoiner manage each MuMu instance independently, rather than assuming that one Termux process can see or control all emulator instances.

### Proposed responsibilities

A future host-side controller should:

1. Locate or configure the MuMu ADB executable without assuming one installation path.
2. Run ADB device discovery and parse the actual connected serial list.
3. Distinguish online, offline, unauthorized, and unavailable devices.
4. Associate a selected MuMu instance with its current ADB serial.
5. Check the ADB shell identity for each selected serial.
6. Request `adb -s SERIAL root` only when supported and explicitly configured.
7. Re-check `adb -s SERIAL shell id` after requesting root; never assume the request succeeded.
8. Detect the configured Roblox package on that instance.
9. Inspect process state and issue package-scoped stop/launch commands to that same serial.
10. Maintain independent per-instance profile selection, status, cooldowns, logs, and recovery state.
11. Handle emulator restarts and serial changes without sending commands to the wrong instance.
12. Report partial failures per instance without stopping unrelated instances.

### Multi-instance safety requirements

- Enumerate devices dynamically. Never hard-code `emulator-5554`, a port range, or an assumed number of instances.
- Every device command must be explicitly scoped with `adb -s <serial>`.
- Revalidate that the serial is still online immediately before destructive actions such as force-stop.
- Do not assume that the same serial always represents the same named MuMu instance after restart. Build and test a stable instance-identification strategy before persisting associations.
- Do not run root commands against every discovered device automatically. Root escalation must be visible, opt-in, and verified per device.
- Do not expose the ADB server on a public or LAN interface as a convenience. ADB provides powerful device control. Prefer a local host-side controller and a narrowly scoped local communication channel.
- Do not store private Roblox links, access codes, or webhook URLs in diagnostic output.
- Keep process detection separate from actual Roblox session-health detection.
- Do not send synthetic gameplay input or add anti-AFK behavior.

### Architecture decision to investigate

A host-side Windows controller is the most direct fit for MuMu because the tested ADB executable and ADB server are on Windows. The existing Termux CLI cannot simply assume it can reach the host's ADB server.

An ADB reverse-port-forwarding experiment was discussed but has **not** been completed or verified. In particular, `adb reverse tcp:5038 tcp:5037` alone does not prove that a Termux ADB client can communicate with the host ADB server. Any bridge must be tested end-to-end, scoped to localhost, and designed so that the client can target a specific serial safely.

Before choosing whether to integrate the controller into the Rust executable or ship a companion Windows process, compare:
- A native Windows Rust controller using the discovered ADB executable.
- A small local host agent exposing a restricted, authenticated API to Rejoiner.
- A Termux-to-host bridge using explicitly configured local forwarding.

Do not implement a broad unauthenticated ADB TCP listener.

## 10. Current implementation boundary

The Rust source now has `DeviceBackend`, `LocalBackend`, and `AdbBackend`. `LocalBackend` delegates to the existing Termux commands in `src/platform.rs`; `AdbBackend` runs package/process/launch commands through `adb -s SERIAL shell ...`. The shared monitor in `src/monitor.rs` accepts either backend. The CLI adds `rejoiner adb list|connect`, `rejoiner target device PROFILE [SERIAL]`, and `rejoiner mumu endpoints`.

This is a **single-device source implementation**, not verified release support. The selected device must already be online. Automatic MuMu startup, typed VM inventory, profile-to-VM assignment, ADB reconnection, Windows control/locking, and multi-instance monitoring are not implemented. The optional root-gated force-stop hook is not called by the monitor; normal recovery is non-root.

The existing profile model supports multiple Roblox experience profiles, but that is **not the same thing** as managing multiple emulator instances. The current `start --all` mode is constrained by package identity and must not be presented as multi-MuMu support.

## 11. Follow-up test plan

Perform these in order and record results before implementing broad multi-instance behavior:

1. **Instance inventory:** use `mumu-cli.exe info --vmindex all` and record VM indexes, runtime state, and reported ADB host/ports.
2. **ADB connection:** connect to each reported host/port using the MuMu ADB client, then confirm both appear in `adb devices -l`.
3. **Targeted identity/root:** run `adb -s HOST:PORT shell id` against each instance; request root only when intended and verify `uid=0` separately.
4. **Package presence:** confirm Roblox is installed in each instance, open it in both, and verify that each endpoint returns a PID.
5. **Stop isolation:** force-stop Roblox on one endpoint and verify that Roblox remains open in the other.
6. **Launch isolation:** launch Roblox on one endpoint and verify the other instance is unchanged.
7. **Restart behavior:** restart one instance, query MuMu inventory again, reconnect using the newly reported port, and determine whether the port remains stable.
8. **Offline behavior:** close one instance during monitoring and verify that commands fail safely without being redirected to another device.
9. **Concurrent monitoring:** only after the above, test independent per-instance timers, retries, logs, and stop controls.
10. **Security review:** confirm there is no network-exposed unauthenticated ADB endpoint and no secret leakage in logs.

Do not assume the expected serials or outputs. Capture the actual results from the current MuMu installation.

## 12. Known limitations and open questions

- Two MuMu instances have been discovered and independently addressed through their reported ADB ports; per-instance root is verified on both. Roblox process isolation is still untested because neither instance returned a PID in the latest check.
- Termux-side root remains unconfirmed.
- The ADB reverse-forwarding idea remains untested.
- MuMu VM indexes and ADB ports are available through the local management CLI. Their stability across restarts/reordering has not yet been tested; do not persist a VM-index-to-port mapping until lifecycle behavior is verified.
- ADB process detection cannot distinguish a live Roblox process displaying a disconnect screen from a healthy game session.
- The tested `monkey` launch confirms that Android accepted a launch event and the user observed Roblox reopen; it does not prove successful joining of a particular Roblox server.
- The current Rust source has a one-device ADB backend, but it has not passed Cargo verification or a live Windows device smoke test.
- The Android APK is outside the scope of this MuMu ADB work unless explicitly brought back into scope.

## 13. Evidence and maintenance rules

When extending this record:

- Label each item **verified**, **user-observed**, **reported but not captured**, **inferred**, or **not tested**.
- Preserve exact command output where useful, but redact secrets and personal identifiers.
- Include the MuMu version, Android image, Termux version, Windows version, ADB executable path, and number of active instances for new tests.
- Record whether ADB was running as `shell` or `root`.
- Record the actual serial returned by `adb devices`; do not turn one observed serial into a hard-coded assumption.
- Update this document and the engineering plan when implementation status changes.
- Do not claim multi-instance support until the isolation and restart tests in section 11 pass.


## 7B. Roblox process and targeted force-stop test on both instances (2026-12-15)

After opening Roblox in both MuMu instances, the user ran:

```powershell
& $ADB -s 127.0.0.1:16384 shell "pidof com.roblox.client"
& $ADB -s 127.0.0.1:16416 shell "pidof com.roblox.client"
```

Observed process IDs:

| MuMu VM index | ADB serial | Roblox PID |
|---|---|---:|
| 0 | `127.0.0.1:16384` | `2802` |
| 1 | `127.0.0.1:16416` | `2419` |

The user then ran a force-stop scoped to VM 0:

```powershell
& $ADB -s 127.0.0.1:16384 shell am force-stop com.roblox.client
```

The user reported that Roblox closed in the targeted instance, but the other Roblox session was also kicked. Both emulator instances were signed into the **same Roblox account**. Roblox account-session enforcement is therefore a confounding factor: the ADB command was explicitly scoped to VM 0, but the observed account kick prevents this test from proving independent Roblox session isolation.

**Conclusion:** separate ADB targeting and process discovery are verified. Independent Roblox session behavior is **not yet verified**. Repeat the force-stop/launch test later with a different Roblox account in each instance. Do not mark the isolation requirement complete until that test succeeds.


## 10. 2026-12-16 — Windows credential vault and repository verification

### Source and local verification

- Repository: `no-peace/hoho-hub-rejoiner`
- Local working directory: `C:\\Users\\Nipun\\Desktop\\projects\\game_projects\\Roblox\\Joiner\\rust_joiner`
- Branch: `main`
- Verified commit: `81d6b3dfb889289c38dc5b8c700666d5315657fc`
- Local branch state before the documentation batch: clean and synchronized with `origin/main` (`0 0` ahead/behind).

Commands completed successfully:

```powershell
cargo fmt --check
cargo check --locked
cargo test --locked
cargo clippy --locked -- -D warnings
git diff --check
git status --short --branch
git rev-list --left-right --count HEAD...origin/main
```

Test result: **55 passed, 0 failed**. The Credential Manager integration test used a temporary test-only username/password and a cleanup guard. No real account credentials were used.

### Credential-vault behavior verified

- Windows Credential Manager generic-credential APIs are used.
- Entries are namespaced as `HohoRejoiner/Roblox/<account-name>`.
- CLI commands are `rejoiner credentials set/status/remove`.
- Password input is hidden during entry.
- The password is not stored in `config.json`, logs, or doctor reports.
- Retrieval exists as an internal function but is not used by the monitor or a login workflow.

### Live-device limitation at this verification point

The Windows host was online, but MuMu instances were stopped and ADB returned no connected devices. No live VM start, boot-readiness, Roblox process, reconnect, or server-join test was performed in this verification batch.

No CI or GitHub Actions were run.


## 11. 2026-12-17 — credential secret-handling source review

### Source review

Reviewed `src/credentials.rs` and `Cargo.toml` on the repository default branch.

- **Verified in source:** the Windows credential vault uses the current user's Windows Credential Manager generic-credential API.
- **Verified in source:** password input is accepted as `Zeroizing<String>`; the UTF-8 input buffer is cleared after conversion to UTF-16, and the temporary UTF-16 buffer is zeroized on drop.
- **Verified in source:** retrieved passwords are held by `SecretString`, backed by `Zeroizing<String>`; `SecretString` and `RobloxCredentials` redact their `Debug` output.
- **Verified in source:** `RobloxCredentials` retrieval is internal groundwork only. No login automation or login-state detection is connected to it.
- **Limitation:** the username is an ordinary `String`; the Windows Credential Manager source buffer remains OS-owned until `CredFree`. Zeroization is best-effort and cannot guarantee removal of every copy made outside the application's owned buffers.
- **Not tested in this review:** fresh Cargo build/test run, live MuMu UI inspection, Roblox login-state classification, and any sign-in workflow.

The last recorded local Windows code verification remains the earlier credential-vault run: `cargo fmt --check`, `cargo check --locked`, `cargo test --locked` (55 passed), `cargo clippy --locked -- -D warnings`, and `git diff --check`. Do not interpret this source review or the documentation update as a new test run. No CI or GitHub Actions were run.


## 12. 2026-12-17 — current MuMu availability check

On the authorized Windows host, the updated local checkout was pulled from `origin/main` and the following commands were run:

```powershell
cargo run --locked -- mumu list
cargo run --locked -- adb list
```

Observed MuMu inventory:

```text
VM       NAME                     PLAYER       ANDROID      ADB
0        Android Device           stopped      stopped      not reported
1        Android Device-1         stopped      stopped      not reported
```

Observed ADB result: `No ADB devices found` (the ADB device list contained only its header).

- **Verified:** the current source compiled and both CLI commands executed successfully.
- **Verified:** both configured MuMu instances were stopped at the time of this check; no ADB device was connected.
- **Not tested:** UI hierarchy capture, login-state classification, Roblox process state, or any live sign-in flow.

The absence of an online MuMu device is why no real Roblox login-screen identifiers or UI classifier are being asserted. A synthetic parser test would not replace observing the current Roblox UI on the actual emulator. No CI or GitHub Actions were run.


## 13. 2026-12-17 — MuMu Android 15 UI hierarchy experiment

### Environment and lifecycle

- Windows host: user's Windows 11 laptop.
- Emulator: MuMu Player 15.0, Android 15.
- VM 0: `Android Device`; VM 1: `Android Device-1`.
- Only VM 0 was started for this test. VM 1 remained stopped.
- Start/stop were invoked through the Rejoiner CLI, not by direct MuMuManager lifecycle commands:
  - `cargo run --locked -- mumu start 0`
  - `cargo run --locked -- mumu stop 0`
- The CLI start command returned success; MuMu initially reported `starting_rom`, then later reported Android started and `start_finished`.
- The live inventory supplied ADB endpoint `127.0.0.1:16384`. The test connected to that reported endpoint; no port was guessed.
- Roblox package `com.roblox.client` was installed. A package-scoped launch request was issued. A Roblox process was observed (PID 1962 in this test only).
- No credentials, taps, text entry, account switching, or gameplay input were used.

### UI hierarchy capture

The Android `uiautomator` executable was present. On this MuMu Android 15 image, `uiautomator dump --compressed` returned non-zero process exit codes (135/139) in different attempts, while a readable XML hierarchy was still produced in one attempt.

The test:
1. Wrote the hierarchy to a temporary file under `/data/local/tmp`.
2. Read the XML through ADB into the local PowerShell process.
3. Parsed it in memory.
4. Emitted only counts, class names, resource IDs and boolean phrase categories; raw node text/XML was not printed or saved in the repository.
5. Removed the temporary file in a `finally` cleanup path.

One successful parse contained six nodes, Android alert/dialog-related resource IDs and standard Android widget classes. It included a generic Play/Continue-like label, but no explicit sign-in, sign-out, CAPTCHA, verification or password-field marker was observed in the sanitized summary. The dump also reported an error exit code, so exit status alone is not a valid indicator of whether the hierarchy file exists.

### Outcome and limitations

- **Verified:** a hierarchy can be produced and parsed on this image even when the UIAutomator process reports a non-zero exit code.
- **Verified:** the temporary XML file was removed by the cleanup path.
- **Verified:** Roblox process presence does not reveal authentication state.
- **Not established:** whether the observed alert was a Roblox sign-in screen, a network error, an update requirement, or another modal. No raw text was retained, and the sanitized signal set was insufficient to classify it.
- **Not established:** logged-in or logged-out state. No login classifier was implemented from this single ambiguous screen.
- **Not tested:** a CAPTCHA/2FA screen, a known logged-in screen, a known logged-out screen, or a different Roblox account.
- **Not tested:** server join success.

### Cleanup

VM 0 was stopped with `rejoiner mumu stop 0`. A final MuMu inventory reported both VM 0 and VM 1 stopped. The temporary UI hierarchy file was removed. The test ADB transport was disconnected; the ADB client retained an offline row for that serial after the VM stopped. This offline transport row is not evidence that the emulator remained running.

No source code for UI classification was changed during this experiment. No CI or GitHub Actions were run.


## 14. 2026-12-17 — read-only login status command smoke test

### Environment and preconditions

- Windows host with MuMu Player 15.0 / Android 15.
- Configured account: Main Account, assigned to VM 0.
- Before starting, MuMu inventory showed VM 0 and VM 1 both stopped; ADB showed no connected devices.
- VM 0 was therefore known to be stopped before this test. VM 1 was not started.

### Procedure

1. Ran cargo run --locked -- mumu start 0 and waited for Android boot and ADB readiness using the endpoint returned by MuMu inventory.
2. Ran cargo run --locked -- login status "Main Account".
3. The command verified the configured Roblox package was installed, captured the current UI hierarchy through serial-scoped ADB, classified it, and attempted to remove the temporary hierarchy file.
4. Ran cargo run --locked -- mumu stop 0.
5. Queried MuMu inventory and ADB again.

### Result

    Account : Main Account
    Device  : MuMu / ADB
    Login UI: Unknown
    ! The screen did not provide enough reliable evidence. Sign in manually if needed.

- **Verified:** the new command built and executed against the assigned MuMu device.
- **Verified:** the command returned Unknown rather than guessing a login state.
- **Verified:** the command completed its normal cleanup path; otherwise it would have returned a cleanup error.
- **Verified:** VM 0 was stopped by Rejoiner after the test. VM 1 remained stopped.
- **Observed:** after shutdown, ADB retained an offline transport row for VM 0. The MuMu inventory confirmed both VMs were stopped; an offline ADB row is not a running emulator.
- **Not established:** a known Roblox logged-out, logged-in, CAPTCHA/2FA, loading, or network-error screen. This was a command smoke test, not validation of every classifier state.
- **Not tested:** actual Roblox server session health or automatic recovery. The login status command is not connected to monitor decisions.

### Local source verification

On the same Windows host:
- cargo fmt --check — passed.
- cargo check --locked — passed.
- cargo test --locked — 64 passed, 0 failed.
- cargo clippy --locked -- -D warnings — passed.
- cargo run --locked -- login --help — passed.
- cargo run --locked -- login status --help — passed.
- git diff --check — passed.
- Local branch clean and synchronized with origin/main (0 0).

No CI or GitHub Actions were run. No credentials, raw UI XML, screenshots, or UI text were saved.


## 2026-12-17: MuMu Android 15 multi-display foreground probe

A controlled VM 0 test found that the first-match foreground parser could report the launcher even while Roblox owned the active MuMu display. The activity dump listed Lawnchair as an earlier `topResumedActivity` on display 0, while `topDisplayFocusedRootTask`, `ResumedActivity`, and `dumpsys window displays` identified Roblox on display 2. The parser was changed to prefer the top-display focused root task, then top-resumed/resumed activity, and finally focused-window/focused-app fallbacks. A regression test preserves top-resumed priority on ordinary single-display output. The test also confirmed that `logcat --help` on this image advertises `--pid=PID` and `-T TIME`; no Roblox log content was read or used. SurfaceFlinger exposed `SurfaceView[com.roblox.client/com.roblox.client.ActivityNativeMain]` after the app settled, but that only confirms the activity owns a SurfaceView; it does not distinguish Home/lobby from an active experience. After the parser fix, `rejoiner login status "Main Account"` correctly reported foreground `com.roblox.client`, ran UIAutomator, and returned `Unknown`. The classifier did not expose sufficient structural evidence to assign a login state. No raw hierarchy text or screen content was retained. VM 0 was stopped through Rejoiner afterward; final inventory showed VM 0 and VM 1 stopped, with a stale `offline` ADB transport row for VM 0.


The foreground parser correction and real-device command run passed local verification: `cargo fmt --check`, `cargo check --locked`, `cargo test --locked` (82 passed, 0 failed), `cargo clippy --locked -- -D warnings`, and `git diff --check`. Local branch was synchronized with `origin/main` (0 0). No CI was run.


## 2026-12-17: Roblox UIAutomator hierarchy control and sanitized structure

The MuMu Android 15 UIAutomator process exited with code 139 for both Android Settings and Roblox, but produced valid XML files in both cases. The Settings control hierarchy contained 22 nodes. The Roblox hierarchy root was `com.roblox.client` / `android.widget.FrameLayout` and contained six nodes: two `ScrollView`, two `TextView`, one `Button`, and the root container. Three nodes had non-empty text, none had password evidence, and one was clickable. Resource IDs were limited to generic alert title/message/button-panel/scroll-view identifiers. In-memory marker checks found no login, challenge, network/error, sign-out, authenticated-navigation, or loading markers; text values and raw XML were not printed or retained. `rejoiner login status "Main Account"` returned `Unknown`, correctly avoiding a guess. An earlier transient attempt returned `null root node returned by UiTestAutomationBridge`, while later attempts produced valid XML. This validates the code's file-based output check despite exit 139, but not any real login-state classification. VM 0 was stopped through Rejoiner after the test; VM 0 and VM 1 were confirmed stopped. ADB retained an `offline` transport row for VM 0.


## 2026-12-17: PID-scoped logcat research and startup probe

Android's current logcat help on this MuMu Android 15 image had previously advertised `--pid=PID` and `-T TIME`. Current AOSP source confirms `--pid` is passed into the logger-list allocation API and documents `-t N` as a bounded recent-entry dump (`-t` implies nonblocking dump; `-T` does not). Android's official documentation warns that options vary by OS version and that reading other UIDs' logs requires root/log/system access. No Roblox log content was captured or retained in this research step.

A controlled VM 0 startup attempt was made to validate actual PID-filtered logcat access using a non-Roblox Android process. MuMu's player process started, but Android did not reach the running/ADB-ready state within the bounded startup wait; `adb devices -l` remained empty. VM 0 was explicitly stopped through Rejoiner afterward. Final inventory confirmed VM 0 and VM 1 stopped and ADB had no connected devices. Therefore runtime `--pid` filtering and shell log-read permissions remain unverified on this image. No code or monitor behavior was changed based on this failed startup attempt.


## 10. 2026-12-17: MuMu startup wait review and bounded command capture

A review was triggered by concern that the VM was being stopped before Android finished loading.

### Previous inconclusive startup attempt

- VM 0's MuMu player process started, but Android did not reach the ADB-ready state during the then-configured 180-second readiness window.
- `adb devices -l` remained empty.
- The readiness check returned an error; it did not itself issue a VM shutdown.
- The test cleanup then explicitly stopped VM 0. In hindsight, that cleanup was premature if the Android image was still booting.
- The attempt did not establish whether this MuMu image would eventually finish booting. It must not be treated as evidence that the VM is unable to start.

### Code changes

- Increased the normal startup allowance from 180 seconds to 300 seconds.
- Transient MuMu inventory-query failures during readiness polling are now recorded as the latest observed state and retried until the deadline.
- A VM temporarily missing from the inventory during startup is retried until the deadline rather than immediately aborting the wait.
- If the MuMu launch CLI times out, its outcome is treated as ambiguous: the launch request may already have been accepted. Rejoiner continues polling the VM instead of reporting a definite launch failure.
- A readiness timeout does not issue a shutdown command. Starting and stopping remain separate explicit operations.
- Added a bounded subprocess capture path with independent stdout/stderr byte limits and continuous pipe draining. The MuMu launch command uses this bounded path.

### Verification

- Windows `cargo fmt --check` — passed.
- Windows `cargo check --locked` — passed.
- Windows `cargo test --locked` — 86 passed, 0 failed.
- Windows `cargo clippy --locked -- -D warnings` — passed.
- `git diff --check` — passed.
- Working tree clean and synchronized with `origin/main` (`0 0`).
- No MuMu instance was started for this code-only verification. The new five-minute readiness behavior still needs a live boot test; no claim is made that the current MuMu image has now been proven to boot successfully.
- No CI or GitHub Actions were run.

**Next live-test rule:** when testing VM 0, do not stop it merely because the first ADB check is empty. Allow the full five-minute readiness window, record the player/Android/inventory/ADB state during that period, and only stop the VM after a confirmed ready state or an explicit decision to abandon the test.


## Startup-wait safety clarification (2026-12-17)

The Windows `mumu start` and account-backend startup paths wait for MuMu's player/Android state, the current inventory-reported ADB endpoint, and `sys.boot_completed=1`. The readiness path does not issue a shutdown command when startup is slow, ADB is unavailable, or its deadline expires. `mumu stop` is a separate explicit command.

During the earlier inconclusive startup probe, VM 0 was explicitly stopped afterward as manual cleanup. That shutdown was not initiated by `ensure_instance_ready`; however, doing cleanup immediately after an inconclusive boot probe can interrupt a VM that is still loading. Future runtime validation must leave the instance powered on while it boots, continue observing readiness until the configured deadline, record a timeout as inconclusive, and not stop/restart the VM unless the user explicitly authorizes it. Do not use an empty ADB device list by itself as evidence that the VM should be shut down.


## 2026-12-17: Initial MuMu inventory retry hardening

A source review after the premature manual cleanup found one remaining startup edge case: the first MuMu inventory query could fail immediately before the retry loop began. That meant a transient CLI/inventory failure at the start of boot could abort readiness checking early, even though it did not shut the VM down.

The initial inventory lookup now retries transient query failures against the same overall five-minute startup deadline. It reports the last observed inventory error if the deadline expires. A successfully parsed inventory that does not contain the requested VM still returns a clear "VM does not exist" error; it is not treated as a transient boot delay.

Lifecycle safety remains unchanged:
- Readiness timeout never calls MuMu shutdown.
- Rejoiner does not automatically stop or restart an instance after a failed or inconclusive startup wait.
- Runtime validation must leave a slow VM powered on unless the user explicitly authorizes stopping it.
- An empty ADB list is an observation, not a shutdown condition.

This is a source change only. It has not yet been locally verified in this update, and no MuMu instance was started or stopped.


### Local verification after the inventory retry change

The updated `main` branch was pulled into the Windows checkout. The following checks completed successfully:

- `cargo fmt --check`
- `cargo check --locked`
- `cargo test --locked` — 86 passed, 0 failed
- `cargo clippy --locked -- -D warnings`
- `git diff --check`
- Local branch `main` clean and synchronized with `origin/main` (0 ahead / 0 behind).

No CI or GitHub Actions were run. No MuMu VM was started, stopped, or restarted for this source verification. The new retry path has passed compilation and the existing test suite, but it still needs a live slow-boot observation; that test must leave the VM running if readiness is not reached before the deadline.


## 2026-12-17 — bounded PID-scoped logcat diagnostic prototype

### Implementation

Added the Windows command:

```powershell
rejoiner adb logcat-probe SERIAL PACKAGE
```

The command is read-only and diagnostic-only:

1. Checks the selected ADB serial and asks the device's own `logcat --help` whether `--pid` and `-t` are advertised.
2. Resolves the current process PID with package-scoped `pidof`.
3. Runs one recent-entry read using `logcat -d -t 80 --pid=PID`.
4. Bounds captured output to 65,536 stdout bytes and 4,096 stderr bytes, with a 10-second timeout. The process runner continues draining pipes after the capture limit.
5. Rechecks the package PID after the read. A changed or unavailable PID makes the result inconclusive.
6. Prints only the capability/read outcome and byte count. Raw log lines are discarded and are never printed, persisted, or passed to the monitor.

Unsupported options, permission denial, timeout, truncation, process lookup failure, PID change, and empty output do not imply a healthy or unhealthy Roblox session. The probe does not parse markers and cannot trigger a relaunch.

### Local verification

On the authorized Windows checkout, the updated source passed:

- `cargo fmt --check`
- `cargo check --locked`
- `cargo test --locked` — 86 passed, 0 failed
- `cargo clippy --locked -- -D warnings`
- `git diff --check`

The branch was clean and synchronized with `origin/main` (0 ahead / 0 behind). No CI or GitHub Actions were run.

### Live-device status

**Not run.** No MuMu instance was started, stopped, or restarted during implementation or local verification. Actual `--pid` support and ADB shell permission to read Roblox logs on MuMu Android 15 remain unverified.

For the first live probe, require the user to have already started the VM and opened Roblox. Run only against the current inventory-reported ADB serial. Do not call `mumu start`, `mumu stop`, or any cleanup path as part of the probe. If the VM is still booting or the process is absent, wait and retry only after the device becomes ready; never interpret that state as a reason to shut it down.


### Read-only availability check after implementation (2026-12-17)

After local verification, Rejoiner's read-only `mumu list` and `adb list` commands were run. MuMu reported VM 0 and VM 1 both stopped, with no ADB endpoints reported; ADB reported no connected devices. Therefore the PID-scoped probe was **not** run. No VM lifecycle command was issued. The VM state was left unchanged.

### PID parser hardening and regression verification (2026-12-17)

A source review found that the diagnostic selected the first whitespace token containing only digits, which would also accept PID `0`. The parser now accepts only positive values that fit Android's numeric PID representation. The post-read identity check also treats a failed `pidof` command as inconclusive rather than relying only on its output.

Regression coverage includes a single PID, multiple PIDs (first PID selected), surrounding whitespace/newline, zero followed by a valid PID, non-numeric output, and empty output. The first local test run exposed an incorrectly escaped newline in the new test fixture; the fixture was corrected and the full verification was repeated.

**Verified locally on Windows after the correction:**
- `cargo fmt --check`
- `cargo check --locked`
- `cargo test --locked` — **87 passed, 0 failed**
- `cargo clippy --locked -- -D warnings`
- `git diff --check`
- `git status --short --branch` — clean `main`, synchronized with `origin/main` (0 ahead / 0 behind)

No CI or GitHub Actions were run. No MuMu VM was started, stopped, or restarted. The runtime logcat probe remains unverified because both instances were stopped during the read-only availability check.

### Same-account session collision remains an unresolved runtime constraint

The existing two-instance experiment showed that concurrently using the **same Roblox account** in VM 0 and VM 1 can produce Roblox error 276 and disconnect the earlier session. Rejoiner currently guarantees distinct device assignments for enabled Windows accounts, but it does **not** independently verify which Roblox username is signed in on each Android instance. Separate Rejoiner profile names and separate MuMu VMs are not proof of separate Roblox identities. Until account-identity verification is implemented and validated, users must ensure each concurrently monitored instance is signed into a different Roblox account. Do not describe multi-instance monitoring as same-account-safe.
