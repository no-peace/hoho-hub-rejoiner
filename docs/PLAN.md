# Engineering roadmap

**Purpose:** Remaining work only. Implemented features are baseline, not tasks.  
**Worker instructions:** `docs/WORKER-BRIEF.md`  
**Product map:** `docs/PRODUCT-MAP.md`  
**Verify against source before marking anything complete.**

## Product scope and constraints

- Support **any** Roblox experience (no single-game hard-coding).
- Runtimes: Android/Termux (primary, shipped), Windows + MuMu host controller (in progress), Android APK (separate product).
- APK feature expansion is **out of scope** for the Windows/MuMu workstream unless a task explicitly includes it.
- **No** anti-AFK, macros, synthetic taps/movement, or gameplay input in CLI/Windows.
- **No** CI, GitHub Actions, or required PR workflow.
- Process presence ≠ session health; launch acceptance ≠ join success. Never claim otherwise in UX or docs.

## 1. Implemented baseline — not pending work

### Rust / Termux CLI
- Commands: setup, validate, config show/validate, status, paths, start (picker / --target / --all), stop, restart, test, logs, update, target add/list/remove/enable/disable, doctor, version.
- Schema v1 config; multi-profile; Place ID / public URL / private link / access-code + Job ID; validation; secret redaction; legacy import where supported.
- Process detection; hysteresis; package-scoped VIEW launch; launch verification; cooldown + exponential backoff; cold-start-only accounting.
- Foreground monitor; Ctrl+C; authenticated Unix control socket; cross-session stop; status snapshots; logs; Discord webhooks (bounded, deduped).
- Termux installer/uninstaller; Termux Rust toolchain; verified binary replace; optional managed aliases.
- Unit tests for config, URLs, profile selection, process matching, launch accounting, retry timing, webhooks, SemVer.

### Android APK (separate)
- Accessibility disconnect phrases; reconnect click; deep-link fallback; optional root force-stop (off by default); Start/Stop monitoring.
- Treat as independent product; do not dual-monitor the same package with the CLI.

### Windows scaffold only
- `rejoiner mumu list|start|stop` via mumu-cli.
- Path lookup + `HOHO_MUMU_CLI`.
- **Does not** implement Windows `rejoiner start` monitoring or ADB-backed recovery.

## Sprint 1 implementation snapshot (2026-12-15)

The first shared-device-backend implementation has been written to the Rust source:

- `DeviceBackend` abstraction with local and ADB implementations.
- Existing Termux `pm` / `pidof` / `ps` / `am` behavior remains in `platform.rs` and is wrapped by `LocalBackend`.
- ADB backend uses a selected serial for every device operation, bounded command timeouts, package-scoped VIEW launch, and process detection.
- Optional force-stop attempts ADB root with a short timeout and verifies `uid=0`; inability to obtain root returns a safe skip.
- ADB device listing, endpoint connection, profile serial assignment, and MuMu live-endpoint parsing commands are present.
- The monitor accepts a backend and can run against a selected ADB profile on Windows; the Windows control channel / cross-session stop is still unsupported.

**Verification status:** local Rust verification has not yet been run for this snapshot. Do not mark Sprint 1 complete until all four requested Cargo checks pass and the one-device smoke test succeeds.

## 2. Current Windows / MuMu boundary (do not oversell)

| Exists | Does not exist |
|--------|----------------|
| Raw MuMu list/start/stop wrappers | Typed inventory parsing |
| | ADB discovery / `-s SERIAL` ops |
| | Profile → VM assignment |
| | Auto-start orchestration |
| | Per-instance process monitor |
| | Windows control channel / lock |

`main` still rejects non-Termux `start` via platform checks. MuMu commands printing CLI output ≠ readiness.

## 3. Verified MuMu evidence (user device)

- MuMu 15 on Windows 11; VMs 0 and 1 observed.
- Example ADB endpoints (not constants): `127.0.0.1:16384`, `127.0.0.1:16416`.
- Scoped ADB worked; root/`id` observed at that time.
- Same Roblox account on two VMs confounded isolation tests — **different-account test still required** before claiming isolation.
- Copy Info Android properties are **not** unique instance IDs.
- Always refresh live inventory after start/restart.

Details: `DEVICE-TESTING-AND-MUMU-ADB.md`, `MUMU-WINDOWS-CONTROLLER.md`.

## 4. Priority 0 — platform correctness

- [ ] Split Android/Termux dispatch from Windows host-controller dispatch.
- [ ] Mark each command cross-platform / android-only / windows-mumu-only; clear errors on mismatch.
- [ ] Audit Windows paths, config write/replace, doctor, status, logging, update.
- [ ] Safe atomic config replace on Windows.
- [ ] Canonical Windows config/data/log/runtime paths.
- [ ] Platform-aware doctor.
- [ ] Preserve Termux Unix socket + permission semantics.

