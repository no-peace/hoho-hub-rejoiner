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
| `monitor.rs` | Monitor lifecycle, per-account runtime, process-state checks, recovery, cooldown/backoff, status/log events |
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

The Rust monitor is process-level:

- `process absent` is an observation used by the configured recovery policy.
- `launch accepted` means Android accepted the launch request.
- `process observed` means the primary `com.roblox.client` process appeared; a `:network` or `:game` secondary process alone is not sufficient.
- `ps` parsing examines only the `NAME`, `CMD`, or `ARGS` column, never arbitrary command-line arguments.
- Consecutive failure history is reset only after 25 seconds of continuously observed primary-process presence. A brief launch followed by a crash therefore retains its backoff history.
- None of these proves that Roblox joined the intended experience or remains connected to a server.
- The read-only UI classifier can now identify explicit Error 277 / "lost connection to the game server" wording as `ExperienceDisconnected`, distinct from generic network errors. This is a classifier capability only: it is not called by the monitor, and real Roblox/MuMu accessibility fixtures are still required before it can drive recovery.
- A different foreground package means Roblox is backgrounded, not necessarily disconnected. A Roblox SurfaceView means the renderer owns a surface, not necessarily that an experience is active.

The APK's AccessibilityService is a separate best-effort screen-observation path. There is no authenticated bridge from APK screen state into the Rust monitor.

## Login and credential boundary

On Windows, `rejoiner credentials set/status/remove` stores optional credentials in the current Windows user's Credential Manager. Credential retrieval is not called by the login inspection command or monitor. `rejoiner login status ACCOUNT` inspects an already-running assigned device without starting MuMu, entering credentials, or changing the app. The ADB backend captures a UIAutomator hierarchy to a temporary device-side file, checks its size before reading (1 MiB maximum), parses it in memory, attempts cleanup, and zeroizes the captured XML and parsed text buffers on drop. No raw hierarchy or screenshot is logged or persisted. The classifier recognizes only conservative UI signals and otherwise returns `Unknown`; `LikelyLoggedIn` is a UI indication, not proof of a Roblox server session. The command is read-only and is not connected to monitor decisions. Automatic login, password typing, CAPTCHA handling, and 2FA automation are not implemented. Roblox sign-in remains user-controlled. See [ADR-0001](decisions/0001-windows-credential-storage.md) and [ADR-0002](decisions/0002-read-only-login-ui-inspection.md).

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
