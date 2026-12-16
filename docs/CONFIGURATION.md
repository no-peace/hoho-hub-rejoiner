# Configuration

## Location and privacy

The active JSON configuration is stored at:

- Android / Termux: `$HOME/.config/hoho-rejoiner/config.json`
- Windows: `%APPDATA%\hoho-rejoiner\config.json`

Run `rejoiner paths` to print the exact resolved locations. XDG environment variables can override default roots; see [STORAGE.md](STORAGE.md).

The configuration is user data and may contain private-server links, access codes, Job IDs, and a Discord webhook URL. Do not commit it, upload it, or paste it into public issues.

## Configuration model

The configuration has a schema version and contains global monitor settings plus named target/profile entries. A target describes a Roblox package and destination. Multiple profiles may refer to the same package on Android, but they cannot be monitored simultaneously on one device because process presence cannot distinguish which destination is active.

Common target fields include:
- Name and enabled state.
- Android package identifier.
- Destination details: Place ID, private link, access code, and optional Job ID.
- Windows device selection: optional MuMu VM index/auto-start or explicit ADB serial.

Global settings include polling intervals, detection strictness, launch verification timeout, recovery cooldown, maximum backoff, failure limit, backoff multiplier, and optional Discord webhook URL.

See [config.example.json](../config.example.json) for the current schema example.

## Manage profiles

```sh
rejoiner setup
rejoiner target list
rejoiner target add
rejoiner target enable "Profile name"
rejoiner target disable "Profile name"
rejoiner target remove "Profile name"
rejoiner config validate
```

The setup flow supports public Place IDs/game URLs, private/share links, and private-server access-code profiles. Private values should be entered only into the prompts intended for them.

## Windows device assignment

Windows profiles use one device assignment:

- MuMu VM: `rejoiner target mumu "Account name" VM_INDEX`
- Clear MuMu assignment: `rejoiner target mumu "Account name"`
- Explicit ADB serial: `rejoiner target device "Profile name" SERIAL`
- Clear ADB serial: `rejoiner target device "Profile name"`

The interactive **Manage Accounts** menu also offers **Assign MuMu instance** and displays detected VM/player/Android/ADB status. A MuMu VM cannot be assigned to more than one account. Assigning a MuMu VM clears the explicit ADB serial; assigning an ADB serial clears the MuMu VM assignment.

When Windows starts monitoring, existing assignments are reserved first. Enabled accounts without an assignment or explicit serial are assigned available MuMu VMs in sorted VM-index order. Each enabled account must use a distinct VM/device for `rejoiner start --all`.

MuMu endpoints are resolved from the current inventory. Do not put ADB port formulas or remembered ports into configuration.

## Credential vault is separate

Windows-only commands can store optional Roblox username/password entries in the current Windows user's Credential Manager:

```powershell
rejoiner credentials set "Account name"
rejoiner credentials status "Account name"
rejoiner credentials remove "Account name"
```

These values are not part of the JSON schema. Credential retrieval is not integrated into login recovery, and saved credentials do not automatically sign Roblox in. See [STORAGE.md](STORAGE.md) and [SECURITY.md](SECURITY.md).

## Existing configuration import

If the active configuration is missing, Rejoiner checks supported previous configuration locations under the Termux home directory. It maps supported account and game settings into the current schema, validates the result, and writes it atomically. The source file is left unchanged.

For a custom source file, set `HOHO_REJOINER_IMPORT_CONFIG=/absolute/path/to/config.json` before running a command that loads configuration.

Unsupported fields are not carried forward. Private values are not printed as part of import progress.

## Discord notifications

The webhook URL must use HTTPS and a supported Discord webhook host/path. Notifications are best-effort and do not stop monitoring when delivery fails. Requests use bounded timeouts, disable redirects, limit message size, suppress duplicate events, and handle a bounded number of rate-limit/transient retries.

Treat the webhook URL as a secret. Do not put it in screenshots, logs, public issues, or documentation examples.
