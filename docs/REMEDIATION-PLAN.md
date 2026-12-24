# Hoho Rejoiner Remediation Plan & Checklist (`v0.1.5` CLI / `v0.6.8` APK)

Tracks all findings from the full cross-runtime audit across all 4 tool types (Android APK, Windows + MuMuPlayer, Non-Root Termux ADB, Rooted Termux), shared CLI core, installers/scripts, and docs.

---

## Phase 0 — Immediate Security, Privacy & Critical Correctness (P0)

### Repo & Signing Security
- [x] **Move release keystore out of the repo root:** Moved `hoho-rejoiner-release.jks` and `signing.env` to `%USERPROFILE%\.hoho-rejoiner-signing\` (updated `HOHO_KEYSTORE_PATH` and locked NTFS ACLs, verified SHA-256), deleted `.hoho-rejoiner-signing/` inside the repo root, and removed the repo-root fallback in `scripts/build-apk-wsl.sh`.

### Rooted Termux — Privacy Leak
- [x] **Block non-Roblox screenshots in rooted OCR (`src/platform.rs`):** Added foreground-package and display verification to `probe_local_login_state()` (matching `src/adb.rs`) so Rooted Termux never runs `screencap` or Tesseract OCR on unrelated foreground apps when Roblox is backgrounded.

### Shared Rust CLI Core — False Force-Stops & Permanent Pauses
- [x] **Clear loading timer on non-loading OCR (`src/monitor.rs`):** Reset `loading_screen_since = None` and `loading_stall_detected = false` on `Unknown`, `LikelyLoggedIn`, `ChallengeRequired`, `ExperienceKicked`, and `ExperienceBanned`.
- [x] **Prevent permanent pause on `Unknown` OCR (`src/monitor.rs`):** Added `healthy_session_can_reset_without_active_hud()` (120s continuous running with zero error/loading-stall OCR) so minimalist/non-English experiences reset `consecutive_failures` cleanly.

### Android APK — Permissions, Intent Scoping & False Positives
- [x] **Request `POST_NOTIFICATIONS` at runtime on Android 13–15 (`MainActivity.kt`):** Added runtime permission request on API 33+ and surfaced Notifications status in the readiness card.
- [x] **Remove unscoped launch fallback (`RejoinEngine.kt`, `MainActivity.kt`):** Removed unscoped `Intent(Intent.ACTION_VIEW, ...)` fallback so launches remain strictly scoped to `cfg.packageName`; added `isPackageInstalled()` check in `btnTestRejoin`.
- [x] **Remove bare `"disconnected"` rule (`ConfigStore.kt`, `updates/rules.json`, `GitHubUpdater.kt`):** Replaced bare `"disconnected"` with explicit Roblox modal phrases, migrated cached `< v5` rules, and bumped `updates/rules.json` to `rules_version: 5`.

---

## Phase 1 — High-Impact Reliability Fixes by Runtime Type (P1)

### 1. Android APK (`android/`)
- [x] **Non-English App Info Force Stop (`AppResetHelper.kt`):** Added locale-independent Android Settings resource ID matching (`force_stop_button`, `right_button`, `button3`, `button1`) with `FORBIDDEN_ACTION_WORDS` guards preserved.
- [x] **Multi-display root OCR fallback (`ScreenOcrHelper.kt`, `RootHelper.kt`):** Passed `displayId` into `RootHelper.captureScreenToCache()` (`screencap -d <displayId>` with safe fallback).
- [x] **Eliminate update concurrency & rotation abort (`MainActivity.kt`):** Serialized `runUpdateCheck()` and `resumePendingUpdateIfPermitted()` through an application-scoped `updateScope` + `activeUpdateJob`.
- [x] **Clean up cancelled download partials (`GitHubUpdater.kt`):** Deleted `stagedFile` on `CancellationException` so cancelled downloads never leave orphan APKs in cache.
- [x] **Shrink 45.36 MB APK below safe margin (`android/app/build.gradle.kts`, `proguard-rules.pro`):** Enabled `isMinifyEnabled = true` and `isShrinkResources = true` with keep rules for `com.hohohub.rejoiner.**`, `libsu`, `RootBeer`, and ML Kit.

### 2. Windows PC + MuMuPlayer (`src/monitor.rs`, `src/mumu.rs`, `src/webhook.rs`, `src/control.rs`, `src/update.rs`)
- [x] **Unblock multi-VM monitor loop (`src/commands.rs`, `src/mumu.rs`):** Added non-blocking background VM connect/reconnect workers (`MumuBackend::new_for_monitor`) so a booting/hung VM never freezes other VMs or `Ctrl+C`/`rejoiner stop`.
- [x] **Make Discord webhooks non-blocking & per-account (`src/monitor.rs`, `src/webhook.rs`):** Keyed all deduplication by `runtime.target.name` and moved webhook POSTs onto a bounded background worker thread.
- [x] **Harden Windows `control.json` against ephemeral port reuse (`src/control.rs`):** Persisted monitor `pid` and verified Windows process liveness (`OpenProcess` / `GetExitCodeProcess`) before treating a port as active or sending the stop token.
- [x] **Fix silent Windows self-update failures (`src/update.rs`):** Added `Move-WithRetry` lock-contention retries and `update.log` failure diagnostics to `apply-update.ps1`.

### 3. Android Termux — Non-Root (`src/adb.rs`, `src/ocr.rs`)
- [x] **Auto-reconnect Wireless Debugging mid-session (`src/adb.rs`):** Added `run_idempotent()` mid-session TCP reconnect for `host:port` endpoints and `shell_once()` for non-idempotent launches.
- [x] **Support HDR / 10-bit `screencap` formats (`src/ocr.rs`):** Added `RGBA_1010102` (43) and `RGBA_FP16` (22) raw screencap luminance decoding with unit tests.
- [x] **Guard Display 0 fallback on multi-display ADB (`src/adb.rs`):** Refused to screenshot Display 0 when Roblox is on a secondary logical display whose physical ID could not be mapped.

### 4. Android Termux — Rooted (`src/platform.rs`, `src/config/wizard.rs`, `src/doctor.rs`)
- [x] **Run `am start` and `pm` cleanly under root (`src/platform.rs`):** Routed `launch_target`, `is_package_installed`, and `installed_roblox_packages` through `run_privileged` (clearing `LD_LIBRARY_PATH`/`LD_PRELOAD`) when root is active.
- [x] **Suppress false non-root warnings for rooted users (`src/config/wizard.rs`):** Gated non-root ADB banners in `run_setup()` and `run_menu()` behind `!platform::can_use_root_shell()`.
- [x] **Fix `can_use_root_shell()` 3s permanent-false cache (`src/platform.rs`, `src/doctor.rs`):** Raised `su` check timeout to 12s, latched `true` permanently with a 15s negative TTL, and unset `LD_LIBRARY_PATH`/`LD_PRELOAD` in `doctor.rs --check-root`.
- [x] **Validate numeric PIDs in `running_packages()` (`src/platform.rs`):** Added strict `has_numeric_pid()` validation.

### 5. Shared CLI Monitor Termination (`src/monitor.rs`)
- [x] **Exit cleanly when all enabled targets are terminally stopped (`src/monitor.rs`):** Exit monitor loop (writing `running: false`) once all enabled targets are terminally stopped/unavailable, and stop Roblox/MuMu consistently on `>5 recoveries in 15m`.

---

## Phase 2 — Hardening, Leaks & Cross-Mode Parity (P2)

### Android APK Hardening
- [x] **Reset loading-stall timer on screen-off (`RejoinAccessibilityService.kt`):** Cleared `loadingScreenSinceMs` and `consecutiveLoadingScans` when `!isScreenInteractive()`.
- [x] **Fix HUD right-edge clamping (`StatusOverlayManager.kt`):** Clamped `x`/`y` against actual card/pill dimensions (`dp(236)` / `view.width`) so **Minimize** and **Stop** never drag off-screen.
- [x] **Sync HUD OCR sanitizer with live rules (`EventLogStore.kt`, `RejoinAccessibilityService.kt`, `GitHubUpdater.kt`):** Added dynamic rule sync (`updateDynamicUnsafeTokens`) plus loading/code markers.
- [x] **Tighten APK webhook client (`RejoinEngine.kt`):** Drained/closed response streams before `disconnect()` and enforced full URI validation (`userInfo`, `port`, `query`, `fragment`, path regex).
- [x] **Fix URL query & zero-ID edge cases (`ConfigStore.kt`, `RobloxApi.kt`):** Parsed exact query param names in `extractPublicGamePlaceId()` and rejected all-zero Place IDs in both `ConfigStore` and `RobloxApi.verifyPlaceId()`.
- [x] **Tighten Settings matcher & recycle window handle (`AppResetHelper.kt`, `RejoinAccessibilityService.kt`):** Replaced broad `pkg.contains("settings")` with explicit OEM allowlist and recycled `AccessibilityWindowInfo` on API 30–32.
- [x] **Defer update throttle & align UI state (`GitHubUpdater.kt`, `MainActivity.kt`):** Deferred `recordUpdateCheckMs()` until UpToDate or verified download, reflected revoked Accessibility in `refreshStatus()`, and aligned Place ID regex to `^(?!0+$)[0-9]{1,20}$`.

### Rust CLI Hardening & Resource Leaks
- [x] **Clean up probe temp files on exit (`src/monitor.rs`):** Added `cleanup_owned_temp_screenshots()` on shutdown.
- [x] **Eliminate 100ms battery busy-poll in Unix `ControlServer` (`src/control.rs`):** Replaced non-blocking `sleep(100ms)` loop with blocking `accept()` woken on `Drop`.
- [x] **Bound `tesseract --list-langs` with a timeout (`src/ocr.rs`):** Routed through `command::run` (5s timeout).
- [x] **Clean up `MumuBackend` transport & output (`src/mumu.rs`):** Preserved cached ADB transport on OCR errors, added `mumu::stop_quiet()` for monitor use, and expanded `find_cli()` discovery.
- [x] **Handle deleting the last enabled account gracefully (`src/config/wizard.rs`, `src/commands.rs`):** Auto-enabled the first remaining account when deleting the sole enabled profile while disabled profiles remain.
- [x] **Fix `parse_public_place_id` private-link check (`src/config/validate.rs`):** Rejected `linkCode=` and `code=` query params.
- [x] **Zeroize in-memory secrets (`src/webhook.rs`, `src/control.rs`):** Wrapped webhook URL and control tokens in `Zeroizing`.
- [x] **Cap `doctor` report growth & humanize logs (`src/doctor.rs`, `src/monitor.rs`):** Pruned `device-report-*.json` to latest 10 and formatted `rejoiner.log` with `YYYY-MM-DD HH:MM:SS UTC` timestamps.
- [x] **Harden `parse_foreground_package()` (`src/adb.rs`):** Preferred explicit `pkg/activity` component tokens before colon-prefixed metadata.
- [x] **Achieve CLI ↔ APK rule & updater parity (`src/login_state.rs`, `src/update.rs`):** Synced kick/crash phrases and deferred `record_check(paths)` until after check/download completes.

### Installers & Build Scripts Hardening
- [x] **Enforce HTTPS-only redirects (`install.sh`, `src/update.rs`):** Added `--proto '=https' --tlsv1.2` in `install.sh` and checked final `https://` URLs after redirects in `src/update.rs`.
- [x] **Harden `install-windows.ps1`:** Added `$ProgressPreference = 'SilentlyContinue'`, `-UseBasicParsing`, and `-TimeoutSec`.
- [x] **Fix build script hazards (`scripts/build-release.ps1`, `scripts/build-apk-wsl.sh`):** Preserved sibling artifacts on `-WindowsOnly`/`-AndroidOnly` and switched `build-apk-wsl.sh` to `mktemp -d`.