**Exit:** Windows loads/saves config and diagnostics without entering Android monitor code.

## 5. Priority 1 — MuMu and ADB adapter

- [ ] Discover mumu-cli and adb independently; overrides; actionable errors.
- [ ] Typed parse of `info --vmindex all`; fixtures for valid/empty/malformed.
- [ ] Bound stdout/stderr; keep exit code and timeout separate.
- [ ] Refresh ADB endpoints from live inventory; never hard-code ports.
- [ ] Every shell op uses `-s SERIAL`.
- [ ] Readiness pipeline with deadlines.
- [ ] Optional ADB root only after explicit config; verify with `id`.
- [ ] Keep ADB local; no LAN exposure.

**Exit:** Identify and query each selected emulator after cold boot/restart.

## 6. Priority 2 — Windows configuration and setup

- [ ] Versioned Windows controller config + explicit migrations.
- [ ] Profile data separate from emulator assignment (no secret duplication).
- [ ] Setup wizard: instances + profiles + assignments + auto-start.
- [ ] Validation for missing instances, duplicate maps, disabled profiles.
- [ ] Commands: list / assign / unassign / inspect.
- [ ] Redact secrets in all output.

**Exit:** Safe profile↔VM mapping without hand-editing JSON.

## 7. Priority 3 — automatic startup (`rejoiner start` on Windows)

Flow: resolve assignment → inventory → optional VM launch → readiness → ADB serial → package check → scoped VIEW intent → process observe → monitor.

- [ ] Orchestration state machine with cancel + deadlines.
- [ ] Never launch Roblox before serial is validated.
- [ ] Distinct stages: VM ready / ADB up / booted / intent accepted / process seen.
- [ ] No duplicate launch if process already present.
- [ ] One instance first; no cross-serial mistakes.
- [ ] Preserve Termux start / --target / --all behavior.

**Exit:** `rejoiner start --target PROFILE` cold-starts assigned MuMu and monitors one instance.

## 8. Priority 4 — multi-instance monitor

- [ ] Independent state machines per instance.
- [ ] All Android ops scoped by serial.
- [ ] Per-instance and global stop; leave MuMu running by default.
- [ ] Survive ADB disconnect, port change, sleep/resume with bounded retries.
- [ ] Windows-native lock + local authenticated control channel.
- [ ] Atomic status; per-instance logs; secret redaction.

**Exit:** ≥2 instances concurrent with no cross-talk.

## 9. Priority 5 — shared infrastructure

- [ ] Bounded command capture + timeout + process-tree kill on Windows and Unix.
- [ ] Config/status atomicity and restrictive permissions where supported.
- [ ] Log rotation; corrupt snapshot handling.
- [ ] Schema migration discipline before Windows fields.
- [ ] Webhook limits/observability without leaking URLs.
- [ ] Update-check edge cases (malformed release, rate limit).
- [ ] Cancellation propagation.

## 10. Priority 6 — tests and manual verification

No CI. Local + device only.

- [ ] MuMu parse fixtures from real sanitized output.
- [ ] Fake mumu/adb binaries for orchestration tests.
- [ ] Windows path/config/lock/timeout tests.
- [ ] Keep existing Rust tests green.
- [ ] Manual Termux install/start/stop/update/uninstall.
- [ ] One-instance Windows auto-start before multi-instance.
- [ ] Two-instance isolation with **different** Roblox accounts.
- [ ] ADB endpoint refresh after MuMu + adb server restart.

## 11. Priority 7 — documentation and release

- [ ] README matches real platform support only.
- [ ] Separate Termux vs Windows install docs when Windows start ships.
- [ ] Update MUMU-WINDOWS-CONTROLLER, CONFIGURATION, TROUBLESHOOTING, DEVELOPMENT as behavior lands.
- [ ] Changelog/version when behavior warrants.
- [ ] Never claim multi-instance isolation before different-account proof.

## 12. Non-goals and invariants

- No APK rewrite in this workstream by default.
- No anti-AFK / macros / synthetic input in CLI/Windows.
- No game-specific logic.
- No hard-coded ADB ports or VM-index→port formulas.
- No unauthenticated LAN ADB.
- No automatic MuMu shutdown on monitor stop unless explicit.
- No CI/Actions.
- Never log private links, access codes, webhooks.

## 13. Technical references

- MuMu developer / ADB: https://www.mumuplayer.com/help/win/developers-essentials-manual.html
- Android ADB multi-device: https://developer.android.com/tools/adb
- Project notes: `MUMU-WINDOWS-CONTROLLER.md`, `DEVICE-TESTING-AND-MUMU-ADB.md`

## Working rules

1. Small verified stages.  
2. Read current source before coding.  
3. Docs update with behavior.  
4. “Written” ≠ “done” — need local build + relevant tests.  
5. Prefer clear failure over silent wrong action.
