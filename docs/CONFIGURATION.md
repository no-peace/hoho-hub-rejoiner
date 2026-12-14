# Configuration

## Location and privacy

The active configuration is stored at:

```
$HOME/.config/hoho-rejoiner/config.json
```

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
| `private_link` | Supported Roblox HTTPS share/private-server link or supported Roblox URI; treated as a private/share destination and never printed in the menu |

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

## MuMu multi-instance controller configuration (planned)

The existing JSON configuration is for the Android/Termux monitor. Its game profiles describe Roblox destinations and Android package identifiers; they do not identify Windows MuMu instances. Do not add MuMu ADB ports, Windows executable paths, or per-instance controller settings to the Termux configuration until a host-side controller and separate configuration schema are implemented.

The planned Windows-side setup must discover instances through MuMu's management CLI, display each discovered VM index/name/current ADB endpoint, let the user explicitly assign a game profile to an instance, and verify the selected endpoint before saving. ADB ports must be refreshed from MuMu rather than treated as permanent constants. The controller must not identify a cloned instance by IMEI or copied Android properties.

This setup flow is **not implemented**. The current `rejoiner setup` only configures game profiles for the Termux runtime.