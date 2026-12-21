# Python remediation status — 0.6.0 branch

Merged branch: improve/python-core-hardening → main  
Baseline: main at 0e3d946  
This table reports code merged to main, not verified Android runtime behavior.

| Area | Files | Change | Status |
|---|---|---|---|
| Config validation | core/config.py | Strict types/ranges, package IDs, duplicate checks, URL validation, no input mutation | Merged |
| Config persistence | core/config.py | Same-directory temp file, fsync, replace, restrictive permissions | Merged |
| Root/non-root commands | core/utils.py | Argument-list execution, shlex quoting at su boundary, timeout/error handling | Merged |
| Process detection | core/detector.py | Process-only result with explicit session/UI limitation | Merged; UI detection unavailable |
| Recovery scheduler | core/monitor.py | Sequential state machine, hysteresis, loading wait, capped exponential backoff | Merged; device testing pending |
| Recovery metrics | core/monitor.py, core/webhook.py, main.py | Accepted launch requests are not labelled verified rejoins | Merged |
| Status persistence | core/monitor.py | Atomic status JSON replacement | Merged |
| PID lifecycle | main.py | flock single-instance lock, atomic PID write, process identity checks, stop wait | Merged; Termux testing pending |
| Installer | main.py | Resolve immutable commit, stage all files, bound download size, rollback on replacement error, update bootstrapper | Hardened; not crash-atomic or signed |
| Update flow | core/updater.py, main.py | Semantic version ordering and one confirmation | Merged |
| Deep links | core/utils.py, core/config.py | Validated URLs and URL-encoded query parameters; documented direct-app format | Merged; Roblox compatibility must be tested |
| Webhooks | core/webhook.py | Discord URL validation, Retry-After, transient retries, bounded dedupe, mention suppression, diagnostics | Merged; no durable queue |
| Anti-AFK | core/antiafk.py, core/monitor.py | Foreground package and display checks; success-only timer update | Merged; still opt-in and UI-risky |
| Package scanner | core/scanner.py | Removed generic executor-name false positives | Merged |
| Regression tests | tests/ | unittest coverage for config, monitor, updater, webhooks, scanner, subprocess/link helpers | Added; regression matrix passed during remediation before CI was removed at user request |
| CI | .github/workflows/python.yml | Automated GitHub Actions workflow | Removed at user request; do not run CI |
| Documentation | README.md, docs/* | Capability boundaries, install behavior, modes, audit and remediation | Merged |

## Known remaining Python limitations

1. Python mode cannot read Roblox's rendered disconnect/reconnect UI through ordinary Termux process checks.
2. A successful Android launch intent is not proof of a server join.
3. Recovery is sequential; max_concurrent_rejoins is a legacy compatibility setting only.
4. Existing 0.5.x single-file installs must refresh main.py manually once because the old bootstrapper did not update itself. After that, the 0.6.0 installer refreshes main.py too.
5. The installer stages and rolls back ordinary exceptions, but a sudden process kill/power loss during multi-file replacement can still leave a mixed install.
6. The installer trusts GitHub over TLS and an immutable commit SHA; it does not verify a signed manifest.
7. Webhook delivery is synchronous and has no durable queue.
8. Anti-AFK can still interact with a game UI and should remain disabled unless the user explicitly accepts that risk.
9. Roblox deep-link behavior can change; share links are preferred by current Roblox documentation.

## What must happen before release

- Do not run GitHub Actions CI. Run tests locally only when explicitly requested.
- Test the setup wizard and config migration using real 0.5.x config files.
- Test rooted and non-rooted Termux on physical Android devices.
- Test multiple package IDs and recovery cooldown behavior.
- Verify current Roblox share/direct link behavior with the installed Roblox app.
- Update release notes only after these tests pass.

## Game compatibility clarification

The project is intended for Roblox games generally, not Blox Fruits or any other single experience. The default configuration label is `Roblox-Main`; it is only a user-facing label. Set each package entry's Place ID, Job ID, or private-server/share link to the Roblox experience and server you intend to launch. Game-specific link behavior should be treated as an input/configuration concern, not a hardcoded product restriction.
