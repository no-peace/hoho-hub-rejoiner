# Changelog

## 0.5.1

- Full audit (see docs/AUDIT.md)
- Fix REJOINING stuck when concurrent limit hit
- Fix false "stuck" webhooks after successful load
- Decay consecutive_fails after cooldown
- Safer package process matching
- Logcat no longer overrides visible healthy process
- APK: tighter bad-text + click labels (fewer false clicks)
- APK: remove sleep on accessibility/UI thread
- Safer root command quoting

## 0.5.0

- Separate Accessibility APK option (`android/`)
- docs/MODES.md
- Removed usage counter

## 0.4.0

- Config validation, webhook rate-limit, status file
- Per-package enabled, test command, fail backoff

## 0.3.0

- Bootstrapper main.py, rich webhooks
