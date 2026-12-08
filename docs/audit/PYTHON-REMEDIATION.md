# Python remediation status — 0.6.0 branch

Branch: improve/python-core-hardening  
Baseline: main at 0e3d946  
This table reports code committed to the branch, not verified runtime behavior.

| Area | Files | Change | Status |
|---|---|---|---|
| Config validation | core/config.py | Strict types/ranges, package IDs, duplicate checks, URL validation, no input mutation | Fixed on branch |
| Config persistence | core/config.py | Same-directory temp file, fsync, replace, restrictive permissions | Fixed on branch |
| Root/non-root commands | core/utils.py | Argument-list execution, shlex quoting at su boundary, timeout/error handling | Fixed on branch |
| Process detection | core/detector.py | Process-only result with explicit session/UI limitation | Semantics fixed; UI detection unavailable |
| Recovery scheduler | core/monitor.py | Sequential state machine, hysteresis, loading wait, capped exponential backoff | Fixed on branch; device testing pending |
| Recovery metrics | core/monitor.py, core/webhook.py, main.py | Accepted launch requests are not labelled verified rejoins | Fixed on branch |
| Status persistence | core/monitor.py | Atomic status JSON replacement | Fixed on branch |
| PID lifecycle | main.py | flock single-instance lock, atomic PID write, process identity checks, stop wait | Fixed on branch; Termux testing pending |
| Installer | main.py | Resolve immutable commit, stage all files, bound download size, rollback on replacement error, update bootstrapper | Hardened; not crash-atomic or signed |
| Update flow | core/updater.py, main.py | Semantic version ordering and one confirmation | Fixed on branch |
| Deep links | core/utils.py, core/config.py | Validated URLs and URL-encoded query parameters; documented direct-app format | Fixed on branch; Roblox compatibility must be tested |
| Webhooks | core/webhook.py | Discord URL validation, Retry-After, transient retries, bounded dedupe, mention suppression, diagnostics | Fixed on branch; no durable queue |
| Anti-AFK | core/antiafk.py, core/monitor.py | Foreground package and display checks; success-only timer update | Improved; still opt-in and UI-risky |
| Package scanner | core/scanner.py | Removed generic executor-name false positives | Fixed on branch |
| Regression tests | tests/ | unittest coverage for config, monitor, updater, webhooks, scanner, subprocess/link helpers | Added; CI result pending |
| CI | .github/workflows/python.yml | Python 3.10–3.13 compile and unittest matrix | Added; run result pending |
| Documentation | README.md, docs/* | Capability boundaries, install behavior, modes, audit and remediation | Updated on branch |

## Known remaining Python limitations

1. Python mode cannot read Roblox's rendered disconnect/reconnect UI through ordinary Termux process checks.
2. A successful Android launch intent is not proof of a server join.
3. Recovery is sequential; max_concurrent_rejoins is a legacy compatibility setting only.
4. The installer stages and rolls back ordinary exceptions, but a sudden process kill/power loss during multi-file replacement can still leave a mixed install.
5. The installer trusts GitHub over TLS and an immutable commit SHA; it does not verify a signed manifest.
6. Webhook delivery is synchronous and has no durable queue.
7. Anti-AFK can still interact with a game UI and should remain disabled unless the user explicitly accepts that risk.
8. Roblox deep-link behavior can change; share links are preferred by current Roblox documentation.

## What must happen before release

- Run the GitHub Actions matrix and fix all failures.
- Test the setup wizard and config migration using real 0.5.x config files.
- Test rooted and non-rooted Termux on physical Android devices.
- Test multiple package IDs and recovery cooldown behavior.
- Verify current Roblox share/direct link behavior with the installed Roblox app.
- Update release notes only after these tests pass.
