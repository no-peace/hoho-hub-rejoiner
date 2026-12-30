# Detection Overhaul & Multi-VM Startup Plan

**Status:** Proposed (Ready for Review — No Code Changes Applied Yet)  
**Target Release:** CLI `v0.2.0` / Android APK `v0.6.14`  
**Repository:** `no-peace/hoho-hub-rejoiner`  
**Core Rule:** 100% detection-based state tracking — **zero game-specific OCR hardcoding** (no Blox Fruits or game-HUD word lists).

---

## 1. Problem Statement & Live-Verified Root Causes

During live multi-VM testing across **Blox Fruits** (`account-1`), **Steal a Brainrot** (`account-3`), and **Steal An Egg** (`account-4`), three compounding defects were reproduced and verified against `src/login_state.rs`, `src/monitor.rs`, and `rejoiner.log`:

1. **Game-specific OCR bias (`src/login_state.rs`):**
   - `classify_ocr()` marks `ExperienceActive` only when OCR sees 2+ hardcoded English HUD words (`bounty`, `honor`, `quest`, `mission`, `health`, `level`, `score`, etc.).
   - Blox Fruits happens to match those words, while other games (such as *Steal An Egg*) stay permanently on `Unknown (no reliable experience indicator)` even while actively connected and ticking session heartbeats.
2. **False `Loading` kills on already-connected games (`src/login_state.rs` + `src/monitor.rs`):**
   - Live test on VM 3 (`account-4`, *Steal An Egg*, Place ID `107778070777162`): at `t=36s`, Roblox had already completed `Replicator created`, `Assigned peer id = 22`, and `Server RobloxGitHash`, yet `rejoiner login status account-4` still reported `Screen state: Loading`.
   - Under the `fast` preset (`45s` loading timeout), Rejoiner repeatedly force-stopped and restarted live games as `Roblox restarted after loading-screen stall`.
3. **Simultaneous multi-VM cold-launch thundering herd (`rejoiner.log`):**
   - In `rejoiner.log` (`07:15:26`–`07:15:30 UTC`), 4 targets (`account-1`, `account-3`, `account-4`, `account-2`) cold-launched within 4 seconds of each other.
   - CPU/disk contention caused `launch verification timed out` at 45s, loading-stall restart loops on `account-4`/`account-3`, and `account-2` hitting the `>5 recoveries in 15m` stop limit while Blox Fruits survived only because it hit `ExperienceActive`.

---

## 2. Live Test Evidence (MuMu Android 15, Non-Root `uid=2000`)

Tested live on **MuMu VM 3 (`account-4`, non-root `shell` with `groups=1007(log)`)** and **MuMu VM 0 (`account-1`, Blox Fruits)** using `adb logcat -d --pid=<roblox_pid> -v brief Roblox:V *:S`. Android Roblox emits the full engine `[FLog::...]` lifecycle over standard non-root ADB — identical to what open-source PC/Linux trackers (`Bloxstrap`, `Sober`) parse, with **zero cookies, zero root, and zero OCR**:

| State | Exact Live `[FLog::...]` / `[DFLog::...]` Lines Captured | Reliability |
|---|---|---|
| **Joining / Loading** | `[FLog::SingleSurfaceApp] launchUGCGameInternal` | Game-agnostic, locale-agnostic |
| **Joining / Loading** | `[FLog::SingleSurfaceApp] setStage: (stage:UGCGame)` | Game-agnostic, locale-agnostic |
| **Joining / Loading** | `[FLog::Output] ! Joining game '<jobId>' place <placeId> at <ip>` | Confirms exact `placeId` |
| **In Experience (Active)** | `[FLog::SessionTransitionFSM] Entered play session.` | Confirms play session |
| **In Experience (Active)** | `[DFLog::NetworkClient] Connection accepted from <ip>\|<port>` | Confirms server handshake |
| **In Experience (Active)** | `[FLog::Network] Replicator created for player <ip>\|<port>` | **Gold standard: live in server** |
| **In Experience (Active)** | `[FLog::Network] Assigned peer id = <id>` | Replication active |
| **In Experience (Active)** | `[FLog::SessionL2ValidationHelper] onSessionHeartbeat ...` | Live heartbeat every ~20s |
| **Home Screen (Not In Game)** | `[FLog::SingleSurfaceApp] setStage: (stage:LuaApp)` | **Gold standard: on Home UI** |
| **Home Screen (Not In Game)** | `[FLog::SessionTransitionFSM] Entered app session.` | Confirms non-game app session |
| **False-Positive Guard** | `[DFLog::SignalRCoreError] ID: 1 Disconnected - Websocket closed` | **MUST IGNORE** (presence/chat socket, not game server) |

