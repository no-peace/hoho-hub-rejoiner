# Worker brief — what to build next

**Audience:** Coding agent (ChatGPT / Cursor / similar)  
**Planner source of truth:** `docs/PLAN.md`  
**Product truth:** `README.md`, `docs/MODES.md`, `docs/RUST-TERMUX-REWRITE.md`  
**Repo:** https://github.com/no-peace/hoho-hub-rejoiner  
**Rule:** Read the files named in a task *before* writing code. Do not invent features from memory.

---

## 1. What this product is

Hoho Rejoiner helps people who farm Roblox on Android (phones, emulators, cloud phones) recover when the Roblox **app process dies** or (APK only) when a **disconnect UI** is visible.

There are **three separate surfaces**:

| Surface | Status | Job |
|---------|--------|-----|
| **Rust CLI on Termux** (`rejoiner`) | Implemented baseline v0.1.0 | Process monitor + launch intent recovery |
| **Android APK** | Separate product ~0.6.0 | Accessibility UI detect + optional root force-stop |
| **Windows + ADB host monitor** | Sprint 1 source implementation written; verification pending | One selected ADB device monitor; MuMu-first, generic ADB phones/cloud phones |

**Hard truths (never violate in docs or code comments):**

1. Process alive ≠ connected to a Roblox server.  
2. Android accepting a VIEW intent ≠ successful join.  
3. Do **not** run APK monitoring and CLI monitoring against the **same** package at the same time.  
4. No anti-AFK, macros, taps, or gameplay automation in the CLI/Windows workstream.  
5. No CI / GitHub Actions.  
6. Never log or print private links, access codes, or webhook URLs.  
7. Never hard-code ADB ports or treat MuMu “Copy Info” Android IDs as unique instance IDs.

---

## 2. What is already done (do not rebuild)

### Termux / Rust CLI
- Installer `install.sh` / uninstaller `uninstall.sh`
- Commands: setup, validate, doctor, status, paths, start (picker / --target / --all), stop, restart, test, logs, update, target add/list/remove/enable/disable, config show/validate, version
- Multi-profile config at `~/.config/hoho-rejoiner/config.json`
- Process detection (`pidof` / `ps`), hysteresis, cooldown, backoff, cold-start-only launch counting
- Package-scoped `am start` VIEW intents
- Unix control socket for single instance + cross-session stop
- Optional Discord webhooks (validated, rate-limited, redacted)
- Unit tests for core pure logic

### Android APK (`android/`)
- AccessibilityService with phrase match + reconnect click + deep-link fallback
- Optional libsu root force-stop (off by default)
- Start/Stop monitoring UI
- **Do not expand the APK in the Windows/MuMu workstream** unless the task explicitly says so.

### Windows / ADB today
- Existing: `rejoiner mumu list|start|stop`.
- Sprint 1 source now includes `rejoiner mumu endpoints`, `rejoiner adb list|connect`, and `rejoiner target device PROFILE [SERIAL]`.
- `DeviceBackend`, `LocalBackend`, and `AdbBackend` route the existing monitor through local Android or a selected serial.
- Windows foreground monitoring of an already-running ADB device is implemented in source; local Cargo verification and device smoke test are still pending.
- ADB polling/transport errors are now surfaced rather than silently counted as missing Roblox processes.
- **Not** implemented: automatic MuMu boot, profile-to-VM assignment UI, multi-instance monitor/control, Windows cross-session stop, or session-health detection.

---

## 3. Ordered work (do in this order)

### Sprint 1 — Shared device backend (source implemented; verification pending)
- `DeviceBackend` trait with package-installed, process-running, launch, optional force-stop.
- `LocalBackend` delegates to the existing Termux platform implementation.
- `AdbBackend` scopes Android commands to one serial, uses bounded command timeouts, propagates polling errors, and never prints raw launch output.
- Existing schema-v1 profiles without `adb_serial` deserialize as local Termux profiles; Windows config replacement uses the native replace-existing API.
- Pure tests cover ADB device parsing, serial/endpoint validation, process-list matching, config backward compatibility, config replacement, and MuMu endpoint parsing.
- Minimal ADB list/connect and profile serial selection commands; MuMu inventory endpoint parsing.
- Required local checks and one-device smoke test remain outstanding; do not claim Sprint 1 complete until they pass.

