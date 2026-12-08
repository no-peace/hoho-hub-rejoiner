# Modes – pick what you need

Hoho Hub Rejoiner ships **two independent options**. Use one or both.

## 1) Termux / Python (lightweight)

Best for:

- Multiple accounts on emulators / cloud phones
- Lowest CPU
- Root *or* non-root

```bash
python main.py install
python main.py setup
python main.py start
```

Detection: process + activity stack + optional logcat (root).
Rejoin: deep-link (force-stop when root).

## 2) Accessibility APK (accurate UI)

Best for:

- Physical devices where dialogs appear (Reconnect / Retry)
- Non-root users who need button clicks
- Root users who still want UI-level recovery

Source: `android/` folder – build with Android Studio.

Detection: on-screen text via AccessibilityService.
Rejoin: click Reconnect if present, else deep-link (+ root force-stop if enabled).

## 3) Both

APK handles UI dialogs. Termux can still watch process death on other clones.
Do **not** run both against the same package with aggressive settings or they may double-rejoin — use cooldowns.

---

## Recommendation

| Setup | Suggested |
|-------|-----------|
| Multi-account emulator farm | Termux only |
| Single phone, non-root | APK |
| Rooted phone | Either; APK if you see dialogs that process checks miss |
| Cloud phone | Termux first; APK if the provider allows Accessibility |
