# Full audit – v0.5.1

Recheck of every source file. Bugs found and fixed in this release.

## Critical / High

| ID | File | Bug | Fix |
|----|------|-----|-----|
| H1 | `core/monitor.py` | State stuck on `REJOINING` when concurrent limit blocked rejoin — never tried again | On concurrent limit / blocked rejoin, set short `COOLDOWN` instead of leaving `REJOINING` |
| H2 | `core/monitor.py` | Loading window expiry always fired "stuck" webhook even if game was fine | After loading timeout, run health check; only notify stuck if still unhealthy |
| H3 | `core/monitor.py` | `consecutive_fails` never recovered after max-fail long cooldown — permanent long backoff loop | After cooldown ends, decay `consecutive_fails` so retries can proceed |
| H4 | `android/.../RejoinAccessibilityService.kt` | BAD_TEXT included `try again`, `reconnect`, `idle` → huge false positives | Tight disconnect/error-only keyword set |
| H5 | `android/.../RejoinAccessibilityService.kt` | CLICK_LABELS included `ok`, `play`, `join`, `confirm` → random dialog clicks | Only `reconnect`, `retry`, `try again` |
| H6 | `android/.../RejoinEngine.kt` | `Thread.sleep(800)` on caller thread (can be a11y/main) → jank/ANR risk | Removed sleep; force-stop then launch immediately |

## Medium

| ID | File | Bug | Fix |
|----|------|-----|-----|
| M1 | `core/utils.py` | `package in ps` substring false positive | Match whole token / word boundary |
| M2 | `core/detector.py` | Stale logcat lines could mark healthy visible process as dead | Logcat only used when process is **not** clearly visible |
| M3 | `core/monitor.py` | `test` command could hit max-fail path immediately | `force_rejoin_once` resets fail counters |
| M4 | `android/.../RejoinEngine.kt` | Webhook JSON only escaped quotes | Escape backslash, quotes, newlines |

## Low / notes (not all code-changed)

| ID | File | Note |
|----|------|------|
| L1 | `core/antiafk.py` | Fixed pixel tap (500,900) is resolution-blind; only runs if user enables anti_afk |
| L2 | `android/` | No Gradle wrapper committed — build via Android Studio recommended |
| L3 | `android/` icons | Color adaptive icon only; Studio may want real mipmaps |
| L4 | `AccessibilityService` + `startForeground` | Wrapped in try/catch; some OEMs are strict — service still works without FGS |
| L5 | `core/utils.py` root `su -c` join | Launch path does not use root shell for URLs (safe) |

## Files reviewed clean after fixes

- `core/config.py`, `core/capability.py`, `core/scanner.py`, `core/updater.py`, `core/webhook.py`
- `core/__init__.py`, `main.py` (logic OK)
- `ConfigStore.kt`, `RootHelper.kt`, `MainActivity.kt` (logic OK)
- Manifest / a11y config XML structure OK
