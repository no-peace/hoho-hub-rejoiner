# Changelog

## Hoho Rejoiner v0.2.2 — Native LDPlayer Support (Windows CLI v0.2.2 + Android APK v0.6.16) - 2027-01-02

- **Native LDPlayer Controller (`src/ldplayer.rs`, `src/adb.rs`, `src/cli.rs`, `src/commands.rs`, `src/monitor.rs`, `src/doctor.rs`, `src/config/*`):**
  - Auto-discovers `ldconsole.exe` / `dnconsole.exe` (LDPlayer 14, 9, 4, 3.0, `PATH`, or `HOHO_LDPLAYER_CLI`) and auto-falls back to LDPlayer's bundled `adb.exe`.
  - Parses `ldconsole.exe list2` output (preserving commas in VM titles, both 7-column and 10-column formats) and deterministically resolves each VM's ADB serial (`emulator-(5554 + 2*index)` / `127.0.0.1:(5555 + 2*index)`).
  - Added `rejoiner ldplayer list`, `rejoiner ldplayer start <vm_index>`, `rejoiner ldplayer stop <vm_index>`, and `rejoiner target ldplayer <account> <vm_index|clear>` (mutually exclusive with MuMu and fixed ADB serials, with per-VM package uniqueness supporting cloned Roblox packages).
  - Full lifecycle parity with MuMuPlayer: non-blocking background VM boot/reopen (`◌ REOPENING VM`), automatic VM restart after 3 consecutive launch failures, terminal VM shutdown via `ldplayer::stop_quiet` on bans/3 kicks/recovery-limit stops, default emulator auto-assignment fallback when MuMu is absent, `LDPlayer` checks in `rejoiner doctor`, read-only `rejoiner login status` (classifying `com.ldmnq.launcher3` as `Home`), and an interactive `[L] Assign LDPlayer VM` Cyber-HUD picker in **Manage Accounts**.
- **Android APK (`v0.6.16`, carried forward):** Staggered multi-clone launch queue, Freeform clone tiling, per-clone monitoring/OCR cropping/recovery, and Noka (`roblox://`) clone auto-detection.

## Hoho Rejoiner v0.2.1 — Multi-Package & Clone Account Support (Android APK v0.6.15)

- **Multi-package & cloned Roblox support (CLI & APK):** Allow multiple distinct cloned Roblox packages (MT Manager, App Cloner, APK Editor) on the same MuMu VM, ADB device, or phone — each with its own Place ID, game URL, or private-server link.
- **3-tier clone launch fallback everywhere:** Retries explicit `<pkg>/com.roblox.client.ActivityProtocolLaunch` and `<pkg>/<pkg>.ActivityProtocolLaunch` components when implicit `roblox://` intent filters are stripped (Windows ADB, Non-Root Termux, Root Termux, and Android APK).
- **Zero clone ping-pong (CLI):** Added `foreground_package` tracking so `Backgrounded` checks never force-stop a sibling monitored clone in the foreground on the same device.
- **Auto-detect clones & HUD polish (CLI):** `Manage Accounts -> Add account` scans connected devices for installed Roblox/clone packages with `ROBLOX` / `CLONE` badges and custom input; the Monitor HUD appends a compact package suffix on cloned accounts.
- **Android APK Obsidian Clone Manager (`v0.6.15`):** Added `ACTION_MAIN` / `CATEGORY_LAUNCHER` `<queries>` visibility, backwards-compatible `profiles_json` storage, single-OCR round-robin multi-clone monitoring, inline Obsidian clone cards (`ON`/`OFF` pill, `Installed`/`Missing` tag, per-clone `Test` / `Edit` / `✕`), and a dark Add/Edit Clone sheet with one-tap detected clone chips.

## Hoho Rejoiner v0.2.0 (CLI v0.2.0 + Android APK v0.6.14) - 2026-12-30

### Rust CLI (`v0.2.0` - Windows x64 + Android/Termux)

- **Game-Agnostic Roblox Engine `logcat` Detection & Autonomous Live Game Title Display (`src/roblox_logcat.rs`, `src/roblox_api.rs`, `src/device.rs`, `src/adb.rs`, `src/platform.rs`, `src/mumu.rs`, `src/monitor.rs`, `src/commands.rs`):**
  - Replaced game-specific OCR gameplay heuristics with authoritative Roblox engine `logcat` lifecycle parsing (`parse_roblox_logcat_info()`), confirming `InExperience` (`Replicator created`, `Assigned peer id`, `Connection accepted`, `onSessionHeartbeat`), `Joining` (`launchUGCGameInternal`, `stage:UGCGame`, `! Joining game`), `HomeScreen` (`stage:LuaApp`, `leaveUGCGameInternal`), and `Disconnected` (ignoring `CreatorOutput` and chat/presence `SignalR` sockets).
  - Extracted the live `place_id` and `universe_id` directly from Roblox's native engine logs (`! Joining game '...' place <id>` and `GameJoinLoadTime`) and resolved real experience titles via Roblox's public Games API (`resolve_place_name_cached()`) — never copying saved config names into the live `EXPERIENCE` column.
  - Added OS-level foreground classification (`classify_foreground_label()`) and `SessionProbe` across Windows MuMu/ADB, Non-Root Termux ADB, and Root Termux so the monitor `EXPERIENCE` column and `rejoiner login status` show the live progression cleanly: `VM starting...` -> `Home` -> `Roblox` / `Roblox (Home)` -> `Joining <Game>...` -> `<Live Detected Game>`.
  - Visual OCR now serves strictly as an error/auth modal safety net (`Error 277/267/268`, Login, CAPTCHA) that can never downgrade an engine-verified live experience.
