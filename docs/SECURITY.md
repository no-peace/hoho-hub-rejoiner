# Security & Privacy Boundaries

## Sensitive User Data

Your local configuration file (`config.json` for CLI, private `SharedPreferences` for APK) may contain private-server links, access codes, Job IDs, and a Discord webhook URL.

Never commit, upload, or paste into public issues:
- Real `config.json` files or private-server URLs / access codes.
- Discord webhook URLs.
- Roblox passwords, `.ROBLOSECURITY` cookies, recovery codes, or 2FA codes.
- Android release signing keystores (`*.jks`, `*.keystore`, `*.p12`, `signing.env`).

The CLI redacts private links, access codes, Job IDs, and webhook URLs from `config show`, `target list`, the profile picker, logs, and `rejoiner doctor` reports.

## Roblox Authentication

- Roblox sign-in is always manual through the official Roblox app or Quick Login.
- Hoho Rejoiner never requests, collects, stores, or types Roblox usernames or passwords.
- It never reads private Roblox app databases, extracts/replays cookies or session tokens, bypasses CAPTCHA, or automates 2FA.

## On-Device Screenshots & Local OCR

- **Windows CLI:** Streams a temporary PNG from the Roblox display via `adb exec-out screencap` (capped at 8 MiB), runs native `Windows.Media.Ocr`, and immediately deletes the temporary file. UIAutomator XML fallback is capped at 1 MiB, parsed in memory, and removed afterward.
- **Android / Termux CLI:** Streams raw RGBA screencap bytes (capped at 48 MiB) into a downscaled/inverted PGM, runs local `tesseract` (`OMP_THREAD_LIMIT=1`), and immediately deletes both temporary files.
- **Android APK:** Uses `AccessibilityService.takeScreenshot()` (Android 11+) downscaled to `<= 960px` with bundled on-device ML Kit Text Recognition. `HardwareBuffer` and `Bitmap` instances are closed/recycled immediately, and ML Kit native resources are released whenever idle.
- **Zero retention:** Screenshots and OCR text are never logged, persisted, or uploaded anywhere. Rust OCR buffers use `zeroize`.

## Automation Scope

- **CLI:** Sends only package-scoped Android launch intents (`am start`), read-only `dumpsys` display/foreground checks (never capturing screenshots of non-Roblox apps), and (when recovering confirmed disconnects, kicks, Home-screen drops, or backgrounded/zombie crashes) `am force-stop`, plus MuMu VM start/reopen/restart/stop on Windows. Never injects gameplay input, macros, or anti-AFK actions.
- **Android APK:** Accessibility actions are used strictly on Android's **App Info** screen to click **Force stop → OK** when recovering a confirmed disconnect on non-root devices (never opening Storage or touching app data/login; destructive actions such as Uninstall, Archive, Storage, Clear data/storage/cache, Delete, and Disable are explicitly blocked). No gameplay automation, gesture macros, or anti-AFK input exists.

## Subprocess & Network Hardening

- External commands are invoked via argument vectors (never shell-interpolated from user data) with bounded timeouts and stdout/stderr byte caps.
- Every ADB command is scoped to the explicit device serial (`-s SERIAL`).
- Discord webhooks only allow HTTPS requests to `discord.com`, `canary.discord.com`, `ptb.discord.com`, or `discordapp.com` `/api/webhooks/...` with redirects disabled, `allowed_mentions.parse=[]` (no mass mentions), and bounded timeouts.
- Updates (`install.sh`, `install-windows.ps1`, `rejoiner update`, and APK `GitHubUpdater`) enforce HTTPS GitHub URLs and verify **SHA-256** against `SHA256SUMS.txt` before installing.
- Note: The Windows `.exe` is currently unsigned (SHA-256 verifies release integrity, not Authenticode publisher identity, so Windows SmartScreen may prompt on first run). The Android APK is release-signed with a persistent signing key (`allowBackup="false"`, `usesCleartextTraffic="false"`).

## Reporting a Security Issue

Do not post secrets or sensitive account details in a public issue. Share the affected version/platform, minimal reproduction steps, and sanitized logs only.
