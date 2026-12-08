# Hoho Hub Rejoiner

Lightweight Roblox auto-rejoiner for the Hoho Hub community.

Works on physical Android, emulators, and cloud phones — **rooted or not**.

**Version 0.5.0** · Fully free

You choose the mode:

1. **Termux / Python** – light, multi-account friendly  
2. **Accessibility APK** – accurate UI detection + click Reconnect  
3. **Both** – if you need them

See [docs/MODES.md](docs/MODES.md).

---

## Termux mode (quick start)

Distribute only `main.py` if you want:

```bash
pkg update && pkg install python
pip install requests

python main.py install
python main.py setup
python main.py start
```

Commands: `install` · `setup` · `start` · `stop` · `status` · `test NAME` · `update` · `uninstall`

---

## Accessibility APK mode

Source lives in **`android/`**.

1. Open `android/` in Android Studio  
2. Build APK (`assembleDebug` / release)  
3. Install on device  
4. Enable **Hoho Rejoiner** under Accessibility  
5. Set package + Place ID / private link  
6. Battery → Unrestricted (recommended)

Details: [android/README.md](android/README.md)

---

## Features

**Termux**

- Dual root / non-root
- Place ID, private link, JobId
- Multi-package + enable/disable per entry
- Hysteresis, loading protection, fail backoff
- Discord webhooks (rate-limited)
- Bootstrap install + full uninstall

**APK**

- AccessibilityService limited to your package list
- Detects disconnect / error text on screen
- Clicks Reconnect / Retry when present
- Deep-link fallback
- Optional root force-stop
- Optional webhook

---

## Stability tips

1. Battery → Unrestricted (Termux and/or APK)
2. Android 14+: disable child process restrictions for Termux
3. `termux-wake-lock` when using Python mode
4. Root improves force-stop; non-root still works

---

## License

Free for Hoho Hub community use. See LICENSE.
