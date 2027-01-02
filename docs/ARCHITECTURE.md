# Architecture

Hoho Rejoiner ships two independent applications from one repository:

1. **Rust CLI (`rejoiner`, `v0.2.2`)** — runs on Windows (controlling MuMuPlayer VMs, LDPlayer VMs, or ADB devices) and on Android/Termux (Root or Non-Root via Wireless Debugging).
2. **Android APK (`com.hohohub.rejoiner`, `v0.6.16`)** — standalone non-root Android Accessibility app with an Obsidian dark UI, multi-clone Obsidian Clone Manager (staggered launch queue, per-clone monitoring/OCR cropping/recovery, Noka auto-detection), in-app Hoho-branded toast banners, Roblox game search & Place ID verification, on-device ML Kit OCR (with optional modal center-crop), loading-screen stall guard, Home-screen/Roblox-VNG auto-rejoin, rolling relaunch/kick/ban auto-stop limits, full force-stop + fresh relaunch disconnect recovery, redesigned Obsidian glass floating status HUD with shared event logging, fast event-driven crash auto-relaunch, and cache-free GitHub auto-updates with live download progress and automatic post-install APK cleanup.

The CLI and APK do not share runtime state. Do not run both against the same Roblox package at the same time.

## Rust CLI Topology

```text
                       rejoiner CLI
                            |
                  cli.rs -> commands.rs
                            |
            +---------------+----------------+
            |                                |
      Android / Termux                 Windows host
            |                                |
    LocalBackend (root)        MuMu (mumu.rs) / LDPlayer (ldplayer.rs)
    or AdbBackend (non-root)          + AdbBackend (adb.rs)
            |                                |
            +--------- monitor.rs -----------+
                            |
            process checks + logcat + async local OCR (ocr.rs)
              /             |               \
        local storage   control.rs    Discord webhook
```

## Rust Module Map (`src/`)

| Module | Responsibility |
| :--- | :--- |
| `main.rs` | Process entrypoint and stdout broken-pipe panic hook |
| `cli.rs` | Clap command definitions and argument parsing |
| `commands.rs` | Command handlers, profile routing, and Windows VM assignment |
| `config.rs` | Config load/save facade and public re-exports |
| `config/schema.rs` | Versioned config structs, defaults, and speed presets (`fast`, `balanced`, `conservative`) |
| `config/validate.rs` | Package, URL, timing, device-assignment, and webhook validation |
| `config/migrate.rs` | Legacy Python JSON config import |
| `config/wizard.rs` | Interactive menus, guided setup, and Wireless Debugging helper |
| `device.rs` | Shared `DeviceBackend` trait |
| `platform.rs` | Termux local backend (`pidof`/`ps`, `am start`, root `am force-stop` and raw `screencap`) and non-root `/proc` visibility remediation |
| `process.rs` | Exact primary-package `ps` parser (ignores `:network`/`:game` child processes and `Z`/`X` zombie/dead entries) |
| `roblox_api.rs` | Unauthenticated Roblox public API client for experience search (`omni-search` + offline fallback) and Place ID verification (`universes` + `games`) |
| `adb.rs` | ADB discovery, Wireless Debugging `pair`/`connect`, serial-scoped ops, 20s launch with `ActivityProtocolLaunch` fallback, transport-only error classification, `grep`-filtered `dumpsys` display-presence checks (`Backgrounded` vs. fail-closed `Unknown` on transient system UI), multi-display physical ID lookup, `exec-out screencap`, and Windows UIAutomator fallback |
| `mumu.rs` | MuMu CLI discovery, live inventory parsing (`adb_host_ip`/`adb_port`), VM start/stop, automatic reopen on VM crash/close (`300s` non-blocking worker + `30s` launch retry), non-blocking restart on launch failures, and reconnect |
| `ldplayer.rs` | LDPlayer CLI discovery (`ldconsole.exe`/`dnconsole.exe`, `HOHO_LDPLAYER_CLI`), `list2` inventory parsing, deterministic ADB serial resolution (`emulator-(5554+2*i)` / `127.0.0.1:(5555+2*i)`), VM start/stop/reboot, and non-blocking background boot/reopen worker |
| `roblox_logcat.rs` | Game-agnostic Roblox engine `[FLog::...]` lifecycle & live Place/Universe ID parser + OS foreground package classification (including MuMu and LDPlayer `com.ldmnq.launcher3`) |
| `ocr.rs` | Cross-platform local OCR: WinRT `Windows.Media.Ocr` (with center-cropped 2× inverted dark-modal retry and optional Tesseract fallback) on Windows; streaming box-averaged inverted PGM + single-threaded `tesseract` on Android/Termux |
| `login_state.rs` | Conservative classifier for disconnect (Error 256/257/260–262/264/266/269–279/291–292/517/529/769/772/1026), kick (268), ban (267/600), network error (610), Home/Charts/Roblox-VNG screen, `Backgrounded` (crashed to launcher), loading, login, challenge, and active experience |
| `monitor.rs` | Per-account monitor loop, absence hysteresis, async OS-level display & OCR probing, kick/ban/backgrounded/Home-screen policy, automatic MuMu VM reopen/restart transitions, cooldown/backoff, Cyber-HUD dashboard, and status snapshots |
| `command.rs` | Timeout-bounded subprocess execution using argument vectors (no shell interpolation) and bounded stdout/file streaming |
| `control.rs` | Single-instance monitor lock and authenticated local stop channel |
| `paths.rs` | Platform-aware config, data, state/log, and runtime paths |
| `fsutil.rs` | Atomic file replacement (`rename` on Unix, `MoveFileExW` on Windows) |
| `doctor.rs` | Platform diagnostics and redacted JSON reports |
| `webhook.rs` | Bounded HTTPS Discord webhook delivery with duplicate suppression and rate-limit retries |
| `update.rs` | GitHub release check, pure-Rust SHA-256 verification, and atomic binary replacement |
| `uninstall.rs` | Built-in `rejoiner uninstall` cleanup for Windows and Termux |
| `ui.rs` | Terminal formatting and prompts |

