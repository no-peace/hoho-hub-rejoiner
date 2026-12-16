# Troubleshooting

## Start with diagnostics

```sh
rejoiner doctor
rejoiner config validate
rejoiner status
rejoiner logs --lines 200
rejoiner paths
```

On Windows, `rejoiner doctor` also checks MuMu inventory, ADB device state, account assignments, and Roblox package presence. A diagnostic report is written to the reports directory shown by `rejoiner paths`.

## Android / Termux

### Termux was not detected

Run the command inside the Termux application on Android. A desktop terminal or another Android shell is not a supported local runtime.

### Roblox package is not installed or cannot be queried

Check the package identifier in the profile. The common package is `com.roblox.client`, but alternate Roblox distributions may use another identifier. Run `rejoiner doctor` to inspect detected package IDs.

### Android accepts a launch request but Roblox does not open

An accepted Activity Manager request does not prove the app started or joined a server. Check that the package is installed and that the configured Place ID/link is valid. Use `rejoiner test TARGET` for one manual launch request.

### The monitor repeatedly requests launches

Process inspection can be restricted or vary by Android version. Rejoiner uses `pidof` with a strict `ps` fallback. The fallback checks only the process-name column and requires the exact primary package name; a secondary process such as `com.roblox.client:network` alone is not treated as the main Roblox process. If the process-list fallback itself fails, the monitor now reports the device as temporarily unavailable and backs off instead of treating the failed lookup as proof that Roblox is absent. If Termux can read `/proc/self/status` but cannot read `/proc/1/status`, the doctor warns that cross-process visibility may be restricted. When a process lookup returns no match under that condition, Rejoiner fails closed and backs off instead of treating the result as proof that Roblox stopped. This PID 1 probe is only a heuristic; it does not establish that every app process is visible. Likewise, package-manager errors are not treated as proof that Roblox is uninstalled. Inspect the doctor report and recent logs.

### Roblox shows a disconnect/kick screen while the app remains open

The Rust CLI detects process presence only. It cannot inspect the Roblox screen or identify every in-app disconnect overlay. The APK has a separate best-effort AccessibilityService, but it is not connected to the CLI monitor.

### Android stops monitoring in the background

Keep monitoring in the foreground where possible. Review battery optimization settings for Termux. A Termux wake lock may help, but Android/OEM process management can still stop the process.

## Windows / MuMuPlayer

### MuMu is not detected

Run `rejoiner mumu list`. If the CLI cannot be found, install MuMu Player or set `HOHO_MUMU_CLI` to the full path of `mumu-cli.exe`.

### An assigned account has no MuMu VM

Open **Manage Accounts**, choose the account, and use **Assign MuMu instance**. Alternatively:

```powershell
rejoiner mumu list
rejoiner target mumu "Account name" VM_INDEX
```

Each enabled account must have a unique device assignment for `rejoiner start --all`.

### ADB shows no connected device

Run `rejoiner mumu endpoints` and `rejoiner adb list`. The assigned VM may be stopped, Android may still be booting, or ADB may not yet be ready. Rejoiner refreshes MuMu inventory and reconnects after recoverable transport failures. Do not manually substitute a remembered port; use the endpoint reported by the current inventory.

For a non-MuMu ADB device, connect the endpoint supplied by that device/provider:

```powershell
rejoiner adb connect HOST:PORT
rejoiner adb list
rejoiner target device "Profile name" SERIAL
```

### The monitor reports device unavailable

This indicates the selected device/backend could not be queried reliably. It is not treated as proof that Roblox exited. Check MuMu player/Android state, ADB authorization, and the current endpoint. The monitor applies a bounded cooldown and retries device recovery.

### Roblox is running but the game is not joined

Process presence does not confirm the Roblox server session. Verify the Roblox UI manually. The CLI cannot guarantee that an accepted launch intent joins the requested experience.

### Two MuMu instances affect the same Roblox account

Do not launch the same Roblox account in multiple instances as an isolation test. Roblox may invalidate or disconnect one session. Use separate accounts for multi-instance validation and remember that separate VM assignment does not guarantee independence from Roblox enforcement.

### MuMu instance starts but Roblox does not

Check that Android boot completed, ADB is authorized, Roblox is installed in that specific VM, and the correct account is signed in. A MuMu command being accepted is not proof that Android or Roblox is ready.

## Credential vault

### Credential status says no saved entry

Use `rejoiner credentials set "Account name"` in the Windows build. The account name must match a configured Rejoiner account. Password input is hidden.

### Credentials are saved but Roblox is still logged out

This is expected in the current implementation. The credential retrieval function is not connected to automatic login. Rejoiner does not type passwords or automate CAPTCHA/2FA. Sign in manually or use official Roblox Quick Login.

### Remove stored credentials

```powershell
rejoiner credentials remove "Account name"
```

The entry is stored in the current Windows user's Credential Manager, not in `config.json`.

## Discord notifications

Check that the webhook URL is valid and has not been revoked. Network errors, Discord rate limits, duplicate suppression, and minimum send intervals can defer or suppress a notification. Monitoring continues if webhook delivery fails. Never paste the webhook URL into a public issue.

## Safe data handling

Do not upload your full configuration file. It may contain private server links, access codes, Job IDs, and webhook credentials. Inspect logs and doctor reports before sharing them. Never share Roblox passwords, cookies, session tokens, recovery codes, or 2FA codes.

See [storage locations](STORAGE.md), [security boundaries](SECURITY.md), and [device testing record](DEVICE-TESTING-AND-MUMU-ADB.md).
