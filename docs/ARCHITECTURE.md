# Architecture

Hoho Rejoiner ships two independent applications from one repository:

1. **Rust CLI (`rejoiner`, `v0.1.5`)** — runs on Windows (controlling MuMuPlayer VMs or ADB devices) and on Android/Termux (Root or Non-Root via Wireless Debugging).
2. **Android APK (`com.hohohub.rejoiner`, `v0.6.8`)** — standalone Android Accessibility app with Roblox game search & Place ID verification, on-device window-scoped ML Kit OCR, loading-screen stall guard, rolling relaunch/kick/ban auto-stop limits, full force-stop + fresh relaunch disconnect recovery, draggable floating status HUD with shared event logging, fast event-driven crash auto-relaunch, floating-window support, and cache-free GitHub auto-updates with live download progress and automatic post-install APK cleanup.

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
    LocalBackend (root)          MuMu manager (mumu.rs)
    or AdbBackend (non-root)       + AdbBackend (adb.rs)
            |                                |
            +--------- monitor.rs -----------+
                            |
            process checks + async local OCR (ocr.rs)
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
| `process.rs` | Exact primary-package `ps` parser (ignores `:network`/`:game` child processes) |
| `roblox_api.rs` | Unauthenticated Roblox public API client for experience search (`omni-search` + offline fallback) and Place ID verification (`universes` + `games`) |
| `adb.rs` | ADB discovery, Wireless Debugging `pair`/`connect`, serial-scoped ops, multi-display physical ID lookup, `exec-out screencap`, and Windows UIAutomator fallback |
| `mumu.rs` | MuMu CLI discovery, live inventory parsing (`adb_host_ip`/`adb_port`), VM start/stop, and reconnect |
| `ocr.rs` | Cross-platform local OCR: WinRT `Windows.Media.Ocr` on Windows; streaming box-averaged inverted PGM + single-threaded `tesseract` on Android/Termux |
| `login_state.rs` | Conservative classifier for disconnect (Error 266/272/277/278/279/529/1026), kick (268), ban (267/600), network error, loading, login, challenge, and active experience |
| `monitor.rs` | Per-account monitor loop, absence hysteresis, async OCR probing, kick/ban policy, cooldown/backoff, dashboard, and status snapshots |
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
| `MainActivity.kt` | Setup UI, readiness banner (Accessibility, Battery, Display Over Other Apps), Speed & Timing presets, Floating HUD/Window options, shared live activity log, immediate launch on Start, and update UI |
| `RejoinAccessibilityService.kt` | Foreground AccessibilityService (`specialUse` on API 34+, active only while monitoring): native tree check, event-driven crash wake-up with cold-launch grace, floating-window tracking, periodic ML Kit OCR, force-stop + fresh relaunch recovery, and clean notification/HUD teardown on Stop |
| `AppResetHelper.kt` | Non-root automated **App Info → Force stop → OK** helper (strictly blocks Uninstall, Archive, Storage, and Clear data/cache actions; falls back cleanly to Home + `CLEAR_TASK` relaunch on unfamiliar OEM layouts) |
| `EventLogStore.kt` | Thread-safe ring buffer (last 60 timestamped events) shared between `RejoinAccessibilityService`, `StatusOverlayManager` (OCR-safe HUD lines), and `MainActivity` |
| `StatusOverlayManager.kt` | Lightweight native-View floating status HUD (`TYPE_APPLICATION_OVERLAY` with `TYPE_ACCESSIBILITY_OVERLAY` fallback): live status dot/badge separated from event history, last 4 shared log lines, drag-to-move, Minimize pill, and one-tap Stop |
| `MonitorActionReceiver.kt` | Non-exported `BroadcastReceiver` handling the foreground notification's **Stop monitoring** action |
| `ScreenOcrHelper.kt` | Low-memory on-device ML Kit OCR: window-scoped capture (`takeScreenshotOfWindow` on API 34+, bounds-cropped capture on API 30–33) when Roblox is floating, downscaled `<= 960px`, immediate buffer/bitmap recycling, idle ML Kit release, and optional root `screencap` fallback |
| `RejoinEngine.kt` | Deeplink launch (`roblox://experiences/start?placeId=...` or private link) with optional `ActivityOptions.setLaunchBounds()` for floating windows, cooldown gating, optional root force-stop, and Discord webhook POST |
| `ConfigStore.kt` | `SharedPreferences` config, validation, public `/games/<id>` URL normalization, HUD position/minimized state, and cached live detection rules |
| `RootHelper.kt` | Optional off-UI-thread `libsu` force-stop/screencap/silent-install and `RootBeer` indicator check |
| `RobloxApi.kt` | Unauthenticated Roblox public API client for debounced experience search (with offline fallback) and Place ID verification |
| `GitHubUpdater.kt` & `UpdateInstallReceiver.kt` | Silent `updates/rules.json` sync + SHA-256 verified in-app APK upgrades via `PackageInstaller.Session` |


### Force-stop backends

| Backend | Force-stop mechanism | Root required? |
| :--- | :--- | :--- |
| Windows `AdbBackend` (MuMu / Wireless Debugging) | `adb shell am force-stop <package>` | **No** — host-authorized ADB shell UID |
| Android Termux `LocalBackend` (rooted) | `su -c "am force-stop <package>"` | **Yes** — classic app-facing `su` |
| Android Termux via ADB (non-root) | Same as Windows `AdbBackend` | **No** |
| Android APK | Optional `libsu` `am force-stop`, else Accessibility **App Info → Force stop** | **No** by default |

**MuMu note:** Turning on MuMu device Root makes `adbd` run as root and may ship KernelSU (`dusk`/`ksud`). It does **not** install Magisk-style `su` for Termux, and the Windows CLI does not need it.
## Detection & Recovery Rules

- **Process vs. session health:** Process presence and launch acceptance are tracked separately from screen state; neither is reported as proof of server connectivity.
- **Disconnect / network errors:** Require `disconnect_confirmations` consecutive OCR matches (default `2`; `1` in `fast` preset). Loading, Home, `Unknown`, stale probes, and ADB/device errors never trigger recovery or VM shutdown.
- **Kicks & bans (Windows + MuMu):** Error 267/600 or explicit experience ban stops only the assigned VM and notifies. Error 268 or explicit kick force-stops Roblox and relaunches; 3 distinct kicks within 10 minutes stop only the assigned VM.
- **Fail-closed safety:** Device/ADB/package errors back off as `device unavailable` instead of triggering blind relaunch loops.