- **Multi-VM Startup Queue, Live HUD Controls & Offline Network Guard (`src/monitor.rs`, `src/config/schema.rs`, `src/config/validate.rs`, `src/config/wizard.rs`):**
  - Added configurable `launch_stagger_seconds` (Setup Step 7, default `15s`) with `LaunchQueue` so multi-VM cold starts stagger cleanly and release the slot early once `Replicator created` confirms entry.
  - Added interactive live Monitor HUD controls (`↑/↓` select account, `P` pause/resume, `G` live game switcher, scrolling viewport for large account lists, `QUEUED` / `PAUSED` telemetry chips).
  - Added `NetworkReachabilityCache` guard so host network outages pause recovery in `waiting for network` (`! NO NET`) without burning the 5-in-15m recovery budget.
- **Verification & Live Testing:**
  - Passed `cargo fmt --check`, Windows & WSL `aarch64-linux-android` `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (**189 passed, 0 failed**).
  - Live-verified on MuMu Android 15 (VM 0 & VM 3): cold VM boot (`VM starting...` -> `Home` -> `Roblox` -> live-detected `[FREE 🎁] Blox Fruits` and `Steal An Egg`), `Roblox (Home)` (`stage:LuaApp`), backgrounded crash (`Home`), hard crash (`am force-stop`, 2s relaunch), and live Error 277 disconnect recovery (`iptables DROP`, 36s relaunch).

### Android APK (`v0.6.14`, `versionCode = 20`)

- **Offline Network Guard (`AndroidManifest.xml`, `RejoinAccessibilityService.kt`):**
  - Added `android.permission.ACCESS_NETWORK_STATE` and `isNetworkAvailable()` (`ConnectivityManager` `NET_CAPABILITY_INTERNET` + `NET_CAPABILITY_VALIDATED`) before `performDisconnectRecovery()` so offline devices pause in `"Waiting for network…"` instead of burning the 5-in-15m recovery budget.
- **Release-Signed & Verified Live:** Built with persistent release keystore, non-root only, `-dontobfuscate`, live-verified on MuMu Android 15 (auto-launch in 3s, Obsidian Floating HUD + notification, 38.3 MB Total PSS).

## Hoho Rejoiner v0.1.9 (CLI v0.1.9 + Android APK v0.6.13) - 2026-12-26

### Rust CLI (`v0.1.9` - Windows x64 + Android/Termux)

- **OS-Level Zombie / Backgrounded Crash Detection (Zero OCR Hardcoding):**
  - Added explicit `LoginState::Backgrounded` (`"Not in foreground (crashed or backgrounded)"`) in `src/login_state.rs` and wired its status/warning output into `rejoiner login status` (`src/commands.rs`).
  - Added `AdbBackend::find_active_display()` and `classify_display_presence()` (`src/adb.rs`, shared with rooted local mode in `src/platform.rs`) so `login_state()` verifies Android `ActivityManager` / `WindowManager` foreground presence **before** running OCR - catching crashes (such as native crashes after repeated server-hopping on MuMu) that destroy the Roblox Activity/Window while leaving a cached or zombie background PID alive.
  - Runs the lightweight OS-level display check on every session probe interval **even when OCR is disabled** (`ocr_engine = "off"`), while keeping `experience = "not checked"` on normal `Unknown` states when OCR is off.
  - **Fail-closed false-positive guards:** Returns `LoginState::Unknown` (never triggering a relaunch) when `dumpsys` is unreadable/empty or when a transient Android system UI is in the foreground (`com.android.settings`, `com.android.settings.*` including MuMu Android 15's `com.android.settings.root`, permission controllers, package installers, `com.android.systemui`, or `com.hohohub.rejoiner`).
  - **Monitor recovery & safety limits (`src/monitor.rs`):** Added `backgrounded_checks` tracking with a `20s` startup grace window (`BACKGROUNDED_STARTUP_GRACE`) and `2`-scan confirmation (`required.max(2)`). Once confirmed, performs a clean `am force-stop` (killing the stale/zombie PID) followed by a fresh package-scoped launch, emits an activity log entry + Discord webhook alert (`"Roblox background crash - restarted"`), stays bounded by the rolling `>5` recoveries in 15 minutes cap, never resets `consecutive_failures` while `Backgrounded`, and resets `backgrounded_checks` across kick recovery, VM transitions/restarts, and device errors.
  - **Long-session `dumpsys` truncation protection (`src/adb.rs`, `src/platform.rs`):** Updated `foreground_package()`, `find_active_display()`, and `local_foreground_package()` to run `grep`-filtered `dumpsys activity activities` and `dumpsys window` queries first (falling back to unfiltered `dumpsys` only if needed), preventing bloated activity stacks after heavy server-hopping from exceeding stdout capture caps.
  - **Zombie / dead process filtering (`src/process.rs`):** Updated `process_list_contains()` to inspect `ps -A`'s `S` / `STAT` column when present and ignore `Z` (zombie/defunct) and `X` (dead) processes.
  - **Multi-display `rejoiner login status` fix (`src/commands.rs`):** Removed the redundant foreground pre-skip so `rejoiner login status` accurately reports `Backgrounded` on crashes and still inspects Roblox on secondary MuMu Android 15 displays when another tab (such as Settings) is focused.

- **Automatic MuMu VM Reopen on VM Crash / Close (`src/mumu.rs`, `src/monitor.rs`):**
  - Fixed a mid-shutdown race in `ensure_instance_ready()` where a VM that finished closing after the initial `mumu-cli info` check was never relaunched: the polling loop now checks `!current.player_started` on every iteration, disconnects any stale ADB endpoint, and invokes `mumu-cli.exe control --vmindex <id> launch` immediately (retrying every `30s` via `should_request_vm_launch()` if the VM stays stopped, while respecting `mumu_auto_start = false`).
  - Upgraded `MumuBackend::with_backend()` background reconnect workers from `45s` to the full `STARTUP_TIMEOUT` (`300s`) and added an explicit `reopening: bool` state in `MumuConnectionState::Connecting` (`"MuMu VM <id> connection lost; reopening/reconnecting in the background..."`).
  - Added the `"reopening VM"` (`◌ REOPENING VM`) HUD badge, one-time activity log + `rejoiner.log` entry, and Discord webhook alert (`"MuMu VM closed/crashed - reopening"`) without burning `consecutive_failures` during VM boot.
  - Once a reopened or restarted MuMu VM comes back online (`is_process_running` succeeds with `alive == false`), the monitor logs `"MuMu VM is back online - resuming monitoring"`, clears stale loading/recovery timers, and sets `launch_on_start = true` so Roblox launches **immediately** on the first tick with zero absence hysteresis delay.

- **Verification & Live Testing:**
  - Passed `cargo fmt --check`, Windows & WSL `aarch64-linux-android` `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` (**181 passed, 0 failed**, including unit tests for `classify_display_presence`, `com.android.settings.root`, `ignores_zombie_and_dead_processes`, `backgrounded_auto_rejoin_requires_two_scans_past_startup_grace`, `should_request_vm_launch`, and `reopening VM` transitions).
  - Live-verified end-to-end on MuMu Android 15 (VM 0): cached/zombie Roblox PID detection (`Backgrounded` on launcher vs. fail-closed `Unknown` on `com.android.settings.root`), live zombie auto-recovery (`force_stop` + fresh PID), live hard-crash recovery (`am force-stop`), and live mid-session VM close (`mumu-cli shutdown`) → automatic VM reopen → immediate Roblox relaunch in 18 seconds.

### Android APK (`v0.6.13`, `versionCode = 19`) - Full Obsidian UI Redesign
- **Obsidian Instrument Panel UI (`colors.xml`, `themes.xml`, `activity_main.xml`, `MainActivity.kt`, 12 custom drawables):**
  - Replaced stock `DarkActionBar` + purple styling with a `NoActionBar` Obsidian dark theme (`#0A0D14` canvas, `#111622` cards, `#171E2E` inputs, `#080B10` recessed console wells, single `#0EA5E9` / `#38BDF8` Hoho Cyan accent, matched dark status and navigation bars) with zero new dependencies.
  - Added a top Hero Control Card featuring the Hoho logo squircle badge, live status pill (`● ACTIVE` / `◌ WAITING` / `○ PAUSED`), compact monospace target/speed summary, and a full-width primary **Start / Stop monitoring** button (cyan ↔ crimson).
  - Upgraded System Readiness with a status badge (`ALL READY` / `READY` / `SETUP NEEDED`), clean monospace status panel, color-tinted next-step callout, dynamic `✓` permission buttons, and auto-hiding Android 13–15 restricted-setting hint once Accessibility is enabled.
  - Replaced plain preset buttons with a segmented **Fast / Balanced / Low RAM** selector + compact **2×2 monospace metric grid**, replaced raw checkboxes with `SwitchMaterial` toggles, paired **Save settings** and **Test rejoin now** side-by-side, and moved logs into a recessed dark Activity Console.
