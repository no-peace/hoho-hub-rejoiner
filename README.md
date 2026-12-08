# Hoho Hub Rejoiner

Lightweight dual-mode (root + non-root) Roblox auto-rejoiner for the **Hoho Hub** community.

Works on physical Android, emulators, and cloud phones (rooted or not).

**Version: 0.3.0** · Fully free

---

## Features

- Dual root / non-root (one tool)
- Place ID, Private Server link, JobId
- Multi-package (clones, Delta-style, etc.)
- Multi-signal detection + hysteresis (fewer false rejoins)
- Protected Loading state
- Floating / freeform window friendly
- Clean start / stop + full uninstall
- Rich Discord webhooks (start, stop, rejoin, stuck, periodic summary)
- Bootstrapper: distribute only `main.py` — it downloads the rest
- Low CPU / adaptive polling

---

## Quick start (recommended)

Give users **only** `main.py`.

```bash
pkg update && pkg install python
pip install requests

# put main.py somewhere, then:
python main.py install    # downloads core modules from GitHub
python main.py setup      # wizard
python main.py start
```

Or clone the full repo:

```bash
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
pip install -r requirements.txt
python main.py setup
python main.py start
```

---

## Commands

| Command | Description |
|---------|-------------|
| `install` | Download / refresh all modules from GitHub |
| `setup` | First-run wizard |
| `start` | Start the monitor |
| `stop` | Clean stop |
| `status` | Running or not |
| `update` | Check version + optional re-download |
| `uninstall` | Remove **all** files (optional delete main.py too) |

---

## Stability tips

1. Termux → Battery → **Unrestricted** (strongly recommended — tool only warns)
2. Developer options → Disable child process restrictions (Android 14+)
3. `termux-wake-lock`

Root is recommended for best force-stop behaviour, but non-root still works.

---

## Webhooks

Set `webhook_url` in config (or during setup). Events sent:

- Monitor started / stopped
- Rejoin success / failed
- Possible stuck / loading timeout
- Periodic status summary (default every 30 min, configurable via `webhook_summary_sec`)

---

## License

Free for Hoho Hub community use. See LICENSE.
