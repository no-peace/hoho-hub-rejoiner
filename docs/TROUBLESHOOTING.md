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
