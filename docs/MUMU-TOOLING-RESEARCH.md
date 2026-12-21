# MuMu tooling research

**Reviewed:** 2026-12-17
**Decision:** Keep the current Rust MuMu/ADB integration. Do not add another runtime dependency yet.

## Why this review exists

The project list included wrappers and MCP servers that expose more MuMuManager functionality than the current Rust controller. The useful question is whether they provide a capability we cannot already implement safely with the installed MuMu CLI and serial-scoped ADB.

## Projects reviewed

| Project | Public repository / package | Relevant capabilities | Decision |
|---|---|---|---|
| mumuplayer (npm) | [npm package](https://www.npmjs.com/package/mumuplayer) | TypeScript wrapper around MuMuManager operations | Reference only; adding Node/Bun would duplicate the Rust controller's lifecycle wrapper. |
| mumu-python-api | [u-wlkjyy/mumu-python-api](https://github.com/u-wlkjyy/mumu-python-api) | MuMuManager wrapper for lifecycle, apps, settings, ADB, screenshots and optional GUI automation | Useful API catalogue and compatibility reference; no Python runtime dependency required. |
| mmumu | [NakanoSanku/mmumu](https://github.com/NakanoSanku/mmumu) | MuMuManager plus SDK bindings for lifecycle and screenshot/input operations | Useful reference for native SDK capability; do not add its touch/input features to this product. |
| mcp-mumu | [nnaridz/mcp-mumu](https://github.com/nnaridz/mcp-mumu) | MCP tools for lifecycle, app inspection, screenshots, UI and shell | Useful manual inspection reference, but its automation surface is broader than required. Do not install it as a project dependency. |
| mumuplayer12newinstances | [hansalemaos/mumuplayer12newinstances](https://github.com/hansalemaos/mumuplayer12newinstances) | Creates/clones MuMu instances | Not needed for runtime control; cloning consumes disk and can duplicate source app/session state. |
| mumu-emulator-api | Name supplied in the initial project list | Similar Python emulator wrapper | Not adopted; no additional capability has been established over the better documented wrapper above. |

The repository descriptions and READMEs are third-party project claims, not guarantees that each API works with the MuMu Player 15.0 installation on this machine. Revalidate version compatibility before borrowing implementation details.

## Capability comparison against Rejoiner

Already implemented in Rust:
- MuMu CLI discovery and typed VM inventory parsing.
- Per-VM start/stop and bounded readiness checks.
- Live ADB host/port discovery from MuMu inventory.
- Serial-scoped ADB operations and reconnect after transient transport failures.
- Package installation/process checks and package-scoped launch requests.
- Independent account-to-device assignments and monitor runtimes.

Potentially useful references:
- Additional MuMuManager commands for app state and instance metadata.
- Native screenshot SDK details if a future, explicitly approved diagnostic feature requires screenshots.
- UI hierarchy capture and sanitized screen classification.

Not justified at present:
- Python, Node.js, Bun or an MCP server as a runtime dependency.
- Touch, swipe, keyboard, text-entry, identity-spoofing, app-data-clear, clone or delete APIs.
- A second emulator lifecycle abstraction that duplicates `src/mumu.rs` and `src/adb.rs`.

## Login-state inspection experiment (2026-12-17)

A controlled local experiment started MuMu VM 0 through the existing `rejoiner mumu start 0` command. VM 1 was left stopped. The app package `com.roblox.client` was confirmed installed. Roblox was launched with a package-scoped Android launch request; no credentials, taps, text entry, or account switching were performed.

Observed:
- MuMu reported VM 0 player process and Android as started after boot; VM 1 remained stopped.
- The reported ADB endpoint was `127.0.0.1:16384`; the ADB connection was explicitly scoped to this serial.
- Roblox process presence was observed. This proves only process presence.
- The foreground Android activity inspection returned the launcher at the time of the first check; it did not provide a reliable Roblox authentication signal.
- `uiautomator dump --compressed` returned non-zero process exit codes (135/139) in this MuMu/Android 15 environment while a readable XML hierarchy was still produced. The captured tree contained a small alert-style view and Roblox resource IDs; no raw node text was retained in the report.
- The dump was read in memory, summarized to counts, class names, resource IDs and boolean phrase categories, then the temporary device-side file was removed in a `finally` cleanup path.
- The experiment did not positively identify a logged-in or logged-out state. No classifier was implemented from this evidence.
- VM 0 was stopped using `rejoiner mumu stop 0` after the inspection. Final inventory showed both VMs stopped. The temporary dump was removed. The ADB transport entry was disconnected; ADB later retained an offline transport row, which is not a running VM.

### Interpretation

The MuMu Android 15 image's UIAutomator invocation is not a clean success/failure signal: a non-zero exit can coexist with an XML file. The implementation must validate the output file and parse it, not treat exit code alone as proof that no hierarchy exists. It must still bound file size, ensure cleanup on every path, avoid printing raw XML, and classify ambiguous UI as unknown.

This one observed alert/dialog is not sufficient to infer a general Roblox login screen. Resource IDs and generic labels such as Play/Continue are not proof of authentication. A robust logged-in state requires a positive, stable signal that can be validated across actual screens; otherwise remain unknown and require manual sign-in.

## Implementation decision

1. Keep the Rust implementation; no third-party emulator wrapper was added as a runtime dependency.
2. Implemented Windows `rejoiner login status ACCOUNT` through the serial-scoped ADB backend. It refuses to auto-start MuMu.
3. The capture path validates a 1 MiB size ceiling before reading, parses in memory, attempts cleanup on normal return paths, and uses zeroizing buffers for captured XML and text aggregates.
4. The classifier checks the first reported UI package, recognizes explicit challenge/network/login signals, and requires sign-out plus authenticated navigation for a likely-logged-in label. Generic Play/Continue labels remain `Unknown`.
5. The command is diagnostic only and is not connected to the monitor. It does not read saved credentials, type passwords, tap, bypass CAPTCHA/2FA, or inject session tokens.
6. The first live command smoke test returned `Unknown` on the observed screen. Known Roblox login/challenge states still require real-screen validation; see the latest device-testing record and [ADR-0002](decisions/0002-read-only-login-ui-inspection.md).

## Version and dependency policy

No product version bump is warranted by this research. The Rust CLI remains `0.1.0`; the Android APK has an independent version. Do not add dependencies unless a measured requirement cannot be met by the existing MuMu CLI and ADB integration.
