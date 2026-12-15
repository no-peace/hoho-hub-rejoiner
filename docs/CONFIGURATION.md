# Configuration

## Location and privacy

The active configuration is stored at:

- Termux: `$HOME/.config/hoho-rejoiner/config.json`
- Windows: `%APPDATA%\\hoho-rejoiner\\config.json` by default

Use `rejoiner paths` to print the exact active paths.

Use `rejoiner config show` to inspect settings with private values redacted, and `rejoiner config validate` to validate the complete file.

The configuration may contain private-server access codes, private links, and a Discord webhook URL. Do not share it or commit it to a public repository. The application creates owner-only configuration directories and files on Unix-like systems.

## Game profiles

Each saved game profile contains:

| Field | Meaning |
|---|---|
| `name` | Unique friendly profile label shown in the start menu |
| `package` | Installed Android package identifier |
| `enabled` | Whether monitoring includes this target |
| `place_id` | Numeric Roblox Place ID; used for public games or with private-server credentials |
| `access_code` | Optional private-server access code |
| `job_id` | Optional specific server instance ID |
| `private_link` | Supported Roblox HTTPS share/private-server link or supported Roblox URI; treated as a private/share destination and never printed in the menu |\n| `adb_serial` | Optional exact ADB serial used by the experimental host monitor; omitted or `null` means local Termux mode |

Use one destination per profile: a public Place ID, a Place ID with private-server access code/optional Job ID, or a private/share link. Multiple profiles may use the same Android package; profile names must remain unique. The validator rejects conflicting destinations.

The setup wizard also accepts public Roblox game URLs (`/games/<place-id>/...`) and extracts the numeric Place ID. A private/share URL is stored as a private value. The start menu displays the profile name and destination type, not the private URL or access code.

Manage profiles without replacing the full file:

```sh
rejoiner target list
rejoiner target add
rejoiner target enable "Roblox Main"
rejoiner target disable "Roblox Main"
rejoiner target remove "Roblox Main"
```

Adding a profile uses the same guided destination choices as first-time setup and hidden prompts for private values. See [profile menu and setup behavior](PROFILE-MENU-AND-SETUP.md) for selection rules and the `--all` limitation. Removing a target requires typing `REMOVE` to confirm. Names and package identifiers are matched case-insensitively.

## Global settings

| Setting | Purpose |
|---|---|
| `strictness` | Number of consecutive absent-process checks required before recovery |
| `healthy_poll_seconds` | Poll interval while targets are healthy |
| `suspect_poll_seconds` | Poll interval while a target is suspected absent |
| `loading_timeout_seconds` | Time allowed for a requested process launch to appear |
| `recovery_cooldown_seconds` | Initial cooldown between failed recovery attempts |
| `max_backoff_seconds` | Upper bound for exponential retry backoff |
| `max_consecutive_failures` | Failure count at which recovery pauses |
| `backoff_multiplier` | Exponential backoff multiplier |
| `webhook_url` | Optional Discord webhook endpoint |

Strictness values:
- `aggressive`: two absent checks.
- `balanced`: three absent checks.
- `conservative`: four absent checks.

Polling and retry values are validated against safe numeric bounds. See [config.example.json](../config.example.json) for a complete file.

## Existing configuration import

If the new configuration file is missing, Rejoiner checks supported previous checkout locations under the Termux home directory. It maps supported target and global settings into the current schema and writes the new configuration atomically. The source file is left unchanged.

For a custom source file, set `HOHO_REJOINER_IMPORT_CONFIG=/absolute/path/to/config.json` before running `rejoiner setup`, `rejoiner status`, or another command that loads configuration.

The import validates the converted result before saving it. Unsupported fields are not carried forward. Private values are not printed during import.

## Discord notifications

The webhook URL must use HTTPS and a supported Discord webhook host/path. Notifications are best-effort and do not stop monitoring when delivery fails. The client disables redirects, applies request timeouts, limits message sizes, suppresses duplicate events, and handles a bounded number of rate-limit/transient retries.

The webhook URL is never included in operational logs or diagnostic reports.

## Windows ADB device selection

A profile may now contain an optional `adb_serial` field. Set or clear it without editing JSON:

```powershell
rejoiner adb list
rejoiner target device "Profile name" SERIAL
rejoiner target device "Profile name"
```

The selected serial is validated and checked with `adb -s SERIAL get-state` before monitoring. The serial can identify a MuMu endpoint, a physical Android device, or a cloud phone. The current schema stores only the serial; it does not map a profile to a MuMu VM index or guarantee that a serial remains stable after an emulator restart.

MuMu inventory discovery is available through `rejoiner mumu endpoints`, but automatic VM assignment, auto-start, and multi-instance orchestration remain planned. The Windows ADB source implementation is experimental and still requires local Cargo checks and device testing.