# Hoho Hub Rejoiner – Accessibility APK

Separate Android app with **AccessibilityService** for more accurate disconnect / crash detection and auto-rejoin.

Users choose:

| Mode | What to use |
|------|-------------|
| Termux only | `main.py` (lightweight, multi-account friendly) |
| APK only | This app (UI detection + click Reconnect) |
| Both | APK for accurate UI clicks + Termux optional |

Works **rooted and non-rooted**.

---

## What the APK does

1. AccessibilityService watches configured Roblox / clone packages only (not the whole phone).
2. Reads on-screen text for disconnect / error / crash dialogs.
3. If a **Reconnect / Retry / Play** button is found → clicks it.
4. If the process is gone or stuck → force-stop (root) or soft path (non-root) + deep-link rejoin.
5. Cooldown + hysteresis to avoid spam rejoins.
6. Optional Discord webhook.
7. Persistent notification so the service stays alive longer.

---

## Build (Android Studio)

1. Open the `android/` folder in Android Studio (Giraffe+ / recent).
2. Let Gradle sync.
3. Build → Build Bundle(s) / APK(s) → Build APK(s).
4. Install the debug or release APK on the device / emulator / cloud phone.

Minimum SDK: 24 · Target SDK: 34

```bash
cd android
./gradlew assembleDebug
# APK: app/build/outputs/apk/debug/app-debug.apk
```

---

## First run on device

1. Install APK.
2. Open **Hoho Rejoiner**.
3. Add packages + Place ID / private link.
4. Tap **Enable Accessibility** → system settings → turn on **Hoho Rejoiner**.
5. (Recommended) Battery → Unrestricted for the app.
6. Tap **Start monitoring**.

Root is auto-detected. If present, force-stop is used before relaunch.

---

## Accuracy notes

- Best signal: on-screen text + clickable nodes (Accessibility).
- Package filter keeps CPU low (only listed packages).
- Prefer `TYPE_WINDOW_STATE_CHANGED` + limited content checks (not every scroll event).
- After a successful click or deep-link, a loading cooldown prevents immediate re-trigger.

---

## Privacy

- Screen content is processed **on-device only**.
- Nothing is uploaded except optional webhook messages you configure.
- Service is limited to packages you list in the app.
