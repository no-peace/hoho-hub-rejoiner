# Runtime modes and platform support

Hoho Rejoiner targets Android devices. The Android APK and Rust Termux CLI are separate components.

## Platform support

| Platform | Android APK | Rust / Termux CLI |
|---|---|---|
| Android 7.0+ | Android-native component; device behavior varies | Target runtime; exact capability depends on Termux and device |
| Android emulator / cloud phone | Image dependent | Image dependent |
| Windows | Can build the APK with Android Studio | Not supported by the Unix-socket control layer |
| macOS / desktop Linux | Not the target runtime | May build for development only; not a supported runtime |
| ChromeOS | Android runtime support varies | Not validated |

## Rust / Termux CLI

### Commands and shell behavior

- The binary installs to `$PREFIX/bin/rejoiner`, so `rejoiner start` works from any directory.
- Optional aliases are user-configured. The installer checks common command and startup-file conflicts, backs up edited files, and modifies only its managed block.
- `rejoiner start` runs in the foreground.
- `rejoiner restart` requests a graceful stop and starts a new foreground monitor.
- `rejoiner config show` displays effective settings with private values redacted.
- `rejoiner config validate` validates the saved configuration.
- `rejoiner version` prints the installed version.
- Ctrl+C is the normal stop method.
- Only one monitor can own the authenticated local control socket; a second start is rejected instead of replacing the active socket.
- `rejoiner stop` works from another Termux session through that authenticated local control socket.
- `rejoiner status` reports the latest saved monitor snapshot and warns when it may be stale.
- `rejoiner doctor` checks Termux/device readiness and writes a timestamped diagnostic report. Root availability is checked only with the explicit `--check-root` option.
- `rejoiner target list/add/remove/enable/disable` manages configured targets without exposing private values.
- `rejoiner test TARGET` sends one manual launch request. It does not affect the monitor counter.
- `rejoiner logs` displays recent operational events.
- `rejoiner update` checks the latest release/version and displays the safe installer-based upgrade path.

### Detection and recovery

- Root access is not required during normal operation. `rejoiner doctor --check-root` is the explicit opt-in availability check; root-based force-stop is not implemented.

- The CLI checks Android process presence using `pidof` with a `ps` fallback.
- Repeated absence checks reduce false recovery triggers.
- Before launching, the process is checked again.
- Recovery is sequential and uses configurable loading timeout, cooldown, failure cap, and exponential backoff.
- Android launch intents are package-scoped and bounded by a subprocess timeout.
- The launch counter increments only after Android accepts a cold-launch request and the new process is observed.
- Process presence does not prove that Roblox is connected to an experience.
- The CLI cannot currently detect a disconnect or kick screen while the Roblox process remains alive.

### Screen-level observation

Reliable UI-level detection requires an Android AccessibilityService companion or another separately verified capture mechanism. A Termux Rust process cannot call Android AccessibilityService APIs directly. UIAutomator/OCR availability is not assumed. A bridge must be consent-based, authenticated, versioned, and validated against real Roblox UI states before it can trigger recovery.

### Notifications

Optional Discord notifications are sent only to a validated Discord webhook URL. Requests have bounded timeouts, redirect following is disabled, duplicate events are suppressed, and rate limits are respected within a limited retry budget. The webhook URL is not printed in logs or diagnostics.

### Background constraints

Foreground operation is the default. Android may stop Termux because of process limits or OEM battery management. Battery-unrestricted settings and wake locks may improve reliability but cannot guarantee uninterrupted operation.

See [the implementation specification](RUST-TERMUX-REWRITE.md), [the roadmap](PLAN.md), and [the screen-detection research](audit/2026-12-14-roblox-screen-detection-research.md).
