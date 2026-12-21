# Planned Improvements (Roadmap)

Tracked items queued for upcoming releases.

## Android APK (`v0.6.2` — Planned)

- **In-app update progress bar & live download readout** (`activity_main.xml`, `GitHubUpdater.kt`, `MainActivity.kt`):
  - Show an indeterminate progress bar while checking GitHub release metadata and verifying SHA-256.
  - Switch to a determinate horizontal `ProgressBar` during APK download with live MB progress and percentage (e.g., `Downloading v0.6.2… 18.4 / 45.5 MB (40%)`), and hide the bar automatically when idle.
- **Instant cache-free update checks** (`GitHubUpdater.kt`):
  - Disable Android HTTP caching (`useCaches = false`, `Cache-Control: no-cache`) and append a cache-busting query parameter on manual **Check & install update now** taps so newly pushed releases are detected immediately instead of waiting for `raw.githubusercontent.com`'s 5-minute CDN cache.
