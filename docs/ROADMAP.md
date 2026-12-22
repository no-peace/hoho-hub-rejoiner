# Planned Improvements (Roadmap)

Tracked items queued for upcoming releases.

## Recently Completed

- **Android APK `v0.6.3`:**
  - Replaced in-game **Reconnect** button tapping with clean Force-Stop (root `am force-stop` or non-root automated **App Info → Force stop → OK**, never touching app storage/login data) followed by a fresh `FLAG_ACTIVITY_CLEAR_TASK` relaunch.
  - Shared `EventLogStore` synchronizing timestamped recovery logs between the Floating Status HUD and `MainActivity` without heartbeat overwrite.
  - 15-second cold-launch grace window to prevent **Fast** mode double-launches during slow startup.
- **Android APK `v0.6.2`:**
  - In-app horizontal update progress bar (indeterminate while checking/verifying/installing, determinate with live MB + `%` readout while downloading, hidden when idle).
  - Cache-free instant update checks (`useCaches = false`, `Cache-Control: no-cache`, and cache-busting query parameter on manual taps).

## Up Next

- *(No pending items — open an issue or add future enhancements here.)*