- **In-App Hoho-Branded Toast Banner (Zero System Android-Icon Toasts):**
  - Replaced all 17 system `Toast.makeText(...)` calls in `MainActivity.kt` (such as `"Loaded Fast preset - tap Save settings to apply."`) with an animated in-app floating banner (`inAppToastCard`) showing `@drawable/hoho_logo`, semantic border/surface tinting (`INFO`, `SUCCESS`, `WARN`, `ERROR`), slide/fade animation, and tap-to-dismiss.
- **Redesigned Floating Status HUD (`StatusOverlayManager.kt`):**
  - Upgraded the expanded HUD card (`248dp`) to an Obsidian translucent glass panel (`#EB0E1420`) with a live state-tinted border, Hoho logo badge, colored uppercase state pill (`LIVE` / `FIX` / `BOOT` / `WAIT` / `ALERT`), crisp Minimize/Stop buttons, and a recessed dark monospace log well; upgraded the minimized pill to a sleek Obsidian capsule with state-colored glow and uppercase tag.
- **Branded System Notifications (`RejoinAccessibilityService.kt`, `UpdateInstallReceiver.kt`, `ic_stop_square.xml`):**
  - Added Hoho Cyan accenting (`#0EA5E9`), `Hoho Hub` subtext, `ic_stat_hoho` small icon, `hoho_logo` large icon, and a custom vector square stop icon (`ic_stop_square.xml`).
- **Release-Signed & Verified Live:** Built with persistent release keystore, non-root only, `-dontobfuscate`, `updates/rules.json` (`rules_version: 6`), and live-verified on MuMu Android 15 (`versionCode=19`, 25.4 MB Total PSS, zero `AndroidRuntime` errors).

## Hoho Rejoiner v0.1.8 / Android APK v0.6.12 - 2026-12-26

