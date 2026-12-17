# Windows + MuMu Recovery First — Release Plan

**Status:** Active implementation plan  
**Priority:** Windows 10/11 x64 + MuMuPlayer  
**Repository:** `no-peace/hoho-hub-rejoiner`

## Product objective

Hoho Rejoiner exists to restore a configured Roblox experience after Roblox crashes, disconnects, kicks, or other recoverable failures. Account management, diagnostics, notifications, setup, and profile management support that primary objective; they are not the product's core.

A successful Android launch request is sufficient to finish a recovery action. Rejoiner does not need to prove that Roblox joined a particular game server. It must instead watch for explicit failure UI and process crashes, then decide whether to relaunch, pause, or stop the assigned emulator.

## Recovery policy

| Observed condition | Required action |
|---|---|
| Roblox process crashes or disappears unexpectedly | Relaunch the configured experience after bounded absence checks |
| Explicit network / experience disconnect screen | Force-stop Roblox via host ADB and relaunch the configured experience |
| Explicit experience kick | Record a kick and apply a bounded retry policy |
| Repeated kicks in one recovery session | Stop only that account's assigned MuMu VM and notify |
| Explicit experience ban | Stop only that account's assigned MuMu VM immediately and notify |
| Roblox login screen | Report `Logged out` in read-only inspection; pause and sign in manually |
| CAPTCHA, 2FA, passkey, security challenge, ambiguous login UI | Do not bypass or guess; pause automation and notify |
| Loading, Home, unknown UI, ADB errors, stale observations | Do not classify as kick/ban or trigger VM shutdown |

### Ban and kick classification

Classification must use strong, specific evidence, not generic words such as "error", "removed", or "disconnected".

Initial documented Roblox signals:
- Error 267: Roblox Support describes this as an experience ban issued by the experience creator.
- Error 600: Roblox Support also describes this as an experience ban.
- Error 268: Roblox Support lists this as a kick due to unexpected client behavior.
- Error 277: lost connection to the game server; recover by relaunching.
- Other game-specific custom ban messages vary by experience. Recognize them only when the UI contains an explicit ban statement and keep the matched text out of logs.

A generic developer kick can include custom wording and may not always use the same UI. Ambiguous cases must not be treated as bans. Keep sanitized fixtures and per-class false-positive tests.

## Roblox sign-in

Roblox sign-in is manual. The former Windows Credential Manager username/password storage implementation and CLI commands were removed in commit `224e0f7`.

Requirements:
- Rejoiner does not request, collect, or store Roblox usernames or passwords.
- Sign in manually through the official Roblox app or official Quick Login.
- `rejoiner login status ACCOUNT` remains read-only and never enters credentials or triggers input.
- Do not automate password entry, CAPTCHA, 2FA, passkeys, or device approval.
- Cookie extraction and session-token injection are prohibited.

## Windows + MuMu implementation requirements

- One independent account/profile runtime per distinct VM.
- A crash/disconnect retry must target only that profile's assigned VM.
- Ban/repeated-kick shutdown must stop only that exact VM; never stop all MuMu instances.
- Verify MuMu inventory before shutdown and verify the selected VM index still maps to the same instance.
- Notify after a confirmed stop; report a stop failure without silently continuing launch attempts.
- A stopped-for-ban VM must remain stopped until the user explicitly resumes it.
- Do not shut down a VM for ADB transport loss, Unknown UI, loading, login challenges, or generic error text.
- Keep VM1 and other unassigned instances untouched during tests.
- No CI or GitHub Actions.

## Release tracks

The project will be delivered in three core release tracks:

1. **Windows + MuMuPlayer** — first priority. Complete recovery policy, explicit kick/ban handling, VM-scoped shutdown, notifications, installer, and live tests.
2. **Android / Termux root** — root-specific process control where available, plus the same recovery policy within Android's actual UI and background restrictions.
3. **Android / Termux non-root** — process/crash recovery and supported detection, with clear limits where Android prevents reading Roblox UI while the process remains alive.

The existing Android APK remains a separate optional product/add-on. It is not a dependency of these three CLI releases and must not run alongside the CLI monitor against the same Roblox package.

## Windows + MuMu acceptance tests

- [ ] Roblox process crash → one bounded relaunch request; no duplicate launch storm.
- [ ] Explicit Error 277 / network disconnect → relaunch.
- [ ] Explicit Error 267 / Error 600 ban → only assigned VM stops; one notification; no automatic restart.
- [ ] Explicit Error 268 kick → ADB shell force-stops only the Roblox package, then requests a relaunch (no Android root required for host ADB); repeated kicks hit threshold and stop only the assigned VM.
- [ ] Generic disconnect / unrelated Android alert / Unknown UI → no ban or kick action.
- [ ] ADB loss or MuMu inventory failure → device-unavailable state; no VM shutdown.
- [ ] Two profiles on two VMs → an event on one VM never issues commands to the other.
- [ ] Login screen → `rejoiner login status ACCOUNT` reports `Logged out` read-only with no credential collection or input.
- [ ] CAPTCHA / 2FA / passkey → automation pauses and notifies without bypass.
- [ ] Live test on VM0 only; VM1 remains untouched.
- [ ] Local fmt, check, test, Clippy, release build, and manual live tests pass. No CI.

## Current live baseline

On 2026-12-17, Windows VM0 was already running and ADB-connected. The pre-branch release binary detected an explicit Roblox experience-disconnect screen while the Roblox process remained alive. The monitor caused two consecutive visual disconnect observations and one rejoin request; the screen then transitioned to Loading and later to likely-inside-experience text.

On the recovery-first branch, a Windows x64 release build was produced and live-tested on VM0. A controlled app-crash simulation used `adb shell am force-stop com.roblox.client` while the monitor was running. Rejoiner detected the missing Roblox process, sent one cold-launch request, observed Roblox return, and incremented the cold-start counter to 1. A read-only check then reported the Roblox screen as Loading. The monitor was stopped cleanly. VM0 remained running, VM1 remained stopped. No live kick or ban was induced; terminal shutdown behavior is covered by classifier/state-policy unit tests only.

**VM3 clone test (2026-12-17):** With explicit approval, VM0 was shut down temporarily, cloned to MuMu index 2 and renamed `VM3`, then VM0 and VM3 were both started. VM1 was never touched. VM3 retained the cloned Roblox app data/session and launched the Roblox app. The Main Account profile was temporarily assigned to VM3; a controlled Roblox force-stop on VM3 was detected and recovered with one cold-launch request (monitor log: `Android accepted a cold-launch request`, then `confirmed cold start; counter 1`). VM3's Roblox process returned. The monitor was stopped, and Main Account was restored to VM0 in the configuration. VM0 and VM3 were left running; VM1 remained stopped.

**Follow-up status (2026-12-17):**
- Commit `224e0f7` removed Windows Credential Manager username/password storage and CLI commands. Roblox sign-in is manual only.
- PR #11 (`e4fc6d3`) merged disconnect force-stop + launch and recovery status states into `main`; PR #12 remains open for bulk start and the compact dashboard.
- Pending hardening follow-ups on `src/monitor.rs` and `src/login_state.rs`: unify `loading_until` / `session_recovery_until` into one `TargetPhase` state machine, add hysteresis and transition-based deduplication for kick/ban events, restrict failure-counter resets to verified active sessions, verify MuMu instance identity before shutdown behind `DeviceBackend`, add digit/word boundaries and modal context to ban/kick classification, share marker tables across XML and OCR, and pass `expected_package` into `classify()`.
