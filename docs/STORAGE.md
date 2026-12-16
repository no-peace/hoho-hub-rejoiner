# Storage locations and data lifecycle

This document describes the paths selected by the current `src/paths.rs` implementation. Environment overrides can change the defaults. Run `rejoiner paths` on the target machine to print the actual resolved paths.

## Android / Termux defaults

| Data | Default path | Purpose |
|---|---|---|
| Configuration | `$HOME/.config/hoho-rejoiner/config.json` | Profiles, package IDs, game destinations, monitoring settings, optional Discord webhook |
| Application data | `$HOME/.local/share/hoho-rejoiner/` | Persistent application data |
| Logs | `$HOME/.local/state/hoho-rejoiner/logs/` | Operational log and rotated log |
| Diagnostic reports | `$HOME/.local/state/hoho-rejoiner/reports/` | Timestamped doctor JSON reports |
| Runtime/control | `$HOME/.cache/hoho-rejoiner/` | Local monitor coordination and runtime files |

The directories are created with owner-only directory permissions (`0700`) on Unix-like systems. Files containing configuration and operational data are intended to remain private to the Termux user.

## Windows defaults

| Data | Default path | Purpose |
|---|---|---|
| Configuration | `%APPDATA%\hoho-rejoiner\config.json` | Profiles, MuMu/ADB assignments, game destinations, monitoring settings, optional Discord webhook |
| Application data | `%LOCALAPPDATA%\HohoRejoiner\` | Persistent application data |
| Logs | `%LOCALAPPDATA%\HohoRejoiner\State\hoho-rejoiner\logs\` | Operational log and rotated log |
| Diagnostic reports | `%LOCALAPPDATA%\HohoRejoiner\State\hoho-rejoiner\reports\` | Timestamped doctor JSON reports |
| Runtime/control | `%TEMP%\hoho-rejoiner\` | Runtime coordination and control files |

The Windows path resolver uses `APPDATA`, `LOCALAPPDATA`, and `TEMP` when available. If an environment variable is missing, it uses the corresponding per-user Windows fallback. Windows access control is provided by the user's profile directory; this module does not currently apply a custom Windows ACL.

## Environment overrides

The path resolver honors:

- `XDG_CONFIG_HOME`
- `XDG_DATA_HOME`
- `XDG_STATE_HOME`
- `XDG_RUNTIME_DIR`

These override the platform defaults before the application-specific `hoho-rejoiner` directory is appended. On Windows, the default roots are derived from APPDATA/LOCALAPPDATA/TEMP; XDG variables, if explicitly set, take precedence.

## What is stored in configuration

The JSON configuration can contain:

- Named Roblox game/account profiles.
- Roblox Android package identifiers.
- Place IDs and public game destination details.
- Private-server links, private access codes, and Job IDs.
- Enabled/disabled flags and monitoring/retry settings.
- Windows MuMu VM index / auto-start assignment or an explicit ADB serial.
- Optional Discord webhook URL.
- Configuration schema version.

Treat this file as sensitive. Do not commit it, upload it to an issue, or paste it into chat. Use redacted command output and sanitized diagnostics when reporting a problem.

## Windows Credential Manager

The Windows-only `credentials` command stores an optional Roblox username/password pair as a generic credential in the current Windows user's Credential Manager.

- Target namespace: `HohoRejoiner/Roblox/<account-name>`
- The username is stored in the Credential Manager username field.
- The password is stored in its credential blob.
- It is not written to `config.json`, log files, doctor reports, or repository files.
- `credentials status` reports presence only.
- `credentials remove` deletes the entry.
- `credentials set` prompts for the username and hides password input.
- Retrieved passwords are represented by a `SecretString` backed by the pinned `zeroize` crate (`zeroize = 1.8.2`); the wrapper's `Debug` output is redacted.
- The password's application-owned UTF-8 and temporary UTF-16 buffers are zeroized on drop. This is best-effort and does not prove that Windows, the allocator, or other internals retain no copies.
- The username is not stored in the password blob; the retrieved username is currently an ordinary in-memory `String` and must not be logged or persisted.

**Important:** Credential retrieval is currently an internal foundation only. The monitor does not use the saved credentials and Rejoiner does not automatically sign into Roblox. Do not store credentials unless you understand that this feature is not yet used for login recovery. Never put credentials, cookies, or session tokens into a bug report.

## Backups, upgrades, and uninstall

- Installer upgrades replace the executable; they do not intentionally replace the user configuration.
- The Termux uninstaller preserves configuration, logs, and reports by default. Data deletion requires a separate explicit confirmation.
- Back up configuration only to a location you control and protect it as sensitive data.
- Do not include real credentials, private links, access codes, or webhook URLs in example files or test fixtures.

## Inspect resolved paths

```sh
rejoiner paths
```

This is the authoritative way to confirm paths for the running installation.