> **Phase 1 Pre-Code Live Check:** Before coding the disconnect matcher in `src/roblox_logcat.rs`, run one 60s `iptables` drop on VM 0 (ignoring `SignalRCoreError`) to capture the exact live `[FLog::Network]` / `[DFLog::RbxTransport...]` Error 277 disconnect line and the exact `leaveUGCGameInternal` line when manually leaving a game.

### Phase 2 — Strip Hardcoded OCR Guessing (`src/login_state.rs`, `src/monitor.rs`, `src/commands.rs`)

1. **Delete `gameplay_markers` from `src/login_state.rs`**
   * Remove the hardcoded English HUD word list (`bounty`, `honor`, `quest`, `health`, `level`, `score`, etc.) from `classify_ocr()`.
   * Keep OCR strictly focused on:
     * Numeric Roblox error codes (`BAN_CODES`, `KICK_CODES`, `DISCONNECT_CODES`, `NETWORK_CODES`) via `extract_error_codes()`.
     * Explicit disconnect/kick/ban/network phrases (fallback when error code is cropped).
     * Login (`LoggedOut`) and verification/CAPTCHA (`ChallengeRequired`) prompts.
     * Explicit Roblox-VNG regional block popup (`"roblox is now roblox-vng"`).
   * Stop returning `LoginState::Loading` from generic `"loading"` / `"please wait"` OCR words inside `classify_ocr()` — in-game UIs (shop loading, inventory loading, egg/fruit timers) routinely contain the word "loading" while actively playing.
   * Stop triggering `HomeScreen` restarts from generic OCR words (`"home"`, `"friends"`, `"avatar"`, `"profile"`, `"messages"`, `"marketplace"` often appear inside in-game menus/shops!). Use **`logcat` `stage:LuaApp` / `Entered app session.`** as the authoritative `HomeScreen` detector instead.

2. **Fix Loading-Stall & Health Logic in `src/monitor.rs`**
   * Merge signals in priority order:
     1. **Hard errors (OCR or `logcat`):** `ExperienceBanned` / `ExperienceKicked` / `ExperienceDisconnected` / `NetworkError` / `LoggedOut` / `ChallengeRequired`
     2. **OS crash/background (`dumpsys`):** `Backgrounded`
     3. **Authoritative engine state (`logcat`):**
        * `InExperience` → Display **`In experience`** (with Place ID when known, e.g., `In experience (107778070777162)`), immediately clear `loading_screen_since`, and reset `consecutive_failures = 0` after brief stability.
        * `Joining` → Display **`Joining experience…`**; allow generous loading window before treating as stalled.
        * `HomeScreen` (`stage:LuaApp` / `Entered app session.`) → Display **`Roblox Home (LuaApp)`**; auto-rejoin after 2 consecutive checks past startup grace (25s).
        * `Unknown` (attached to already-running PID with foreground `ActivityNativeMain` and no errors) → Display **`Running (foreground)`** — **never** treat as a loading stall and **never** penalize `consecutive_failures`.
   * **Loading-stall timer (`loading_timeout_seconds`):**
     * Only ticks when `logcat` explicitly shows `Launching` or `Joining` **without** ever reaching `InExperience` for the current PID.
     * Never ticks once `InExperience` is latched for that PID, and never ticks solely because OCR returned `Unknown`.
   * **Update `rejoiner login status <account>` (`src/commands.rs`):**
     * Show the engine `logcat` state alongside process, foreground window, and error-modal OCR check so users can inspect any game (*Steal An Egg*, *Blox Fruits*, etc.) cleanly.

