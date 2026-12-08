# Hoho Hub Rejoiner

Lightweight dual-mode (root + non-root) Roblox auto-rejoiner for the Hoho Hub community.

Works on physical Android, emulators, and cloud phones — rooted or not.

**Version 0.4.0** · Fully free

---

## Features

- One tool for root and non-root
- Place ID, private server link, JobId
- Multi-package (clones, Delta-style, etc.)
- Per-package enable / disable
- Multi-signal detection + hysteresis (fewer false rejoins)
- Protected loading window + fail backoff
- Floating / freeform window friendly
- Clean start / stop / full uninstall
- Rich Discord webhooks (start, stop, rejoin, stuck, periodic summary)
- Rate-limited webhooks (less spam)
- Bootstrapper: distribute only `main.py`
- Low CPU adaptive polling
- Optional anonymous usage ping (off by default)

---

## Quick start

Give users **only** `main.py`.

```bash
pkg update && pkg install python
pip install requests

python main.py install
python main.py setup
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
| `status` | Running or not + last snapshot |
| `test NAME` | Force one rejoin for a package |
| `update` | Check version + optional re-download |
| `uninstall` | Remove all files (optional delete main.py) |

---

## Config notes

- Set `"enabled": false` on a package to keep it in config without monitoring it.
- `max_consecutive_fails` + `fail_backoff_multiplier` control long cooldown after repeated failures.
- `webhook_summary_sec` (default 1800) = periodic Discord summary interval.
- `webhook_min_interval_sec` spaces out webhook posts.

---

## Stability tips

1. Termux → Battery → **Unrestricted** (strongly recommended)
2. Developer options → Disable child process restrictions (Android 14+)
3. `termux-wake-lock`
4. Root is better for force-stop; non-root still works via deep-link relaunch

---

## Webhooks

Set `webhook_url` in config (or during setup). Events:

- Monitor started / stopped
- Rejoin success / failed
- Possible stuck / loading timeout
- Periodic status summary

---

## Usage count (optional)

There is no automatic user tracking.

If you want approximate counts later:

1. GitHub repo Insights → Traffic (clones / unique cloners)
2. Or set in config:

```json
"usage_ping": true,
"usage_ping_url": "https://your-own-counter-endpoint"
```

Ping is off by default and sends only `{event, version, ts}` when enabled.

---

## License

Free for Hoho Hub community use. See LICENSE.