## Android APK Map (`android/app/src/main/java/com/hohohub/rejoiner/`)

| Class | Responsibility |
| :--- | :--- |
| `MainActivity.kt` | Setup UI, readiness banner (Accessibility, Battery, Display Over Other Apps), Speed & Timing presets, Floating HUD & OCR options, shared live activity log, immediate launch on Start, and update UI |
| `RejoinAccessibilityService.kt` | Foreground AccessibilityService (`specialUse` on API 34+, active only while monitoring): native tree check, event-driven crash wake-up with cold-launch grace, periodic ML Kit OCR, force-stop + fresh relaunch recovery, and clean notification/HUD teardown on Stop |
| `AppResetHelper.kt` | Non-root automated **App Info → Force stop → OK** helper (strictly blocks Uninstall, Archive, Storage, and Clear data/cache actions; falls back cleanly to Home + `CLEAR_TASK` relaunch on unfamiliar OEM layouts) |
| `EventLogStore.kt` | Thread-safe ring buffer (last 60 timestamped events) shared between `RejoinAccessibilityService`, `StatusOverlayManager` (OCR-safe HUD lines), and `MainActivity` |
| `StatusOverlayManager.kt` | Lightweight native-View floating status HUD (`TYPE_APPLICATION_OVERLAY` with `TYPE_ACCESSIBILITY_OVERLAY` fallback): live status dot/badge separated from event history, last 4 shared log lines, drag-to-move, Minimize pill, and one-tap Stop |
| `MonitorActionReceiver.kt` | Non-exported `BroadcastReceiver` handling the foreground notification's **Stop monitoring** action |
| `ScreenOcrHelper.kt` | Low-memory on-device ML Kit OCR: display capture with optional center modal crop, downscaled `<= 960px`, immediate buffer/bitmap recycling, and idle ML Kit release |
| `RejoinEngine.kt` | Deeplink launch (`roblox://experiences/start?placeId=...` or private link), cooldown gating, and Discord webhook POST |
| `ConfigStore.kt` | `SharedPreferences` config, validation, public `/games/<id>` URL normalization, HUD position/minimized state, and cached live detection rules |
| `RobloxApi.kt` | Unauthenticated Roblox public API client for debounced experience search (with offline fallback) and Place ID verification |
| `GitHubUpdater.kt` & `UpdateInstallReceiver.kt` | Silent `updates/rules.json` sync + SHA-256 verified in-app APK upgrades via `PackageInstaller.Session` |


### Force-stop backends

| Backend | Force-stop mechanism | Root required? |
| :--- | :--- | :--- |
| Windows `AdbBackend` (MuMu / Wireless Debugging) | `adb shell am force-stop <package>` | **No** — host-authorized ADB shell UID |
| Android Termux `LocalBackend` (rooted) | `su -c "am force-stop <package>"` | **Yes** — classic app-facing `su` |
| Android Termux via ADB (non-root) | Same as Windows `AdbBackend` | **No** |
| Android APK | Accessibility **App Info → Force stop** (non-root only) | **No** |

**MuMu note:** Turning on MuMu device Root makes `adbd` run as root and may ship KernelSU (`dusk`/`ksud`). It does **not** install Magisk-style `su` for Termux, and the Windows CLI does not need it.
## Detection & Recovery Rules

- **Process vs. session health:** Process presence and launch acceptance are tracked separately from screen state; neither is reported as proof of server connectivity.
- **Disconnect / network errors:** Require `disconnect_confirmations` consecutive OCR matches (default `2`; `1` in `fast` preset). Loading, `Unknown`, stale probes, and ADB/device errors never trigger recovery or VM shutdown.
- **Home screen / Roblox-VNG drops:** Require `disconnect_confirmations.max(2)` consecutive `HomeScreen` matches past startup grace to force-stop and relaunch Roblox (never triggers VM shutdown and never resets `consecutive_failures`).
- **Zombie / backgrounded crashes (CLI):** Verified via `dumpsys` before OCR (even with OCR disabled). Requires `disconnect_confirmations.max(2)` consecutive `Backgrounded` checks past the 20s startup grace to force-stop the stale PID and relaunch fresh (transient Android Settings / system dialogs fail closed to `Unknown`).
- **Kicks & bans (Windows + MuMu):** Error 267/600 or explicit experience ban stops only the assigned VM and notifies. Error 268 or explicit kick force-stops Roblox and relaunches; 3 distinct kicks within 10 minutes stop only the assigned VM.
- **MuMu VM reopen & auto-restart (Windows):** If a MuMu VM crashes or is closed mid-session (`mumu_auto_start: true`), Rejoiner automatically reopens it in the background (`◌ REOPENING VM`, retrying every 30s up to 300s) and launches Roblox immediately once booted. After 3 consecutive launch failures on a running VM, initiates a non-blocking background VM restart (max 1 per 30 minutes per VM).
- **Fail-closed safety:** Device/ADB/package errors back off as `device unavailable` instead of triggering blind relaunch loops.