- **Android APK `v0.6.12` (`versionCode = 18`) - Non-Root Only & Detection Parity:**
  - **Removed all root support:** Deleted `RootHelper.kt` and stripped `libsu`, `jitpack.io`, root UI controls/checkboxes, root force-stop, root screencap fallback, silent root installs, and legacy root references across `android/` (`ConfigStore.kt` automatically removes any legacy `use_root` preference). Kept `REQUEST_INSTALL_PACKAGES` SHA-256 verified in-app updates, the draggable Floating Status HUD, and Hoho Hub branding/logo intact.
  - **R8 & Play Protect transparency:** Updated `android/app/proguard-rules.pro` with `-dontobfuscate` while keeping R8 code and resource shrinking active.
  - **Expanded disconnect rules (`updates/rules.json`, `rules_version: 6`):** Added Error Code `256` and expanded disconnect codes (`257`, `260–262`, `269`, `271`, `274`, `276`, `291`, `292`, `769`, `772`), `"lost connection due to"`, short-modal `"disconnected"` + `"leave"` / `"unknown error"` matching, and corresponding `EventLogStore` OCR-unsafe token guards.
  - **Home-screen & Roblox-VNG auto-rejoin:** Added 2-scan confirmation (`required.max(2)`) recovery when Roblox drops back to the Home/Charts screen or displays Roblox-VNG migration prompts past cold-launch grace (bounded by the rolling `>5` recoveries in 15 minutes cap).
- **Rust CLI `v0.1.8` - Tester Feedback Fixes:**
  - **Disconnect detection & Windows dark-modal OCR (`src/login_state.rs`, `src/ocr.rs`):** Expanded `DISCONNECT_CODES` (`256`, `257`, `260–262`, `269`, `271`, `274`, `276`, `291`, `292`, `769`, `772`), added `"lost connection due to"` and word-bounded short-modal `"disconnected"` + `"leave"` / `"unknown error"` matching, and added a center-cropped 2× upscaled contrast-inverted retry pass (`prepare_dark_modal_bgra` + `recognize_dark_modal_retry`) whenever raw WinRT OCR classifies as `Unknown`.
  - **Home-screen auto-rejoin (`src/login_state.rs`, `src/commands.rs`, `src/monitor.rs`):** Added `LoginState::HomeScreen` with word-bounded `"charts"` and Roblox-VNG popup guards, plus 2-scan auto-rejoin past the 20s startup grace window (never resetting `consecutive_failures` while on Home).
  - **Launch reliability & non-blocking MuMu VM auto-restart (`src/adb.rs`, `src/mumu.rs`, `src/device.rs`, `src/monitor.rs`):** Raised ADB launch timeout to `20s`, added explicit `ActivityProtocolLaunch` fallback for cloned packages on `unable to resolve intent`, surfaced safe sanitized failure reasons without leaking private links, cleared cached ADB transports only on actual transport/timeout errors, and added non-blocking background MuMu VM auto-restart (`mumu-cli.exe control --vmindex <id> restart`, with `stop_quiet` + `ensure_instance_ready` fallback) after 3 consecutive launch failures (max 1 auto-restart per 30 minutes per VM).
  - **Windows binary metadata:** Updated `Cargo.toml`, `Cargo.lock`, and `assets/windows/hoho_rejoiner.rc` to `0.1.8`.

## Android APK v0.6.11 - 2026-12-26

- **Removed Floating-Window Roblox / Freeform Launch Mode (`versionCode = 17`):**
  - Removed the `Prefer launching Roblox in a floating window (Freeform devices)` checkbox, `ActivityOptions.setLaunchBounds()` / `defaultFloatingBounds()` launch logic, `isWindowFloating()` tracking, `State.FLOATING`, and floating-window-specific `takeScreenshotOfWindow` / window-bounds OCR cropping (`activity_main.xml`, `ConfigStore.kt`, `MainActivity.kt`, `RejoinEngine.kt`, `RejoinAccessibilityService.kt`, `ScreenOcrHelper.kt`, `StatusOverlayManager.kt`).
  - Kept the draggable, minimizable **Floating Status HUD** (`Show on-screen status HUD`) and modal center-crop OCR intact.
- **Play Protect Footprint, APK Size & Runtime Optimizations:**
  - Dropped `com.scottyab:rootbeer-lib` (4-ABI `libtoolChecker.so` native library) and all 12 root-manager `<queries>` package declarations from `AndroidManifest.xml`, replacing the heuristic indicator check in `RootHelper.kt` with a lightweight pure-Kotlin check.
  - Restricted packaged resources to English (`resourceConfigurations += listOf("en")`), excluded debug/tooling metadata from APK packaging, and tightened `proguard-rules.pro` (`-keepnames`) so R8 shrinks unused internal code while preserving readable class names.
  - Moved `takeScreenshot()` buffer conversion off the main thread onto a dedicated daemon executor and fused center-crop + downscale into a single `Bitmap` allocation (`ScreenOcrHelper.kt`).
  - Added volatile in-memory caching in `ConfigStore`, single-pass error-code extraction, shared `StringBuilder` tree collection, and state-change-gated display IPC in `RejoinAccessibilityService.kt`, deduplicated `AppResetHelper.collectSettingsRoots()` by window ID, reused `SimpleDateFormat` in `EventLogStore.kt`, and precompiled hot-path regexes.
  - Added `[profile.release]` (`lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`) to `Cargo.toml` for leaner future CLI release binaries.

## Hoho Rejoiner v0.1.7 / Android APK v0.6.10 - 2026-12-26

- **License (`MITNC-1.0`):**
  - Updated `LICENSE` (and `README.md`) to the **MIT + NO CLAUDE License (`MITNC-1.0` / `LicenseRef-MITNC-1.0`)**.
