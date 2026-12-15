# Troubleshooting

## Start with diagnostics

Run:

```sh
rejoiner doctor
rejoiner config validate
rejoiner status
rejoiner logs --lines 200
```

The doctor report is written to the reports directory shown by `rejoiner paths`. It records device and Termux capabilities, not private target values.

Use `rejoiner doctor --check-root` only when you explicitly want to request a root availability check from your root manager. Root is not required for normal monitoring.

## Common issues

### The profile picker does not show the game I want

Run `rejoiner target list` to see all saved profiles and whether each is enabled. Add a missing profile with `rejoiner target add`. A disabled profile is shown in the picker but cannot be started; enable it with `rejoiner target enable "Profile name"`. Use `rejoiner start --target "Profile name"` to select a profile directly, or `rejoiner start --all` to monitor every enabled profile with distinct package IDs. If multiple enabled profiles use the same Roblox package, `--all` stops with an explanation; choose one profile from the picker instead.

### Setup rejects a public Roblox game URL

For a public experience, paste a URL containing `/games/<numeric-place-id>/...` or enter the numeric Place ID directly. Share/invite links belong in the private server/share-link option. Rejoiner never prints saved private links or access codes in the profile menu.

### Termux was not detected

Run the command inside the official Termux app. A desktop terminal or another Android shell is not a supported runtime.

### Roblox package is not installed or cannot be queried

Check the Android package identifier in the target configuration. The default is `com.roblox.client`, but alternate Roblox distributions may use another identifier. Run `rejoiner doctor` to see package identifiers containing `roblox`.

### Android accepts a launch request but Roblox does not open

An accepted Activity Manager request is not proof that the target app started or joined a server. Check that the package is installed, the Place ID/link is valid, and Android can resolve the link. Run `rejoiner test TARGET` for one manual launch request.

### The monitor keeps requesting launches

Process inspection can be restricted or vary across Android versions. The monitor uses `pidof` and a `ps` fallback, but it cannot prove session connectivity. Review the device report and log output. Do not treat a process-lookup failure as proof that a Roblox session disconnected.

### Roblox shows a disconnect or kick screen while the app remains open

The Rust CLI detects process presence only in both local Termux and ADB host modes. It cannot inspect the Roblox accessibility tree or determine that a visible disconnect/kick overlay is present. Screen-level recovery requires a separately integrated and device-verified Android AccessibilityService bridge.

### Discord notifications do not arrive

Check that the webhook URL is valid and has not been revoked. Network failures, Discord rate limits, duplicate suppression, and the minimum send interval can defer or suppress a notification. Monitoring continues even if webhook delivery fails. Never paste the webhook URL into a public issue.

### The monitor does not stop from another session

Run `rejoiner stop` from the second Termux session. If the control socket is stale, close the original monitor session with Ctrl+C, wait for it to exit, and retry. Do not delete a live socket while the monitor is active.

### Android stops monitoring in the background

Keep the monitor in the foreground when possible. Review the device's battery optimization settings for Termux. A Termux wake lock may help, but Android/OEM process management can still stop the process.

## Safe data handling

Do not upload your full configuration file or share private server links/access codes. When reporting an issue, include the relevant log lines and the diagnostic report only after checking that no personal information is present.

## Windows / generic ADB host mode (experimental)

The Rust source includes a one-device Windows ADB monitor for an already-running emulator, physical phone, or cloud phone. It has not yet passed local Cargo checks or a Windows device smoke test. Use the commands below after building the Windows executable. Detailed MuMu test evidence and executable paths are recorded in [Device Testing Record and MuMu ADB Integration](DEVICE-TESTING-AND-MUMU-ADB.md).

### ADB shows no connected device

Run `rejoiner adb list`. For a Wi-Fi phone, cloud phone, or MuMu instance, connect the endpoint reported by its provider or by `rejoiner mumu endpoints` using `rejoiner adb connect HOST:PORT`. The device must appear in state `device`; `offline` and `unauthorized` devices cannot be selected. Set `HOHO_ADB` if Rejoiner cannot find the correct ADB executable.

### Profile is not assigned to an ADB device

Run `rejoiner target list`, then `rejoiner target device "Profile name" SERIAL`. The serial must match a device in `rejoiner adb list`. Start only that profile with `rejoiner start --target "Profile name"`. Clearing the serial with `rejoiner target device "Profile name"` returns the profile to local Termux mode.

### ADB disconnects while monitoring

The current one-device monitor surfaces ADB polling/transport errors and exits rather than treating a disconnected device as a Roblox process absence. Automatic ADB reconnection is not implemented. Reconnect the device, verify it appears in state `device`, then start the profile again.

### Root is unavailable

Root is not required for package detection, process detection, or relaunch. The optional root-gated force-stop capability is not called by normal recovery. Do not grant root merely to use the ADB monitor.

### MuMu management commands

The CLI source includes `rejoiner mumu list`, `start`, `stop`, and `endpoints`. The endpoint command reads the current MuMu inventory; it does not calculate ports from VM indexes. A successful MuMu command means only that the management CLI accepted the request, not that Android is booted or ADB is ready.

## MuMu Player multi-instance ADB troubleshooting

### MuMu lists two instances but ADB shows only one

Inspect all instances using MuMu's management CLI:

```powershell
& "C:\\Program Files\\Netease\\MuMuPlayer\\nx_main\\mumu-cli.exe" info --vmindex all
```

Read each instance's `adb_host_ip` and `adb_port` from the output, then connect with the device-specific ADB client:

```powershell
& $ADB connect 127.0.0.1:16384
& $ADB connect 127.0.0.1:16416
& $ADB devices -l
```

The port numbers above are values observed in one session, not universal constants. Query MuMu's current inventory instead of hard-coding them. Always target the intended endpoint explicitly with `adb -s HOST:PORT`. MuMu's Copy Info option may duplicate Android properties across instances; do not use IMEI/model/device properties as unique instance identifiers.

### `adb root` prints nothing

An empty root-command response is inconclusive. Verify the selected endpoint immediately afterward:

```powershell
& $ADB -s 127.0.0.1:16384 root
& $ADB -s 127.0.0.1:16384 shell id
```

Root is confirmed only if the identity output reports `uid=0(root)`. Repeat separately for every instance. Do not infer that one instance's root state applies to another.

### `pidof com.roblox.client` returns no output

This means no PID was returned at that moment. Confirm Roblox is installed in that specific instance and open Roblox there, then retry the PID check against that instance's explicit ADB endpoint. An empty PID result alone does not prove ADB is broken. Do not run force-stop/launch isolation tests until Roblox is open in both instances and each has a confirmed PID.

### Multi-instance behavior

MuMu VM management commands and live ADB endpoint display are present, but the current `rejoiner setup` does not assign profiles to MuMu instances. `rejoiner start --all` is not multi-instance MuMu control.