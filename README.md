# Hoho Hub Rejoiner

A configurable Roblox experience/server monitor and automatic relaunch helper for Android/Termux. It is designed for Roblox games generally, not for one specific experience.

**Python/Termux version: 0.6.0** · Free  
**Accessibility APK source:** separate, currently unchanged by the Python 0.6.0 work.

> **Important limitation:** Python mode detects whether the Roblox Android process is running. It cannot reliably read Roblox's rendered game UI, so a disconnect screen can remain open while the process is alive. A process-alive result is not proof that the player has rejoined a server. Use the Accessibility APK when UI-level disconnect detection and reconnect-button interaction are required.

## Termux / Python quick start

~~~bash
pkg update
pkg install python
python main.py install
python main.py setup
python main.py start
~~~

The install command resolves a Git commit SHA, downloads a consistent snapshot, stages the files, then replaces the installed modules. It also refreshes the bootstrapper itself. Requests is installed automatically if missing; you can install dependencies manually with:

~~~bash
python -m pip install -r requirements.txt
~~~

Python 3.10 or newer is required.

### Updating an existing installation from 0.5.x

The old bootstrapper did not update its own main.py file. Before using the new updater for the first time, refresh the bootstrapper manually:

~~~bash
pkg install curl
curl -fL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/main.py -o main.py
python main.py install
~~~

If you installed by cloning the repository, use git pull instead, then run python main.py install. After this one-time migration, the 0.6.0 installer refreshes the bootstrapper itself.

## Commands

| Command | Purpose |
|---|---|
| python main.py install | Download/update Python modules from one pinned commit |
| python main.py setup | Detect packages and create config.json |
| python main.py start | Start monitoring |
| python main.py stop | Stop the matching running instance |
| python main.py status | Show process state and last status snapshot |
| python main.py test NAME | Send one manual launch request |
| python main.py update | Check for a newer version and install after confirmation |
| python main.py uninstall | Remove Python-mode files after confirmation |

Run the regression tests on a desktop Python environment:

~~~bash
python -m pip install -r requirements.txt
python -m unittest discover -v
~~~

## Python mode capabilities

- Rooted and non-rooted Android operation.
- Multiple configured Android package IDs, monitored sequentially.
- Place ID, private-server/share URL, access code, and JobId configuration.
- Hysteresis before recovery attempts.
- Loading wait, cooldown, and capped exponential failure backoff.
- Discord webhook notifications with rate-limit handling.
- Atomic configuration/status writes.
- Single-instance lock and PID identity checks.
- Pinned-commit installer with staging and rollback on replacement failure.
- Optional anti-AFK input, disabled by default and guarded by foreground-app checks.

### Recovery behaviour

- **Root:** attempts am force-stop for the configured package, then launches the Roblox link.
- **Non-root:** Android does not generally allow Termux to force-stop another app. The script sends HOME, then requests the Roblox deep link.
- A successful am start result means Android accepted the launch intent. It does **not** prove that Roblox connected to a game server.
- The scheduler is deliberately sequential. The legacy max_concurrent_rejoins setting is accepted for compatibility but does not enable parallel recovery.

### Roblox games and links

This tool is game-agnostic: it can be configured for any Roblox experience, provided you supply the correct Android package, Place ID, and (when applicable) a valid private-server/share link or Job ID. The example configuration is only a template; its Place ID is intentionally blank so it does not silently target a particular game. `name` is your own label and does not select or restrict a game. Different Roblox experiences may use different Place IDs and server-link formats.


The generated direct-app URI uses Roblox's documented roblox://placeId=... parameter form. Roblox currently marks its older deep-link process as deprecated and recommends share links for public links. Existing Roblox HTTPS share links are accepted in private_link; prefer those where available.

- Roblox documentation: [Deep links](https://create.roblox.com/docs/production/promotion/deeplinks)
- Android command reference: [Android Debug Bridge](https://developer.android.com/tools/adb)

## Configuration and privacy

config.json may contain a Discord webhook URL and private-server link/access code. Keep it private and do not commit or share it. The setup wizard writes it atomically and applies restrictive file permissions where supported.

Important settings live under global; each target is an entry under packages. Copy config.example.json as a starting point if you prefer manual configuration.

Custom package IDs can be entered manually. The scanner intentionally avoids guessing from generic executor names because that can add unrelated apps.

## Accessibility APK

The Android source remains in android/ and is a separate recovery path. It can inspect accessibility text and interact with reconnect UI, subject to Android accessibility restrictions. The APK was not changed or runtime-tested as part of the Python 0.6.0 work.

See [docs/MODES.md](docs/MODES.md) and [android/README.md](android/README.md).

## Audit and engineering notes

- [Full audit report](docs/audit/2026-12-08-full-audit.md)
- [Python remediation status](docs/audit/PYTHON-REMEDIATION.md)
- [Audit folder index](docs/audit/README.md)
- [Changelog](docs/CHANGELOG.md)

## License

See [LICENSE](LICENSE). The existing license text is community-specific and should not be assumed to be an OSI-approved open-source license.