- **Unified Hoho Hub Branding & Icons (All Tools):**
  - Added canonical `assets/hoho_logo.png` (512×512) and multi-resolution `assets/hoho_logo.ico` (16–256px) plus centered logo headers in `README.md` and `android/README.md`.
  - **Windows CLI (`rejoiner.exe`):** Added `build.rs` + `assets/windows/hoho-hub-rejoiner.rc` (supporting both MinGW `windres` and MSVC `rc.exe`) to embed the Hoho Hub application icon and Windows `VERSIONINFO` metadata directly into `rejoiner.exe`.
  - **Android APK (`v0.6.10`, `versionCode = 16`):** Replaced launcher icons across all 5 densities (`mdpi`–`xxxhdpi`) with Hoho Hub adaptive (`ic_launcher_foreground.png` + `#1B1926` background), legacy rounded-square (`ic_launcher.png`), and round (`ic_launcher_round.png`) icons; added the Hoho Hub logo to the `MainActivity` header, the Floating Status HUD header & minimized draggable pill, and active/update notifications (`ic_stat_hoho.xml` small status-bar icon + full-color `hoho_logo` large icon).

## Hoho Rejoiner v0.1.6 / Android APK v0.6.9 - 2026-12-25

- **Language-Agnostic, Error-Code-First OCR (`src/login_state.rs`, `src/ocr.rs`, `RejoinAccessibilityService.kt`):**
  - Recognizes official Roblox error codes across locales (`267`/`600` → Ban, `268` → Kick, `264`/`266`/`270`/`272`/`273`/`275`/`277`/`278`/`279`/`517`/`529`/`1026` → Disconnect, `610` → Network Error) with localized label prefixes, universal `: <code>)` modal-footer matching, and a sparse non-Latin `<code>)` fallback (`< 3` ASCII words) for CJK/Thai/Arabic modals even with English-only OCR.
  - Hardened false-positive guards: pure-digit colon timestamp filter (ignores `1:277)` while accepting mixed alphanumeric OCR garble like `OUJV16KV1: 267)`) and strict word-boundary checks so HUD strings like `Barcode: 277`, `HP (277)`, and `Score: 268` never trigger recovery.
- **OCR Engine, Center-Crop & Windows Fallback Options (`src/ocr.rs`, `src/cli.rs`, `src/commands.rs`, `src/config/wizard.rs`, `src/doctor.rs`, `install-windows.ps1`):**
  - Added `rejoiner config ocr --engine <auto|windows|tesseract|off> --region <full|center>` and an interactive **Settings → OCR engine & scan region** submenu.
  - Added **modal-only center-crop** (`--region center`, middle 70% × 60%) via native WinRT `BitmapTransform` on Windows and pure-Rust raw-screencap slicing on Android/Termux to ignore corner chat and side HUDs.
  - Added automatic `tesseract.exe` fallback on Windows N/KN, LTSC, or stripped ISOs plus one-click `rejoiner config ocr --install-fallback` (`winget install --id UB-Mannheim.TesseractOCR`), live WinRT runtime vs. language-pack diagnostics in `rejoiner doctor`, and `--psm 11` → `--psm 6` retry + `HOHO_TESSERACT_LANGS` override on Android/Termux.
- **Android APK (`v0.6.9`, `versionCode = 15`) Multi-Display, Non-Root Reset & OCR Controls (`RejoinAccessibilityService.kt`, `AppResetHelper.kt`, `ScreenOcrHelper.kt`, `ConfigStore.kt`, `MainActivity.kt`):**
  - Added **Enable disconnect-screen OCR** (turn off for crash-only mode) and **Scan center modal area only** (70% × 60% crop, enabled by default) checkboxes in `MainActivity`.
  - Fixed Android 15 multi-display crash recovery deferral (capped unreadable-window deferral and display-scoped Settings focus checks) and non-root Error 277 App Info force-stop reliability (polling `waitAndClickForceStop` loop + 12s safety timeout + explicit logcat traces).

## Hoho Rejoiner v0.1.5 / Android APK v0.6.8 - 2026-12-23

- **CLI 0.1.5:** recovery-limit terminal stop, Windows control.json PID liveness, Zeroizing tokens, OnceLock root shell, multi-display and RGBA screencap OCR, HTTPS-only updater, Place ID validation, and installer script hardening.
- **Android APK 0.6.8 (versionCode 14):** minify and resource shrink on, package-scoped launches, HUD clamp, cancellation-safe updater, live rule sync, and signing-verified release APK.

## Hoho Rejoiner v0.1.4 / Android APK v0.6.7 - 2026-12-23

