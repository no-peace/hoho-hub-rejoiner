# Architecture and component responsibilities

**Status date:** 2026-12-17
**Product:** Hoho Rejoiner
**Rust package:** `hoho-rejoiner`
**Executable:** `rejoiner`

## Product boundaries

The repository contains two distinct applications:

1. **Rust CLI/controller** — the current primary implementation. It runs locally in Android/Termux or on Windows and controls Android devices through MuMu/ADB.
2. **Android APK** — a separate Android application with Accessibility-based screen observation. It has its own version and release/build lifecycle.

Do not assume that the APK and CLI share runtime state. Do not run both against the same Roblox package at the same time.

## Runtime topology

```text
                         rejoiner CLI
                              |
                    CLI / command dispatch
                              |
              +---------------+----------------+
              |                                |
        Android / Termux                 Windows host
              |                                |
         LocalBackend                  account / VM mapping
              |                                |
       Android platform APIs              MuMu manager
              |                                |
       package / process checks        live inventory + ADB
              |                                |
         Android launch                MumuBackend / AdbBackend
              |                                |
              +----------- monitor ------------+
                              |
                state, retry, cooldown, events
                    /                   \
              local storage         Discord webhook
```

The monitor uses a device-backend abstraction. Android local mode uses Android package/process/activity commands. Windows accounts use their assigned MuMu VM or explicitly assigned ADB serial. Device-specific ADB commands must remain scoped to the selected serial.

## Source module map

| Module | Responsibility |
|---|---|
| `main.rs` | Crate module declarations and process entrypoint |
| `cli.rs` | Clap command definitions, terminal setup, and command dispatch |
| `commands.rs` | CLI command handlers, profile selection, monitor orchestration, and Windows account/VM assignment |
| `config.rs` | Configuration load/save facade and public exports for configuration workflows |
| `config/schema.rs` | Versioned configuration data structures and defaults |
| `config/validate.rs` | Schema, account, Roblox URL, package, and webhook validation |
| `config/migrate.rs` | Legacy Python/JSON configuration discovery and migration |
| `config/wizard.rs` | Interactive setup, account/game/settings menus, and prompts |
| `device.rs` | Shared `DeviceBackend` interface and local backend |
| `platform.rs` | Android/Termux-specific package, process, and launch operations |
| `process.rs` | Shared strict parser for Android `ps` output; only the primary package process counts as running |
| `adb.rs` | Windows ADB discovery, device listing/connection, serial-scoped operations, and read-only foreground-package probing |
| `mumu.rs` | MuMu CLI discovery, VM inventory, lifecycle/readiness, endpoint refresh, backend reconnect |
| `login_state.rs` | Bounded, package-scoped XML UI classifier; conservative state labels and fail-closed behavior |
| `monitor.rs` | Monitor lifecycle, per-account runtime, process and asynchronous visual session checks, disconnect hysteresis, recovery, cooldown/backoff, status/log events |
| `command.rs` | Bounded external-process execution without shell interpolation |
| `control.rs` | Single-monitor coordination and authenticated local stop/control channel |
| `paths.rs` | Platform-aware configuration/data/log/report/runtime paths |
| `fsutil.rs` | Shared filesystem helpers, including safe replacement behavior |
| `doctor.rs` | Platform-specific environment and device diagnostics |
| `webhook.rs` | Bounded Discord webhook delivery, rate limiting, and duplicate suppression |
| `update.rs` | Stable update manifest checks and verified update workflow |
| `credentials.rs` | Windows Credential Manager storage for optional Roblox username/password entries; not connected to login automation |
| `ui.rs` | Terminal presentation, prompts, and CLI styles |

## Windows account-to-device flow

1. Each configured account/profile is assigned a MuMu VM index or an explicit ADB serial.
2. Existing assignments are reserved first. Unassigned enabled accounts receive the lowest available VM index in sorted inventory order.
3. MuMu endpoints are read from the current MuMu inventory; ports are never derived from VM index formulas.
4. The selected VM can be started when its assignment enables auto-start.
5. Rejoiner waits for MuMu player state, Android readiness, ADB connection, and Android boot completion within bounded deadlines.
6. The backend verifies the configured Roblox package, issues a package-scoped launch request, and observes process state.
7. A transient ADB operation failure triggers a bounded refresh/reconnect path. A launch request is not blindly repeated if its outcome is uncertain.