### Sprint A — Platform correctness (must be first)
**Goal:** The shared monitor uses the selected backend only: LocalBackend for Termux, AdbBackend for an explicitly assigned ADB serial. Windows-only commands must not fall through to Android-local commands; Termux behavior must remain unchanged.

1. Finish command capability dispatch: local Android-only, host ADB, MuMu-only, or cross-platform.  
2. Tag every CLI command: `cross-platform` | `android-only` | `windows-mumu-only`. Unsupported → clear error.  
3. Verify the new Windows `MoveFileExW` config replacement on an actual Windows build.  
4. Canonical Windows paths for config/data/log/runtime.  
5. Platform-aware `doctor` (MuMu/ADB on Windows; Termux/Android on device).  

**Exit:** Windows loads/saves config, reports platform-appropriate diagnostics, and `start --target` uses AdbBackend only; Termux still uses LocalBackend.

### Sprint B — MuMu + ADB adapter
1. Discover `mumu-cli.exe` and matching `adb` (path overrides + clear errors).  
2. Parse `mumu-cli.exe info --vmindex all` into **typed** records (fixtures + tests).  
3. Never hard-code ports; refresh inventory after every start/restart.  
4. Every device-specific ADB operation uses `-s SERIAL`; only device discovery (`adb devices`) and endpoint connection (`adb connect`) are intentionally unscoped.  
5. Readiness stages with timeouts: MuMu up → ADB device → boot completed → package present.  
6. Keep root disabled in normal recovery. If force-stop is later wired into recovery, make the root preference explicit and verify `id` before force-stop.  

**Exit:** Can list instances, connect to exact serial, query package/process after cold boot.

### Sprint C — Windows config + assignments
1. Versioned Windows controller config; **do not** silently reuse schema v1 fields.  
2. Keep Roblox **profile** separate from **emulator assignment**.  
3. Setup wizard: list MuMu instances + saved profiles; map profile → instance.  
4. Per-assignment auto-start flag.  
5. Commands to list/assign/unassign without raw JSON.  
6. Secrets stay redacted everywhere.  

**Exit:** User maps any saved experience to a MuMu VM safely.

### Sprint D — `rejoiner start` on Windows (one instance first)
Orchestration:
1. Resolve profile → assignment → live inventory  
2. Auto-start VM if configured  
3. Wait readiness  
4. Refresh ADB endpoint  
5. Package-scoped VIEW intent for that serial only  
6. Confirm process appeared (cold-start rules same as Termux)  
7. Enter per-instance monitor  

**Exit:** One profile, one VM, cold start works without manual emulator clicks.

### Sprint E — Multi-instance monitor
- Independent state per instance (no cross-leak)  
- Scoped force-stop/launch/process checks by serial  
- Windows-native lock + local control channel (not Unix sockets)  
- Stop Rejoiner ≠ stop MuMu by default  

**Exit:** Two instances monitored; failure on A cannot command B.

### Sprint F — Hardening + docs
- Bounded subprocess capture/timeouts on Windows  
- Log rotation; atomic status  
- Update README only when behavior is real  
- Separate-account isolation test before claiming multi-instance isolation  

---

## 4. Coding rules for the worker

1. **Inspect source first** — open the relevant `src/*.rs` files before editing.  
2. **Small stages** — one priority slice per response; build + unit tests before claiming done.  
3. **Local verification only:**  
   `cargo fmt --check`  
   `cargo check --workspace`  
   `cargo clippy --all-targets -- -D warnings`  
   `cargo test`  
4. **No CI, no PRs required, no force-push assumptions.**  
5. **Argument-vector subprocesses only** — never interpolate user data into a shell string.  
6. **Do not “fix” APK issues** in the Windows sprint unless asked.  
7. When stuck on MuMu CLI syntax, use `docs/MUMU-WINDOWS-CONTROLLER.md` and `docs/DEVICE-TESTING-AND-MUMU-ADB.md` — observed ports are **examples**, not constants.  
8. After each stage: list files changed, how to test, and what is still **not** done.

---

## 5. User environment notes (for context)

- Discord community: farming with emulators / cloud phones / Android.  
- Multi-account: common; isolation matters.  
- Performance: low CPU; no junk loops.  
- Fully free tool.  
- Prefer clear errors over silent fallbacks.

---

## 6. Suggested first message to the worker

See the copy-paste block in the planner reply to the human (or use section 3 Sprint A as the first task).