- **Rust CLI Audit Hardening & Bug Fixes:**
  - `monitor.rs`: Set `terminal_stopped = true` and included `"stopped (recovery limit)"` in `needs_attention()` and `process_alive_state()` so rolling 15-minute recovery stops stay stopped; prevented `session_recovery_until` from overwriting failed-recovery `"cooldown"` with `"rejoining"`; added `backend.force_stop()` fallback for Windows non-MuMu ADB terminal stops; cleared non-terminal `"paused"` after 25s healthy stability when OCR is disabled.
  - `commands.rs` & `config/wizard.rs`: Avoided calling `mumu::instances()?` when a targeted Windows profile already has `adb_serial`; allowed `start --all` on Android for the same package across distinct ADB devices; exited `run_menu()` cleanly after deleting the last account; fixed Windows/Android update completion flows, empty-target toggle guard, and `adb_serial` clear messages.
  - `platform.rs`, `login_state.rs`, `control.rs`, `adb.rs`, `validate.rs`, `ocr.rs`, `doctor.rs`, `uninstall.rs`, `roblox_api.rs`: Cached `can_use_root_shell()` via `OnceLock<bool>`; stripped `#fragment` when parsing `/games/<id>`; matched `"loading"` on word boundaries; cleaned up corrupt/truncated Windows `control.json`; verified numeric `first_pid` in ADB `is_process_running`; rejected all-zero Place IDs; applied contrast-stretched luminance inversion (`lum <= 90 -> 255`, `lum >= 180 -> 0`) in Android Tesseract OCR preprocessing so white-on-dark Roblox disconnect modals read cleanly over bright gameplay; checked `eng.traineddata` and suppressed non-root hints when rooted `su` works in `rejoiner doctor`; removed `EnableDelayedExpansion` from the Windows self-delete batch script (preserving `!` in paths); capped Roblox search queries at 128 characters.
- **Android APK (`v0.6.7`, `versionCode = 13`) Audit Fixes:**
  - `RejoinEngine.kt`: Truncates Discord webhook content before `JSONObject` escaping (safely escaping `\t` and control characters) and sets `allowed_mentions.parse = []`.
  - `GitHubUpdater.kt`: Enforces HTTPS after redirects, checks coroutine cancellation in `httpGetText`, and rethrows `CancellationException` in `httpGetText`, `syncLiveRules`, and `httpDownloadToFile`.
  - `StatusOverlayManager.kt` & `RejoinAccessibilityService.kt`: Reuses cached dot drawables instead of allocating per refresh and re-clamps HUD coordinates on screen rotation (`onConfigurationChanged`).
  - `MainActivity.kt`, `EventLogStore.kt`, `ConfigStore.kt`, `ScreenOcrHelper.kt`: Matched Accessibility services via `ComponentName.unflattenFromString`, surfaced validation errors on `Test rejoin now`, expanded `ocrUnsafeTokens` (`error 267/278/600`, `banned`, `you were kicked`, `please check your internet`), rejected all-zero Place IDs, and removed unused `constraintlayout`, `notification_text`, `ic_launcher_foreground`, and dead OCR scale fields.
- **Installers, Build Scripts & Docs:**
  - Fixed literal `` `n `` syntax error in `install-windows.ps1`, hardened `install.sh` / `uninstall.sh` / `scripts/build-*-wsl.sh` / `scripts/build-release.ps1`, removed stale `VERSION` and `docs/ROADMAP.md`, and synced all documentation.

## Android APK v0.6.6 + CLI recovery parity - 2026-12-22

- **CLI-Aligned Safety Limits & Auto-Stop (`RejoinAccessibilityService.kt`):**
  - Stops monitoring automatically, logs to `EventLogStore`, and sends a Discord webhook alert if Roblox relaunches **more than 5 times within 15 minutes** (across disconnects, kicks, loading stalls, and crashes) or is **kicked 3 times within 10 minutes** (`Error Code 268` / explicit kick text), in addition to immediate stop on explicit bans (`267` / `600`).
  - Rolling counters reset automatically when monitoring is stopped so fresh sessions start clean.
- **Rust CLI recovery parity (`src/monitor.rs`):**
  - Same rolling **>5 automatic recoveries in 15 minutes** guard across kick rejoins, disconnect/loading-stall recoveries, and process-absence cold launches. Exceeding the limit disables the target, logs an event, and sends a Discord webhook (`Recovery limit exceeded`).
- **Automatic Post-Update APK Cache Cleanup (`GitHubUpdater.kt`, `RootHelper.kt`, `UpdateInstallReceiver.kt`, `MainActivity.kt`):**
  - Ensures downloaded update APKs in `cacheDir/updates/` are always deleted immediately after install (including inside the root `pm install -r -S` shell command before process restart, in `try/finally` around `PackageInstaller.Session`, on `UpdateInstallReceiver` completion, and on app startup for any already-installed or stale APKs) so updates never waste device storage.

## Hoho Rejoiner v0.1.3 / Android APK v0.6.5 - 2026-12-22

- **Roblox Public API Game Search & Place ID Verification (`src/roblox_api.rs`, `RobloxApi.kt`, `src/config/wizard.rs`, `src/cli.rs`, `MainActivity.kt`):**
  - Search Roblox experiences by name without cookies or authentication (backed by Roblox's public Omni-Search API with a built-in offline popular-games fallback catalog).
  - Verify numeric Place IDs against Roblox's public Universes and Games APIs (showing official experience name and live player count, warning on invalid IDs, and falling back gracefully when offline).
  - **Android APK:** Added a debounced **Search Roblox games by name** bar with a scrollable suggestion list that auto-fills `Place ID` (and clears conflicting private links) on tap, plus a **Verify** button and live verification badge.
  - **Rust CLI:** Added `rejoiner search <query>`, `rejoiner verify <place_id>`, and interactive **`S. Search Roblox games by name`** + Place ID verification in `rejoiner setup`, `rejoiner target add`, and **Manage Games**.
- **Loading-Screen Stall Guard (`src/login_state.rs`, `src/monitor.rs`, `RejoinAccessibilityService.kt`):** Tracks sustained OCR loading screens (`joining server`, `connecting to server`, `loading data/map/assets`, `teleporting`, `please wait`) past `>= 90s` and automatically force-stops and relaunches Roblox fresh if an experience (such as Blox Fruits) hangs while loading.
- **Audit Hardening & Reliability:**
  - **Rust CLI:** POSIX shell-quoted ADB launch links (`&` query parameters in `accessCode`/`jobId`/share links), tightened URL metacharacter validation, `dumpsys window` fallback on truncated foreground output, multi-display `DisplayViewport` parsing, rooted Termux `su` detection when `/proc/1/status` is hidden, unique per-probe OCR temp files for `--all`, `force_stop == Ok(false)` guards, non-terminal `"paused"`/`"fixed"` recovery cleanup, per-key webhook deduplication, OCR checks in `rejoiner doctor`, and Windows updater/uninstaller rollback cleanup.
  - **Android APK:** Android 11+ cloned Roblox package visibility via `roblox://` intent fallback, persisted pending updates across process restarts, Error Code `278` rule (`rules_version: 4`), automatic monitoring stop on explicit experience bans (`267`/`600`), `WindowManager.currentWindowMetrics` floating detection, streamed root APK upgrades (`pm install -r -S`), notification fallback when BAL blocks install confirmation, and HUD rotation re-clamping.
  - **Installers & Docs:** Fixed duplicate asset validation in `install-windows.ps1`, added `*filename` checksum compatibility in `install.sh` and `install-windows.ps1`, respected `$XDG_*` in `uninstall.sh`, and cleaned UTF-8 BOM/mojibake encoding across documentation.