---

## Phase 3 — Dead Code, Junk & Documentation Cleanup (P3)

- [x] **Delete dead `click_labels` pipeline:** Removed `click_labels` / `DEFAULT_CLICK_LABELS` / `rules_click_labels` from `updates/rules.json`, `ConfigStore.kt`, and `GitHubUpdater.kt`.
- [x] **Remove stale Rust lint suppressions:** Cleaned up obsolete `#[allow(dead_code)]` / `#[cfg_attr(not(windows), allow(dead_code))]` in `src/device.rs`, `src/adb.rs`, and `src/command.rs`.
- [x] **Remove dead installer assignment:** Removed unused initial `$AssetName` in `install-windows.ps1`.
- [x] **Sync `uninstall.sh` with `src/uninstall.rs`:** Broadened `pgrep` and added cleanup of legacy `~/.hoho-rejoiner-*` and `$PREFIX/bin/.rejoiner.{rollback,new}.*` files.
- [x] **Clean up Android XML/resources:** Renamed `notification_channel` to `"Monitoring status"` and removed conflicting `paddingBottom` on `statusText`.
- [x] **Sync docs & CLI help text:** Aligned `src/cli.rs` `TargetCommands::Add` doc, added Error Code `278` to `docs/INSTALLATION.md`, and aligned Windows `data_dir` in `docs/STORAGE.md`.

