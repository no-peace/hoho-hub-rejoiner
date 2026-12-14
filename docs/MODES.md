# Runtime modes and platform support

Hoho Rejoiner targets Android devices through two independent components: the Android APK and the Rust/Termux CLI. They have different detection capabilities and should not monitor the same Roblox package simultaneously.

## Platform support

| Platform | Android APK | Rust / Termux CLI |
|---|---|---|
| Android 7.0+ | Supported; Accessibility and OEM behavior vary | Target runtime; exact capability depends on Termux and device |
| Android emulator / cloud phone | Image dependent | Image dependent |
| Windows | Can build the APK with Android Studio | Not supported by the Unix-socket control layer |
| macOS / desktop Linux | Not the target runtime | May build for development only; not a supported runtime |
| ChromeOS | Android runtime support varies | Not validated |

## Rust / Termux CLI

### Commands and shell behavior

- The binary installs to `$PREFIX/bin/rejoiner`, so `rejoiner start` works from any directory.
- Optional aliases are user-configured. The installer checks common command and startup-file conflicts, backs up edited files, and modifies only its managed block.
- `rejoiner start` opens a numbered profile picker and runs the selected saved game profile in the foreground.
- The picker lists public Place ID profiles (including the numeric ID), private/share-link profiles, and private-server credential profiles without printing secret URLs or access codes. After selection, Rejoiner sends the saved destination to Android before starting process monitoring. Disabled profiles remain visible but cannot be selected until enabled.
- `rejoiner start --target NAME` selects one profile directly; `rejoiner start --all` monitors all enabled profiles with distinct package IDs. The `--all` option rejects duplicate enabled package IDs because process state cannot distinguish multiple destinations for one Roblox process.
- `rejoiner restart` requests a graceful stop and starts a new foreground monitor.
- `rejoiner config show` displays effective settings with private values redacted.
- `rejoiner config validate` validates the saved configuration.
- `rejoiner version` prints the installed version.
- Ctrl+C is the normal stop method.
- Only one monitor can own the authenticated local control socket; a second start is rejected instead of replacing the active socket.
- `rejoiner stop` works from another Termux session through that authenticated local control socket.
- `rejoiner status` reports the latest saved monitor snapshot and warns when it may be stale.
- `rejoiner doctor` checks Termux/device readiness and writes a timestamped diagnostic report. Root availability is checked only with the explicit `--check-root` option.
- `rejoiner target list/add/remove/enable/disable` manages saved game profiles without exposing private values.
- `rejoiner test TARGET` sends one manual launch request. It does not affect the monitor counter.
- `rejoiner logs` displays recent operational events.
- `rejoiner update` checks the latest release/version and displays the safe installer-based upgrade path.

### Detection and recovery

- Root access is not required. The CLI does not use root-based force-stop; `rejoiner doctor --check-root` is only an explicit availability diagnostic.

- The CLI checks Android process presence using `pidof` with a `ps` fallback.
- Repeated absence checks reduce false recovery triggers.
- Before launching, the process is checked again.
- Recovery is sequential and uses configurable loading timeout, cooldown, failure cap, and exponential backoff.
- Android launch intents are package-scoped and bounded by a subprocess timeout.
- The launch counter increments only after Android accepts a cold-launch request and the new process is observed.
- Process presence does not prove that Roblox is connected to an experience.
- The CLI cannot currently detect a disconnect or kick screen while the Roblox process remains alive.

### Android APK and screen-level observation

The separate Android APK implements a consent-based AccessibilityService. It watches the configured Roblox package, checks a bounded accessibility-tree snapshot for selected disconnect/error phrases, and after repeated matching events attempts to click a visible Reconnect, Retry, or Try Again control. If no supported control can be clicked, it requests a Roblox deep-link launch.

The APK uses a single configured package. Monitoring is disabled by default and requires both Android Accessibility permission and the in-app Start monitoring control. Root force-stop is optional, disabled by default, and only runs when libsu verifies that this app has a usable root shell. Root checks and force-stop work run off the UI thread.

Accessibility is not a universal screen-capture API: some Roblox UI, game-rendered text, system dialogs, and OEM-specific surfaces may not expose useful nodes. The APK is best-effort and requires real-device validation. The Rust CLI remains process-only; the APK does not expose an authenticated screen-state bridge to the CLI.

### Notifications

Optional Discord notifications are sent only to a validated Discord webhook URL. Requests have bounded timeouts, redirect following is disabled, duplicate events are suppressed, and rate limits are respected within a limited retry budget. The webhook URL is not printed in logs or diagnostics.

### Background constraints

Foreground operation is the default. Android may stop Termux because of process limits or OEM battery management. Battery-unrestricted settings and wake locks may improve reliability but cannot guarantee uninterrupted operation.

See the [Rust CLI implementation specification](RUST-TERMUX-REWRITE.md), [Android APK guide](../android/README.md), [roadmap](PLAN.md), and [screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md).