## Hoho Rejoiner v0.1.2 / Android APK v0.6.4 - 2026-12-22
- Docs: Clarify MuMu Root ≠ Termux/Magisk su; Windows recovery uses ADB `am force-stop` only (verified on MuMu Android 15).

- Login-state classification: Share one `DISCONNECT_MARKERS` list between Windows UI hierarchy and OCR paths (adds missing codes 266/272/278/279/529/1026 on UI dumps).
- Monitor terminal-stop messaging: Platform-specific pause states and webhook titles (`paused (force-stop failed)` on Android/Termux vs MuMu VM wording on Windows).
- Windows OCR availability: Probe `OcrEngine::TryCreateFromUserProfileLanguages` once instead of always reporting OCR as available.
- Tests: Run pure monitor helper unit tests on all targets (no longer gated behind `cfg(windows)`).
- Docs: Sync ARCHITECTURE versions; clarify `HOHO_MUMU_CLI` points at `mumu-cli.exe` only.
- Version file: Keep `VERSION` aligned with Cargo.toml (`0.1.2`).

## Hoho Rejoiner v0.1.1 / Android APK v0.6.4 - 2026-12-22

- Windows installer hardening: Validate required GitHub release assets before reading their download URLs.
- Windows self-updater lifecycle: Keep staged update files available until the detached replacement helper completes; the helper owns cleanup.
- Android CLI terminal-state handling: Do not report a successful force-stop when the backend returns false; surface an explicit unconfirmed stop result.
- Android application reliability: Use a single daemon webhook executor, make webhook downloads cancellable, reject insecure redirected download URLs, and accept valid rule sets without optional click labels.
- Release distribution: Refresh Windows x64 and Android CLI binaries for ARM64, ARMv7, x86 and x86_64, plus the release-signed Android APK v0.6.4.

All notable changes to Hoho Rejoiner are documented here.

## Android APK [0.6.3] - 2026-12-22

- **Full Force-Stop + Fresh Relaunch on Disconnect (`AppResetHelper.kt`, `RejoinAccessibilityService.kt`, `RejoinEngine.kt`):** Completely removed flaky in-game **Reconnect** button tapping. On confirmed disconnect (via OCR or native dialog), Hoho Rejoiner now force-stops Roblox cleanly (via root `am force-stop` when root mode is enabled, or automated Android **App Info → Force stop → OK** on non-root devices, never opening Storage or touching app data/login), exits Settings, and launches your saved experience fresh with `FLAG_ACTIVITY_NEW_TASK | FLAG_ACTIVITY_CLEAR_TASK`. Includes a fast Home + fresh-task fallback if an OEM Settings screen differs and aborts immediately if monitoring is stopped.
- **Accurate, Shared Activity Logging (`EventLogStore.kt`, `StatusOverlayManager.kt`, `MainActivity.kt`):** Replaced the separate HUD and `MainActivity` logs with a single thread-safe `EventLogStore` ring buffer (last 60 timestamped events) subscribed to by both the Floating Status HUD (latest 4 events, OCR-safe wording) and `MainActivity` (live scrollable log). Routine loop heartbeats now update only the HUD's top status badge/dot so real disconnect, force-stop, and relaunch entries are never overwritten.
- **Cold-Start Double-Launch Protection (`RejoinAccessibilityService.kt`, `RejoinEngine.kt`):** Added a 15-second cold-launch grace window before declaring an unappeared Roblox window "closed," preventing **Fast** mode from firing a duplicate launch while Roblox is still opening while keeping real crash relaunches instant.

## Android APK [0.6.2] - 2026-12-22

- **In-app update progress bar & live download readout (`activity_main.xml`, `GitHubUpdater.kt`, `MainActivity.kt`):** Shows an indeterminate horizontal progress bar while checking GitHub release metadata, verifying SHA-256, and preparing installation; switches to a determinate percentage bar with live MB progress (e.g., `Downloading v0.6.2… 18.4 / 43.4 MB (42%)`) during APK downloads; hides automatically when idle.
- **Instant cache-free update checks (`GitHubUpdater.kt`):** Disables Android HTTP caching (`useCaches = false`, `Cache-Control: no-cache, no-store, max-age=0`) and appends a cache-busting query parameter on manual **Check & install update now** taps so newly published releases are detected immediately instead of waiting on `raw.githubusercontent.com`'s 5-minute CDN cache.