---

## Phase 4 — Verification & Release Gate (`v0.1.5` / APK `v0.6.8`)

- [x] **Automated static & unit checks:** Passed `cargo fmt --check`, `cargo test --locked` (151/151), `cargo clippy --locked --all-targets -- -D warnings` (Windows & `aarch64-linux-android`), `bash -n` on all `.sh` scripts, and PowerShell AST checks on all `.ps1` scripts.
- [x] **Release APK build & size check:** Built minified release APK in WSL (`scripts/build-apk-wsl.sh`, ~40.4 MiB with R8 + resource shrinking), verified `apksigner` cert, confirmed 0 Kotlin warnings, and ran `wsl --shutdown`.
- [x] **Live end-to-end verification (1 MuMu VM at a time, `wsl --shutdown` beforehand):**
  - [x] **1. Android APK (`v0.6.8`, minified R8):** Verified Android 15 Accessibility binding, ML Kit OCR runtime initialization/scans, notification + overlay readiness, immediate Roblox launch, crash recovery (`1/5 in 15m`), and clean HUD teardown on Stop.
  - [x] **2. Windows + MuMuPlayer (`v0.1.5`):** Verified `doctor`, `validate`, `search`, `verify`, `mumu list`, `test`, `update`, `login status`, `stop`, and force-stop recovery stress on VM0.
  - [ ] **3. Non-Root & Rooted Termux (`v0.1.5`):** Live Termux regression spot-checks on-device (baseline verified in `v0.1.4`; `v0.1.5` unit tests + Android `aarch64` clippy passed).
