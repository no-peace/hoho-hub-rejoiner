# Hoho Hub Rejoiner

Lightweight dual-mode (root + non-root) Roblox auto-rejoiner built for the **Hoho Hub** community.

Designed for multi-account farming on cloud phones, emulators, and physical Android devices.

**Current version: 0.2.0**

---

## Features

- Dual root / non-root support
- Place ID, Private Server link, and JobId targets
- Multi-package (clones, Delta-style apps, etc.)
- Multi-signal detection (process + activity/window + optional logcat)
- Hysteresis + protected Loading state → far fewer false rejoins
- Floating / freeform window aware
- Clean start / stop (PID file + signals)
- Concurrent rejoin limit + smart cooldowns
- Discord webhook notifications
- GitHub update checker (asks before updating)
- Interactive first-run setup wizard
- Very low CPU / RAM usage

---

## Requirements

- Termux (F-Droid version recommended)
- Python 3
- Android 8+

---

## Install

```bash
pkg update && pkg install python git
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
pip install -r requirements.txt
```

---

## Usage

```bash
python main.py setup     # first-run wizard (detects packages, creates config)
# edit config.json if needed

python main.py start     # start the monitor
python main.py stop      # clean stop
python main.py status
python main.py update    # check GitHub for new version
```

---

## Config

Copy or let the setup wizard create `config.json`.

Important global keys:

| Key | Default | Meaning |
|-----|---------|--------|
| `strictness` | balanced | conservative / balanced / aggressive |
| `loading_timeout_sec` | 90 | Protected time after a rejoin |
| `rejoin_cooldown_sec` | 12 | Base cooldown after failed rejoin |
| `max_concurrent_rejoins` | 3 | How many packages can rejoin at once |
| `webhook_url` | "" | Discord webhook |
| `check_update_on_start` | true | Check GitHub on launch |

Each package needs at least one of: `place_id`, `private_link`, or `job_id`.

---

## Stability Tips (very important)

1. Termux → App info → Battery → **Unrestricted**
2. Developer options → **Disable child process restrictions** (Android 14+)
3. Run `termux-wake-lock`
4. Root is strongly recommended for best results (force-stop + cleaner detection)

---

## How detection works

- Process must be alive
- Activity / window stack is checked (floating windows count as healthy)
- Optional logcat keywords (root only) for crash / 277 / 279 etc.
- Multiple consecutive bad checks required before a rejoin (hysteresis)
- After launching, the package enters a protected Loading state

This design specifically reduces the false-detection problems of earlier scripts.

---

## License

TBD by Hoho Hub owner.

---

Made for Hoho Hub
