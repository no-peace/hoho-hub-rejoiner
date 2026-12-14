# Device Testing Record and MuMu ADB Integration

**Last updated:** 2026-12-15  
**Project:** Hoho Rejoiner  
**Scope:** Rust/Termux CLI, Android ARM64 executable, MuMu Player testing, and the proposed Windows ADB controller.  
**Status:** This is a record of tests actually performed and observations reported by the user. It is not a claim that multi-instance support is implemented.

This document is intended to preserve reproducible test evidence and design decisions for future development. Keep new results in the relevant section, including the exact command, environment, output, and whether the result was independently observed or reported by the user.

## 1. Current conclusions

1. The Rust CLI can be cross-compiled from WSL for Android ARM64 and the resulting executable ran in MuMu's Termux environment.
2. MuMu Player's device-specific ADB executable can connect to a running emulator instance.
3. For the tested running instance, `adb root` restarted adbd as root. A subsequent `adb shell id` confirmed `uid=0(root)`.
4. With Roblox open in that instance, ADB could find the Roblox process, force-stop Roblox, and launch it again.
5. These ADB operations were verified for one connected instance only. Multi-instance discovery, serial-to-instance mapping, parallel monitoring, and independent profile assignment have **not** been implemented or tested.
6. The Termux `sudo` experiment did not establish that Termux itself has usable root access. The user's latest report was that `sudo id` failed and prompted for root authorization. Do not equate this with a successful root grant.
7. The normal Rejoiner CLI currently uses Android commands from inside Termux. It does not yet communicate with the Windows host's ADB server and does not manage MuMu instances.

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

## 9. Why ADB is now a planned MuMu integration

The successful one-instance test demonstrates that a Windows-side ADB controller may provide a reliable way to manage MuMu instances from the host. This is a different execution model from the current Android/Termux CLI.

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

The existing Rust/Termux CLI currently runs Android commands such as `pm`, `am`, `pidof`, and `ps` in its own Android environment. Its process integration is in `src/platform.rs`; monitoring and recovery are in `src/monitor.rs`; root diagnostics are in `src/doctor.rs`.

There is currently no Windows MuMu ADB module, no ADB serial discovery, no host-side controller, no multi-instance registry, and no per-emulator monitor lifecycle.

The existing profile model supports multiple Roblox experience profiles, but that is **not the same thing** as managing multiple emulator instances. The current `start --all` mode is constrained by package identity and must not be presented as multi-MuMu support.

## 11. Follow-up test plan

Perform these in order and record results before implementing broad multi-instance behavior:

1. **Instance inventory:** start two MuMu instances, run `adb devices`, and record the actual serials and states.
2. **Targeted identity:** run `adb -s SERIAL shell id` against each serial; then test `adb -s SERIAL root` and verify identity separately for each.
3. **Package isolation:** install/open Roblox in both instances and confirm that each serial reports its own package process.
4. **Stop isolation:** force-stop Roblox on one serial and verify that Roblox remains open in the other.
5. **Launch isolation:** launch Roblox on one serial and verify the other instance is unchanged.
6. **Restart behavior:** restart one instance, rediscover devices, and determine whether its serial remains stable or changes.
7. **Offline behavior:** close one instance during monitoring and verify that commands fail safely without being redirected to another device.
8. **Concurrent monitoring:** only after the above, test independent per-instance timers, retries, logs, and stop controls.
9. **Security review:** confirm there is no network-exposed unauthenticated ADB endpoint and no secret leakage in logs.

Do not assume the expected serials or outputs. Capture the actual results from the current MuMu installation.

## 12. Known limitations and open questions

- The ADB test currently covers one MuMu instance only.
- Termux-side root remains unconfirmed.
- The ADB reverse-forwarding idea remains untested.
- A stable MuMu instance identity mechanism has not yet been established.
- ADB process detection cannot distinguish a live Roblox process displaying a disconnect screen from a healthy game session.
- The tested `monkey` launch confirms that Android accepted a launch event and the user observed Roblox reopen; it does not prove successful joining of a particular Roblox server.
- The current Rust CLI has not yet been adapted to use host-side ADB.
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