### Phase 3 — Staggered Multi-VM Launch Queue & Smart Startup (`src/monitor.rs`, `src/config/schema.rs`)

1. **Serialized / Staggered Launch Gate for `--all` (Multi-VM)**
   * Prevent all 3–4 VMs from launching Roblox in the same 4-second burst.
   * Introduce a per-monitor launch queue / pacing gate:
     * Only **1 cold launch (or VM boot)** enters its active startup phase at a time (or paced by a configurable `stagger_launch_seconds`, default **12s**, releasing early as soon as the previous target reaches `InExperience` or `confirmed cold start` + foreground).
     * While waiting in the queue, queued VMs show **`Queued (starting next)`** in the Cyber-HUD instead of burning `launch verification timed out` or `consecutive_failures`.
2. **Protect Multi-VM Launches From False Timeouts & Premature VM Auto-Restarts**
   * Raise default `loading_timeout_seconds` under `fast` from `45s` → **`90s`** (and `balanced` `90s` → **`120s`**) when monitoring multiple VMs, because Android 15 MuMu cold-loading heavy games under 3–4 VM contention routinely takes 45–75s.
   * Ensure `request_vm_restart()` (3 consecutive launch failures) **never** triggers for a VM whose Roblox process is actually alive and foreground — reserve VM auto-restart strictly for genuine ADB/VM launch transport failures.
3. **Optional Network Pre-Check Before Recovery Relaunch**
   * Before burning a retry slot on a disconnect recovery, perform a lightweight reachability check (or short grace) so a brief host Wi-Fi blip doesn't exhaust the `>5 recoveries in 15m` stop cap across all VMs simultaneously.

### Phase 4 — Android APK Parity (`android/` — Non-Root, No `logcat` Access)

* On non-root Android devices, the standalone APK (`RejoinAccessibilityService`) cannot read another app's `logcat` without ADB/Shizuku.
* Therefore, align the APK (`RejoinAccessibilityService.kt`, `ScreenOcrHelper.kt`, `updates/rules.json`) with the same **zero-false-kill** philosophy:
  * Remove any game-specific or generic `"loading"` / `"home"` word heuristics that can false-kill custom games.
  * Rely strictly on:
    1. **OS presence:** Roblox package closed/crashed (with multi-display awareness).
    2. **Error-code-first ML Kit OCR:** Numeric Roblox error codes (`256–279`, `517`, `529`, `600`, `610`, `1026`) + explicit disconnect/kick/ban modals.
  * Never force-stop a running, foreground Roblox game solely because OCR returned `Unknown`.

---

## 5. Verification Plan (Before Release)

### A. Automated Static & Unit Tests
- [ ] `src/roblox_log.rs` unit tests:
  * Real captured VM 3 *Steal An Egg* (`107778070777162`) join sequence → `InExperience { place_id: Some(107778070777162) }`.
  * Real captured VM 3 Home screen (`stage:LuaApp` + `Entered app session.`) → `HomeScreen`.
  * Teleport transition (`InExperience` → `Joining` → `InExperience`) stays healthy and does not trigger disconnect.
  * Ring-buffer rollover (empty incremental `logcat` after `InExperience` was latched on the same PID) preserves `InExperience`.
  * PID change clears latched engine state cleanly.
- [ ] `src/login_state.rs` unit tests:
  * Confirm `gameplay_markers` removed; error codes (`256–279`, `517`, `529`, `600`, `610`, `1026`), login, CAPTCHA, and Roblox-VNG still classify accurately.
  * Confirm generic in-game words (`"loading"`, `"home"`, `"friends"`, `"shop"`) never trigger false `Loading` or `HomeScreen` restarts.
