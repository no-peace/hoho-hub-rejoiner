# Storage Locations & Data Lifecycle

Run `rejoiner paths` to print exact resolved directories for your CLI installation.

## Android / Termux CLI

| Data | Default Path | Purpose |
| :--- | :--- | :--- |
| Executable | `$PREFIX/bin/rejoiner` | Installed CLI binary |
| Configuration | `$HOME/.config/hoho-rejoiner/config.json` | Profiles, destinations, speed settings, optional webhook |
| Application data | `$HOME/.local/share/hoho-rejoiner/` | Persistent status and metadata |
| Logs | `$HOME/.local/state/hoho-rejoiner/logs/` | Operational logs |
| Diagnostic reports | `$HOME/.local/state/hoho-rejoiner/reports/` | Redacted `rejoiner doctor` JSON reports |
| Runtime / control | `$HOME/.cache/hoho-rejoiner/` | Local monitor lock and stop socket |

Unix directories are created with `0700` owner-only permissions.

## Windows CLI

| Data | Default Path | Purpose |
| :--- | :--- | :--- |
| Executable | `%LOCALAPPDATA%\Programs\HohoRejoiner\rejoiner.exe` | Installed CLI binary (added to user `PATH`) |
| Configuration | `%APPDATA%\hoho-rejoiner\config.json` | Profiles, MuMu/ADB assignments, speed settings, optional webhook |
| Application data | `%LOCALAPPDATA%\HohoRejoiner\hoho-rejoiner\` | Persistent application data |
| Logs | `%LOCALAPPDATA%\HohoRejoiner\State\hoho-rejoiner\logs\` | Operational logs |
| Diagnostic reports | `%LOCALAPPDATA%\HohoRejoiner\State\hoho-rejoiner\reports\` | Redacted `rejoiner doctor` JSON reports |
| Runtime / control | `%TEMP%\hoho-rejoiner\` | Monitor lock, stop token, and transient OCR files (deleted immediately) |

### XDG Overrides

Setting `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, or `XDG_RUNTIME_DIR` overrides the default base roots before `hoho-rejoiner` is appended.

## Android APK (`com.hohohub.rejoiner`)

- **Settings & cached live rules:** Private app `SharedPreferences` (`hoho_rejoiner`). Android cloud backup is disabled (`android:allowBackup="false"`).
- **Update staging:** Private app `cacheDir/updates/` (verified APK files are deleted immediately after `PackageInstaller.Session` commit or failure).
- **OCR captures:** Processed in memory (`HardwareBuffer` / downscaled `Bitmap`) and recycled immediately; root fallback uses a single temporary cache file deleted right after scan.

## Upgrades & Uninstall

- **Upgrades:** Preserve `config.json` / APK preferences automatically. Both CLI installers keep a temporary rollback copy of the previous binary until the new binary passes `--version`.
- **Uninstall CLI (Windows & Termux):** Run `rejoiner uninstall` to stop any running monitor and cleanly remove the executable, config/data/state/cache directories, and PATH or shell alias entries. (On Termux, `uninstall.sh` also works and asks before deleting user data.)
- **Uninstall APK:** Uninstall normally via Android Settings → Apps, which removes all private app storage.
