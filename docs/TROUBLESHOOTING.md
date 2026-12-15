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

The Termux CLI currently detects process presence only. It cannot inspect the Roblox accessibility tree or determine that a visible disconnect/kick overlay is present. Screen-level recovery requires a separately integrated and device-verified Android AccessibilityService bridge.

### Discord notifications do not arrive

Check that the webhook URL is valid and has not been revoked. Network failures, Discord rate limits, duplicate suppression, and the minimum send interval can defer or suppress a notification. Monitoring continues even if webhook delivery fails. Never paste the webhook URL into a public issue.

### The monitor does not stop from another session

Run `rejoiner stop` from the second Termux session. If the control socket is stale, close the original monitor session with Ctrl+C, wait for it to exit, and retry. Do not delete a live socket while the monitor is active.

### Android stops monitoring in the background

Keep the monitor in the foreground when possible. Review the device's battery optimization settings for Termux. A Termux wake lock may help, but Android/OEM process management can still stop the process.

## Safe data handling

Do not upload your full configuration file or share private server links/access codes. When reporting an issue, include the relevant log lines and the diagnostic report only after checking that no personal information is present.

## MuMu Player / ADB troubleshooting (development testing)

The current Termux CLI does not control Windows-hosted MuMu instances through ADB. The manual ADB tests were performed from Windows PowerShell using MuMu's device-specific ADB executable. The exact path can vary by MuMu installation; the tested path and commands are recorded in [Device Testing Record and MuMu ADB Integration](DEVICE-TESTING-AND-MUMU-ADB.md).

### ADB shows no connected emulator

Make sure the MuMu instance is actually running and fully booted, then run `adb devices` using the ADB executable belonging to that MuMu installation. An earlier empty process result in this investigation was caused by testing while the emulator instance was powered off; it was not evidence that MuMu hides Roblox processes.

### ADB shell is not root

A newly started/restarted instance was observed to begin with the Android `shell` identity. MuMu's `adb root` then restarted adbd as root, and a subsequent `adb shell id` confirmed `uid=0(root)`. Root status must be checked per instance and after restarts. Do not assume it persists.

### Termux asks for root authorization

Termux `su`/`sudo` authorization and Windows-host ADB root are different privilege paths. The current investigation did not confirm that Termux itself received root. Root is optional for the existing CLI; do not grant it merely to run normal Rejoiner commands.

### Roblox process is missing

Check that the intended MuMu instance is running, Roblox is installed and open in that instance, and the ADB command targets the correct serial. Use `adb -s SERIAL shell pidof com.roblox.client`. Never omit the serial when managing multiple instances, because an unscoped command may target an unintended device.

### Multi-instance behavior

MuMu VM listing/start/stop and live endpoint display are available, but multi-instance Roblox monitoring and profile-to-VM assignment are not implemented. Do not assume that `rejoiner start --all` means multiple MuMu instances; it concerns profiles in one runtime. Follow the staged isolation tests in the device-testing document before relying on multi-instance control.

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