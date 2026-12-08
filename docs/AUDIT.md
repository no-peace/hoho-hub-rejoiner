# Full audit

## v0.5.2 (second recheck)

| ID | Severity | File | Issue | Fix |
|----|----------|------|-------|-----|
| R1 | High | `RejoinEngine.kt` | Webhook JSON string could fail to compile (`"{"content"..."`) | Escaped as `"{\"content\":\"$safe\"}"` |
| R2 | Medium | `RejoinAccessibilityService.kt` | `findAccessibilityNodeInfosByText` often case-sensitive; "Reconnect" missed | Try lower/title/upper + tree scan ignore-case |
| R3 | Low | `monitor.py` | Cooldown end intentionally falls through to same-tick health check | Documented; kept on purpose |

Previous 0.5.1 fixes remain in place (REJOINING stuck, false stuck webhooks, fail decay, package match, logcat, APK keywords, no a11y sleep).

## Remaining known limits (not bugs)

- `am start` exit code 0 does not guarantee join success
- Disconnect UI owned by a non-Roblox system package may be missed by package filter
- Anti-AFK fixed coordinates if enabled
- No Gradle wrapper in repo (use Android Studio)
- Color-only adaptive icon

## Status

No further critical logic bugs found in Python core or APK sources on second pass after R1–R2 fixes.
