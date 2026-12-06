# Hoho Hub Rejoiner

Lightweight dual-mode (root + non-root) Roblox auto-rejoiner made for the **Hoho Hub** community.

Designed for multi-account farming on:
- Cloud phones
- Emulators
- Physical Android devices (rooted or non-rooted)

**Key goals**
- Extremely low CPU / RAM usage
- Works with floating / freeform windows
- Clean start / stop (no more impossible-to-stop scripts)
- Multi-signal detection to reduce false positives
- GitHub auto-update (asks before updating)
- Good first-run wizard + clean console dashboard

## Status

Early development (v0.1.0). Core architecture is defined. Implementation in progress.

## Features (planned / in progress)

- Dual root / non-root support
- Place ID, Private Server, and JobId targets
- Multi-package support (clones, Delta, etc.)
- Protected Loading state + hysteresis (anti false detection)
- Floating / freeform window awareness
- Discord webhook notifications
- Clean PID + signal handling
- GitHub update checker

## Requirements

- Termux (F-Droid version recommended)
- Python 3
- Android 8+

## Quick Start (coming soon)

```bash
pkg update && pkg install python git
pip install -r requirements.txt
python main.py
```

## License

TBD (will be decided by Hoho Hub owner)

---
Made for Hoho Hub