Each account runtime maintains independent monitor state and uses its own device backend. This does not prove Roblox account/session isolation. Do not run the same Roblox account concurrently in multiple instances.

## Detection semantics

The Windows/MuMu monitor combines fast primary-process checks with slower, asynchronous visual session inspection:

- `process absent` remains eligible for the existing process-recovery policy after its configured absence hysteresis.
- `launch accepted` means Android accepted the launch request; it is not proof of a server join.
- `process observed` means the primary `com.roblox.client` process appeared; a `:network` or `:game` secondary process alone is not sufficient.
- Windows visual probes capture the Android display whose focused window belongs to Roblox, map its logical display to the physical SurfaceFlinger display ID, and run the screenshot through the current Windows user's built-in OCR. UIAutomator remains a fallback for controls exposed to Android accessibility.
- The monitor starts visual probes on background threads every 15 seconds, so screenshot/OCR work does not block the fast process poll. A probe or observation older than 45 seconds expires to Unknown.
- Only explicit disconnect/network-error UI observations are eligible for session recovery. Two consecutive observations are required. Loading, Home, backgrounding, generic alerts, Unknown, stale observations, and ADB/device errors do not trigger a session rejoin.
- On confirmed disconnect, the monitor sends the configured profile's saved Roblox launch request and waits for a fresh visual observation. It does not count this as a cold start while the Roblox process remains alive.
- Gameplay text markers provide a conservative, game-agnostic indication of likely experience activity. This is visual evidence, not proof of a live server socket or authoritative Roblox session state.
- The monitor resets consecutive recovery failures only after a stable process and positive visual active-experience observation. Unknown or error screens cannot make a session healthy merely because the app process remains present.

The live implementation has been exercised on MuMu Android 15 with Blox Fruits: the focused Roblox window was on logical display 2 while the launcher was on display 0; the visual detector recognized the active experience, recognized Roblox's Error 1026 disconnected dialog as a network error, and the monitor automatically requested a rejoin and later observed likely active gameplay. This is one live game/device validation, not a claim that every Roblox game has been tested.

The APK's AccessibilityService remains a separate best-effort screen-observation path. It is not used by the Rust monitor and has no state bridge into it.

## Login and credential boundary

On Windows, `rejoiner credentials set/status/remove` stores optional credentials in the current Windows user's Credential Manager. Credential retrieval is not called by screen inspection or the monitor. `rejoiner login status ACCOUNT` inspects an already-running assigned device without starting MuMu, entering credentials, or changing the app. The ADB backend identifies the Roblox-focused Android display, captures that physical display to a bounded temporary PNG, runs Windows-native OCR, and removes the screenshot from both the device and host temporary directory. If OCR cannot establish a state, a bounded UIAutomator hierarchy capture is used as a fallback; raw image/XML/OCR text is not logged or persisted and transient buffers are zeroized where supported. The monitor calls this read-only inspection asynchronously and uses two consecutive explicit disconnect/network-error observations before requesting a rejoin. Positive gameplay text is labelled likely active, not proof of a live server connection. Automatic login, password typing, CAPTCHA handling, and 2FA automation are not implemented. Roblox sign-in remains user-controlled. See [ADR-0001](decisions/0001-windows-credential-storage.md) and [ADR-0002](decisions/0002-read-only-login-ui-inspection.md).

## Reliability principles

- Bound all external commands and network requests.
- Use argument vectors; never build shell commands by interpolating profile data.
- Treat unknown device state as unavailable, not as proof of Roblox process absence.
- Treat local Android package/process command failures as device errors, not as proof that Roblox is absent or uninstalled.
- On Termux, if the basic `/proc/self/status` versus `/proc/1/status` probe suggests cross-process visibility is restricted, a missing package process is reported as an unavailable observation and the monitor backs off rather than launching on an unverified absence. The doctor reports this as a warning; the probe is heuristic and does not guarantee visibility of every app.
- Do not automatically repeat non-idempotent launch requests after ambiguous timeouts.
- Keep secrets out of logs, diagnostics, and normal status output.
- Stop or back off safely when a device is unavailable.
- Refresh the terminal dashboard on its normal one-second cadence, but write the JSON status snapshot only when visible status changes or on a five-second heartbeat; always write a final stopped snapshot.
- Preserve the existing Termux configuration migration path.