- [ ] `src/monitor.rs` unit tests:
  * Staggered launch queue releases targets cleanly without burning `consecutive_failures` or `launch verification timed out`.
  * Latched `InExperience` disarms loading-stall kills.
- [ ] `cargo fmt --check`, Windows + WSL `aarch64-linux-android` `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`.

### B. Live End-to-End Tests on MuMu Android 15
1. **Single-VM Non-Blox-Fruits Test (`account-4` — *Steal An Egg*):**
   * Verify `rejoiner start` shows **`In experience (107778070777162)`** (not `Unknown`) within seconds of `Replicator created`.
   * Verify **0 false loading-stall restarts** over a 5-minute run.
   * Verify returning to Roblox Home (`stage:LuaApp`) triggers clean auto-rejoin.
   * Verify `am force-stop` crash and live Error 277 disconnect both recover cleanly.
2. **Multi-VM Simultaneous Test (3 VMs: `account-1` Blox Fruits + `account-3` Steal a Brainrot + `account-4` Steal An Egg):**
   * Start all 3 VMs with `rejoiner start --all`.
   * Verify staggered launch queue brings all 3 VMs online cleanly with **0 false loading-stall kills**, **0 premature VM shutdowns/restarts**, and all 3 displaying **`In experience`** regardless of game.
3. **Clean Teardown & Release Gate:**
   * Shut down test VMs (`0` VMs running) and `wsl --shutdown` before committing/releasing.
   * Sync `CHANGELOG.md`, `docs/ARCHITECTURE.md`, `docs/MODES.md`, `docs/TROUBLESHOOTING.md`, and `README.md`.

---

## 3. Target Architecture: 3-Layer Detection Stack (Zero Game Hardcoding)

Flip the monitoring philosophy from *"prove you are in-game via OCR words"* to **"read authoritative OS + Roblox engine signals, and use OCR strictly as a language-agnostic error-modal safety net."**

### Layer 1 — Android OS Process & Activity Presence (Existing v0.1.9)
- **Tools:** `pidof` + `dumpsys activity activities` (`src/adb.rs`, `src/platform.rs`).
- **Detects:** Hard crashes (process exit) and zombie/backgrounded crashes (`LoginState::Backgrounded` when another app/launcher is foreground and Roblox has no resumed display).
- **Cost:** Ultra-fast, zero screenshot/OCR overhead, works even when OCR is `off`.

### Layer 2 — Roblox Engine `logcat` State Parser (NEW — Primary Session Signal)
- **New module:** `src/roblox_logcat.rs` (pure deterministic state reducer over recent `Roblox:V` lines for the current Roblox PID; raw log lines stay in memory only and are never logged or persisted).
- **Works on:**
  - **Windows + MuMu / USB / Wi-Fi ADB:** `adb -s <serial> logcat -d --pid=<rbx_pid> -v brief Roblox:V *:S` (non-root `shell` has `log` group access).
  - **Non-Root Android Termux (Wireless Debugging ADB):** Same `adb logcat -d --pid=<rbx_pid>` path.
  - **Rooted Android Termux:** `su -c "logcat -d --pid=<rbx_pid> -v brief Roblox:V *:S"`.
- **State Machine (Chronological Last-Event Wins per PID):**
  1. `launchUGCGameInternal` / `setStage: (stage:UGCGame)` / `! Joining game ... place <id>` → `EngineState::Joining { place_id }` (maps to `LoginState::Loading`).
  2. `Replicator created for player` / `Assigned peer id =` / `onSessionHeartbeat` → `EngineState::InExperience` (maps to **`LoginState::ExperienceActive`** for **every** Roblox game, regardless of HUD text or language).
  3. `setStage: (stage:LuaApp)` / `Entered app session.` / `leaveUGCGameInternal` (after `UGCGame` or without any subsequent `UGCGame` launch) → `EngineState::HomeScreen` (maps to `LoginState::HomeScreen`).
  4. Verified game-server disconnect lines (excluding `[DFLog::SignalRCoreError]` and normal teleports) → `EngineState::Disconnected` (maps to `LoginState::ExperienceDisconnected`).
  5. If `logcat` is unavailable, empty, or ring-buffered out → `EngineState::Unknown` (falls through gracefully to Layer 3 without erroring).