## Android APK [0.6.1] - 2026-12-21

- **Draggable, minimizable Floating Status HUD (`StatusOverlayManager.kt`):** Lightweight native-View overlay (`TYPE_APPLICATION_OVERLAY` with `TYPE_ACCESSIBILITY_OVERLAY` fallback, ~1–2 MB RAM) displaying live status (`Running`, `Floating`, `Working`, `Waiting`), the last 4 timestamped events, a **Minimize (`-`)** pill toggle, and a one-tap **Stop (`■`)** button.
- **Clean notification lifecycle (`RejoinAccessibilityService.kt`, `MonitorActionReceiver.kt`):** Starts the foreground notification (with a built-in **Stop monitoring** action) **only** while monitoring is enabled and removes both the notification and HUD immediately on Stop (`stopForeground(STOP_FOREGROUND_REMOVE)`).
- **Fast crash relaunch & Android 10–15 BAL reliability:** Declared `SYSTEM_ALERT_WINDOW` with a new **Step 3 · Allow Display Over Other Apps** button in `MainActivity`, added event-driven wake-up when Roblox leaves the screen (2–5s Fast crash relaunch vs. ~50–60s in `v0.6.0`), and prevented back-stack reveal of `MainActivity` from pausing automatic crash recovery unless the user actively interacted with the app.
- **Floating-window Roblox support:** Detects floating/pop-up Roblox windows while the user continues using other apps, switches OCR to **window-scoped capture** (`AccessibilityService.takeScreenshotOfWindow` on Android 14+, bounds-cropped capture on Android 11–13) with screen-coordinate offset mapping for **Reconnect** taps, and preserves floating bounds via `ActivityOptions.setLaunchBounds()` on crash relaunches.
- **Build hygiene:** Trimmed trailing `\r` in `scripts/build-apk-wsl.sh` output arguments and auto-detected an external signing environment file.

## [0.1.0] - 2026-12-21

Initial public release: **Rust CLI `v0.1.0`** (Windows x64 + Android/Termux ARM64, ARMv7, x86, x86_64) and **Android APK `v0.6.0`**.

### Rust CLI (`v0.1.0`)
- **Multi-platform support:** Windows 10/11 x64 (MuMuPlayer + ADB), Rooted Android/Termux, and Non-Root Android/Termux (Android 11–15 Wireless Debugging via `rejoiner adb pair` / `rejoiner adb connect`).
- **Low-memory local OCR:** Native Windows OCR (`Windows.Media.Ocr`) on Windows and optional single-threaded `tesseract` (`OMP_THREAD_LIMIT=1`) with streaming box-averaged inverted PGM preprocessing on Android/Termux (root & non-root), with multi-display Android 15 support.
- **Disconnect, kick, and ban handling:** Classifies explicit Roblox disconnect modals (Error Codes 266, 272, 277, 278, 279, 529, 1026), network errors, kicks (Error 268), and experience bans (Error 267/600); on Windows + MuMu, bans and 3 kicks within 10 minutes stop only the affected VM.
- **Speed presets & timing controls:** `rejoiner config speed <fast|balanced|conservative>` and interactive **Settings → Speed** menu with configurable polling, OCR interval, confirmation count, cooldown, and loading timeout.
- **MuMuPlayer controller (Windows):** Automatic VM discovery, live ADB endpoint resolution from inventory, per-account VM assignment, multi-instance monitoring (`start --all`), ADB reconnect on transport errors, and read-only `rejoiner login status ACCOUNT`.
- **Profiles, diagnostics, updates & uninstall:** Guided setup (`rejoiner setup`), public Place ID/URL + private/share link + access-code profiles, `rejoiner doctor`, `rejoiner guide`, optional Discord webhooks, SHA-256 verified GitHub updates (`rejoiner update`, `install.sh`, `install-windows.ps1`), and built-in `rejoiner uninstall`.

### Android Accessibility APK (`v0.6.0`)
- **Standalone release-signed app:** Works on Android 7.0+ without Termux or root (optional `libsu` root force-stop disabled by default).
- **On-device ML Kit OCR:** Uses `AccessibilityService.takeScreenshot()` (Android 11+) with `<= 960px` downscaling, immediate buffer/bitmap recycling, and idle resource release to detect in-game Roblox disconnect modals and tap **Reconnect** before falling back to deeplink relaunch.
- **Immediate start & crash recovery:** Tapping **Start monitoring** saves/validates settings, wakes the service, and immediately launches Roblox into the configured Place ID or URL (automatically converting standard `/games/<placeId>` URLs to direct experience joins), with automatic Leave/Crash absence relaunch.
- **Speed & Timing presets:** Labeled **Fast**, **Balanced**, and **Low RAM** controls for OCR scan interval, crash check interval, rejoin cooldown, and confirmation checks.
- **Two-layer GitHub auto-updater:** Silent zero-APK live detection rules sync (`updates/rules.json`, v3) plus SHA-256 verified in-app APK upgrades via `PackageInstaller.Session`.

### Security & Privacy
- Manual Roblox sign-in only (no password/cookie collection or storage).
- On-device screenshot/OCR processing with immediate deletion and zeroized buffers; no uploads.
- Private links, access codes, Job IDs, and Discord webhooks redacted from listings, logs, and diagnostics.
- Argument-vector subprocess execution with bounded timeouts and output caps; SHA-256 verification on all installer and update downloads.

