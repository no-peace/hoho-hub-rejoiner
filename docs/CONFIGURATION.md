# Configuration

## File Location

Run `rejoiner paths` to print exact resolved locations. Defaults:

- **Android / Termux:** `$HOME/.config/hoho-rejoiner/config.json`
- **Windows:** `%APPDATA%\hoho-rejoiner\config.json`

`config.json` may contain private-server links, access codes, Job IDs, and a Discord webhook URL. Keep it private and never commit or share it.

## Schema Overview

See [config.example.json](../config.example.json) for a valid starter file.

### `global` fields

| Field | Balanced Default | Range / Values | Purpose |
| :--- | :--- | :--- | :--- |
| `strictness` | `"balanced"` | `fast`, `aggressive`, `balanced`, `conservative` | Controls process absence hysteresis |
| `healthy_poll_seconds` | `1.5` | `0.2–3600.0` | Process check interval while Roblox is running |
| `suspect_poll_seconds` | `0.6` | `0.2–3600.0` | Faster recheck interval when Roblox appears absent |
| `loading_timeout_seconds` | `90` | `5–3600` | Wait window for a launched Roblox session to settle |
| `recovery_cooldown_seconds` | `12` | `1–86400` | Minimum wait between recovery launches |
| `ocr_probe_interval_seconds` | `12` | `3–300` | Interval between local OCR disconnect-screen scans |
| `disconnect_confirmations` | `2` | `1–5` | Consecutive OCR matches required before rejoining (`1` = fastest) |
| `launch_stagger_seconds` | `15` | `0–300` | Stagger delay between `--all` cold launches (releases early once `Replicator created` fires) |
| `ocr_engine` | `"auto"` | `auto`, `windows`, `tesseract`, `off` | OCR backend (`auto` uses Windows OCR with Tesseract fallback; `off` is crash-only) |
| `ocr_region` | `"full"` | `full`, `center` | `center` crops to the middle 70% × 60% modal area, ignoring corner chat and side HUDs |
| `max_backoff_seconds` | `3600` | `30–86400` | Upper cap on exponential retry backoff |
| `max_consecutive_failures` | `5` | `1–100` | Consecutive failures before recovery pauses |
| `backoff_multiplier` | `1.6` | `1.0–10.0` | Multiplier applied after consecutive failures |
| `webhook_url` | `""` | Discord HTTPS webhook URL | Optional notifications |

### Speed Presets

Apply a preset anytime without editing JSON manually:

```sh
rejoiner config speed fast          # 0.8s/0.3s poll, 6s OCR, 1 confirmation, 5s cooldown, 45s timeout
rejoiner config speed balanced      # default
rejoiner config speed conservative  # 3.0s/1.0s poll, 20s OCR, 2 confirmations, 20s cooldown, 120s timeout
```

You can also override individual values with flags (for example `rejoiner config speed fast --ocr-interval 8`) or use **Settings → Speed** in the interactive `rejoiner` menu.

### OCR Engine, Modal Center-Crop & Windows Fallback

```sh
rejoiner config ocr --engine auto --region center   # Recommended to ignore corner chat/HUD
rejoiner config ocr --engine off                    # Crash-only mode (lowest CPU/RAM)
rejoiner config ocr --install-fallback              # Windows only: installs Tesseract via winget
```

You can also change OCR engine, toggle **Full vs. Center modal-only** crop, or run the one-click Windows Tesseract fallback installer under **Settings → OCR engine & scan region** in the interactive `rejoiner` menu.

### `accounts` (targets) fields

Each saved account/profile specifies:
- `name` — unique friendly name.
- `package` — Android package ID (standard Roblox: `com.roblox.client`).
- `enabled` — whether included in `rejoiner start --all`.
- Destination (choose one):
  - `place_id` — numeric Place ID (public `/games/<id>/...` URLs entered in setup are normalized to Place ID).
  - `private_link` — HTTPS Roblox share/private-server URL or `roblox://experiences/start?...` URI.
  - `place_id` + `access_code` (+ optional `job_id`) — private-server credentials.
- Device assignment (optional, mutually exclusive):
  - `mumu_vm_index` + `mumu_auto_start` — Windows MuMuPlayer VM assignment.
  - `ldplayer_instance` + `ldplayer_auto_start` — Windows LDPlayer VM assignment.
  - `adb_serial` — explicit ADB / Wireless Debugging endpoint (e.g. `192.168.1.5:41234`).

## Managing Profiles & Devices

```sh
rejoiner setup
rejoiner target list
rejoiner target add
rejoiner target enable "Profile name"
rejoiner target disable "Profile name"
rejoiner target remove "Profile name"
rejoiner config show
rejoiner config validate
```

Device assignment commands:

```sh
# Windows MuMu VM assignment (omit VM_INDEX to clear)
rejoiner target mumu "Account 1" 0

# Windows LDPlayer VM assignment (pass 'clear' or omit VM_INDEX to clear)
rejoiner target ldplayer "Account 1" 0

# Explicit ADB / Android Wireless Debugging assignment (omit SERIAL to clear)
rejoiner target device "Main Phone" 192.168.1.5:41234
```

- Each enabled account in `rejoiner start --all` must map to a distinct `(VM/device, package)` pair (Windows) or a distinct `(adb_serial, package)` pair (Android/Termux — allowing multiple distinct cloned packages on the same VM/device, or the same package across separate VMs/devices).
- Assigning a MuMu VM, LDPlayer VM, or `adb_serial` automatically clears the other device bindings on that account.
- A rolling safety cap stops monitoring for a target if it triggers more than 5 automatic recoveries within 15 minutes (or 3 kicks within 10 minutes, or any explicit experience ban).
- `config show`, `target list`, and the interactive picker automatically redact private-server links, access codes, Job IDs, and webhook URLs.

## Legacy Config Import

If no `config.json` exists yet, Rejoiner checks legacy Python config locations under Termux home (or the path in `HOHO_REJOINER_IMPORT_CONFIG`), imports compatible accounts/games, validates, and saves atomically without modifying the original file.

## Discord Webhooks

Only `https://discord.com/api/webhooks/...`, `https://canary.discord.com/api/webhooks/...`, `https://ptb.discord.com/api/webhooks/...`, and `https://discordapp.com/api/webhooks/...` URLs are accepted. Delivery is best-effort with bounded timeouts, no redirects, `allowed_mentions.parse=[]`, duplicate suppression, and rate-limit retries.