- [x] **Publish & clean up:** Bumped versions (`0.1.5` / `0.6.8`), tagged & published GitHub Release `v0.1.5` with all 6 binaries + verified 6/6 `SHA256SUMS.txt` digests, enabled `updates/stable.{json,env}`, synced user docs, and deleted local `dist/`.

---

## Optional Future Enhancements (Post-`v0.1.5` / `v0.6.8`)

- [ ] **Multi-display Floating HUD Attachment (`StatusOverlayManager.kt`):**
  - **Context:** Currently `StatusOverlayManager` attaches the floating status HUD to `Display.DEFAULT_DISPLAY` (Display 0). On normal phones this works seamlessly because Roblox runs on Display 0, but on multi-display environments like **MuMuPlayer 12** or **Samsung DeX** (where Roblox runs in a secondary virtual display such as `displayId=2`), the HUD renders on Display 0 instead of over Roblox's tab.
  - **Planned approach (when needed, e.g. `v0.6.9+`):** Pass Roblox's active `displayId` from `RejoinAccessibilityService` into `StatusOverlayManager`, resolve the target `Display` via `DisplayManager.getDisplay(displayId)`, obtain a display-scoped `WindowManager` via `service.createDisplayContext(targetDisplay).getSystemService(WINDOW_SERVICE)`, and automatically detach/re-attach if Roblox moves to a new virtual display after a relaunch (keeping `displayId == 0` behavior unchanged on phones).