### Layer 3 — Visual OCR Demoted to Error-Modal Safety Net ONLY
- **Remove from `src/login_state.rs`:**
  - Delete `gameplay_markers` (`bounty`, `honor`, `quest`, `health`, `level`, etc.) and the generic-word heuristics for `ExperienceActive`.
  - Do **not** let OCR `"loading"` override a `logcat`-confirmed `ExperienceActive` session.
  - Do **not** use English Home-screen word lists (`home`, `charts`, `discover`, etc.) when `logcat` already reports the authoritative `SingleSurfaceApp` stage (keep only explicit error/VNG prompts as fallback when `logcat` is unavailable).
- **Keep in `src/login_state.rs` (Error-Modal Safety Net):**
  - Language-agnostic numeric Roblox error codes (`256`, `264`, `266`, `267`, `268`, `277`, `278`, `279`, `529`, `600`, `610`, `1026`, etc.) with word-boundary & timestamp guards.
  - Explicit `LoggedOut` and `ChallengeRequired` (CAPTCHA / 2FA) detection.
- **Rule for `Unknown`:** If Roblox is running in the foreground with no error modal, no `HomeScreen` stage, and no `Backgrounded` state, **`Unknown` is treated as healthy** — it must never trigger a restart, VM reboot, or failure-counter increment.

---

## 4. Multi-VM Startup Queue & Stability Improvements

Borrowed from proven multi-instance Roblox managers (`RobloxAccountManager`, `AutoRejoin`, `Roblox-Auto-Rejoiner`):

1. **Serialized / Staggered Multi-VM Launch Queue (`src/monitor.rs`, `src/config/schema.rs`):**
   - Only **1 cold launch / join** proceeds at a time across `--all` targets by default (configurable via `global.launch_stagger_seconds`, default `15s`, or early-release as soon as the launching target hits `Replicator created` in `logcat`).
   - Waiting targets display `queued (waiting for launch slot)` in the Cyber-HUD instead of timing out or incrementing failure counters.
2. **Engine-Aware Loading-Stall Guard (`src/monitor.rs`):**
   - The loading-stall timer (`loading_timeout_seconds`) **only** runs while `logcat` shows Roblox is still *before* `Replicator created` (or when `logcat` is unavailable and OCR sees a loading spinner).
   - Once `Replicator created` is observed for that PID, the loading-stall timer is permanently cleared for that session — eliminating false kills on slow-rendering games like *Steal An Egg*.
   - Under 3+ active VMs, enforce a safe floor on `loading_timeout_seconds` (or warn clearly in `fast` mode) so heavy multi-VM asset streaming isn't cut off prematurely.
3. **Graceful Network-Down Guard (Pre-Relaunch Check):**
   - Before burning a recovery slot or triggering a MuMu VM restart on repeated disconnects, check if the host can reach Roblox (`https://www.roblox.com` / DNS) — if offline, pause in `waiting for network` instead of exhausting the `5-in-15m` limit and stopping targets.

---

## 5. Android Standalone APK Parity (`android/`)

- **Platform constraint:** A non-root Android APK cannot read another app's `logcat` (`android.permission.READ_LOGS` is system/ADB-only).
- **APK improvements to match the zero-hardcoding rule:**
  - Keep **error-code-first ML Kit OCR** (center-crop modal scan) + `updates/rules.json` + Accessibility window-absence crash recovery.
  - Ensure the APK never assumes game-specific HUD words to prove "in-game", and never restarts Roblox on `Unknown`.
  - Keep loading-stall detection conservative (reset on screen-off, never kill on generic in-game text).

---

## 6. Phased Implementation Plan

### Phase 1 — Capture Remaining Live Disconnect/Leave `logcat` Markers (1 VM, ~2 min)
- Boot VM 0 alone, join Blox Fruits, wait for `Replicator created`, block UID via `iptables` for 45–60s (ignoring `SignalRCoreError`) to record the exact live Error 277 `[FLog::Network]` / `RbxTransport` disconnect lines, plus test manually leaving to Home (`leaveUGCGameInternal`).
- Shut down VM 0 cleanly before editing any code.

### Phase 2 — Implement `src/roblox_logcat.rs` & Wire Into Backends
- **New file `src/roblox_logcat.rs`:** Pure parser (`parse_roblox_logcat(&str) -> EngineSessionState`), zeroizing/in-memory only, plus unit tests using the exact live MuMu Android 15 captures (Joining, `Replicator created`, `onSessionHeartbeat`, `LuaApp` Home screen, `SignalRCoreError` non-disconnect guard, real game-server disconnect, empty/truncated logcat).
- **`src/adb.rs` & `src/platform.rs`:** Add `probe_roblox_logcat(package)` (runs `logcat -d --pid=<pid> -v brief Roblox:V *:S`, bounded stdout cap & timeout).
- **Merge order in `login_state()`:**
  1. `Backgrounded` (OS ActivityManager) → return immediately.
  2. `logcat` engine probe → gives authoritative `ExperienceActive` / `Loading` / `HomeScreen` / `ExperienceDisconnected`.
  3. Visual OCR (only when enabled) → **always** overrides with `ExperienceBanned` / `ExperienceKicked` / `ExperienceDisconnected` / `LoggedOut` / `ChallengeRequired` if an error modal is on screen, but **cannot** downgrade a `logcat`-confirmed `ExperienceActive` to `Loading` or `Unknown`.

### Phase 3 — Strip Hardcoded OCR Heuristics (`src/login_state.rs`)
- Remove `gameplay_markers` and `generic_words` active-gameplay guessing from `classify_ocr()`.
- Keep language-agnostic `extract_error_codes()`, explicit disconnect/kick/ban/login/challenge modals, and update unit tests cleanly.
- Update `LoginState::ExperienceActive` label to `"Inside Roblox experience (engine verified)"` (no longer `"visual text evidence"`).

### Phase 4 — Staggered Multi-VM Launch Queue & Network Guard (`src/monitor.rs`, `src/config/schema.rs`)
- Add `global.launch_stagger_seconds` (default `15`, backwards-compatible serde default, configurable in `rejoiner config speed` and Cyber-HUD Settings).
- Serialize cold launches across `--all` targets (releasing the slot early as soon as `ExperienceActive` / `Replicator created` is detected, or after `launch_stagger_seconds`).
- Disable loading-stall kills once `ExperienceActive` is confirmed for the current PID.
- Add lightweight pre-relaunch reachability check so brief local Wi-Fi drops pause in `waiting for network` instead of exhausting the `5-in-15m` cap.

### Phase 5 — Static Verification, Live Multi-Game Tests & Release Prep
- **Static checks (0 VMs running):** `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` (Windows + WSL `aarch64-linux-android`), `cargo test --locked`, then `wsl --shutdown`.
- **Live 1-VM tests:**
  - *Steal An Egg* (`account-4`): confirms `ExperienceActive` within ~15s (never `Unknown`, never false `Loading` stall kill).
  - *Blox Fruits* (`account-1`): confirms `ExperienceActive`, live Error 277 recovery, Home-screen (`stage:LuaApp`) auto-rejoin, and crash/zombie recovery.
  - *Steal a Brainrot* (`account-3`): confirms `ExperienceActive` with zero game-specific code.
- **Live 3-VM simultaneous startup test (`account-1` + `account-3` + `account-4`):** confirms staggered launch queue boots all 3 games cleanly without closing VMs or hitting loading-stall restart loops.
- **Shutdown & Docs:** Shut down all VMs cleanly, sync `CHANGELOG.md` / `docs/ARCHITECTURE.md` / `docs/CONFIGURATION.md`, and stage release binaries only after user sign-off.
