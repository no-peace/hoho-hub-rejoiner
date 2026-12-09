# Hoho Hub Rejoiner

Hoho Hub Rejoiner is a configurable Roblox experience/server relaunch helper for Android. It has two separate implementations:

- **Python / Termux (0.6.0):** monitors Android app processes and requests relaunches when a configured process is no longer detected.
- **Accessibility APK (Android source):** an experimental, separate implementation that watches accessibility events and can attempt to interact with visible reconnect UI.

It is intended for **any Roblox experience**, not a particular game.

> **Important: Python cannot detect every disconnect.** It checks whether the configured Android app process exists. A disconnect screen may remain open while that process is alive, and a successful Android launch request does not prove that Roblox joined a server. The APK has a different set of limitations; see [Accessibility APK](#accessibility-apk).

## Python / Termux quick start

Place `main.py` in a working directory on your Android device, open Termux in that directory, then run:

```bash
pkg update
pkg install python
python main.py install
python main.py setup
python main.py start
```

Python 3.10 or newer is required. The installer downloads the Python modules and supporting files from one resolved Git commit, stages the downloads, and attempts to restore replaced files if an installation step fails. It also refreshes `main.py`. The installer installs `requests` with pip if it is missing.

You can install the dependency manually instead:

```bash
python -m pip install -r requirements.txt
```

The setup wizard detects common Roblox Android package IDs. For each package you choose to configure, it asks for a Place ID or a private-server/share link. You must provide at least one valid target. If no package is detected, it offers a generic Roblox package entry; check that the package ID matches the Roblox app installed on your device.

## Updating an existing 0.5.x installation

The old bootstrapper did not update its own `main.py`. Before using the 0.6.0 installer for the first time, refresh that file manually:

```bash
pkg install curl
curl -fL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/main.py -o main.py
python main.py install
```

If you installed by cloning the repository, run `git pull` in the repository instead, then run `python main.py install`. The 0.6.0 installer refreshes the bootstrapper on subsequent installs.

## Commands

Run these commands from the directory containing `main.py`.

| Command | Purpose |
|---|---|
| `python main.py install` | Download or refresh the Python modules and supporting files |
| `python main.py setup` | Run the setup wizard and write `config.json` |
| `python main.py start` | Start the monitor |
| `python main.py stop` | Send a stop signal to the matching running instance |
| `python main.py status` | Show process state and the last saved status snapshot |
| `python main.py test NAME` | Send one manual launch request for a configured name or package ID |
| `python main.py update` | Check for a newer version and offer to install it |
| `python main.py uninstall` | Remove Python-mode files after confirmation |

The `test` command sends a launch request; it does not verify that Roblox joined the experience.

### Running the regression tests

From the repository directory on a desktop Python environment:

```bash
python -m pip install -r requirements.txt
python -m unittest discover -v
```

These are manual regression tests. No CI workflow is configured for this repository.

## Python mode: what it does

- Supports rooted and non-rooted Android devices, subject to Android/OEM restrictions.
- Monitors multiple configured Android package IDs sequentially.
- Supports Place IDs, private-server/share links, access codes, and Job IDs.
- Uses repeated checks before recovery, a loading wait, cooldowns, and capped failure backoff.
- Sends optional Discord webhook notifications, including handling for rate limits.
- Writes configuration and status snapshots atomically.
- Uses a single-instance lock and PID identity checks.
- Installs Python modules from a pinned Git commit and stages downloads before replacement.
- Offers optional anti-AFK input. It is disabled by default and checks the foreground app before sending input.

### Python recovery behaviour

- **Rooted device:** attempts `am force-stop` for the configured package, then requests the configured Roblox link.
- **Non-rooted device:** cannot normally force-stop another app. It sends the HOME key event, then requests the Roblox link.
- If Android accepts the `am start` launch intent, the program records an accepted launch request. This is **not** confirmation of a successful server join.
- Recovery is sequential. The legacy `max_concurrent_rejoins` setting is accepted for compatibility but does not enable parallel recovery.

## Roblox experience configuration

The project is game-agnostic. Configure the Android package ID and a valid target for the experience you want to launch:

- **Place ID:** the numeric Place ID for the Roblox experience.
- **Private-server/share link:** a supported Roblox HTTPS share link, or a supported `roblox://` URI.
- **Access code / Job ID:** optional direct-launch parameters when using a Place ID.

The `name` field is only a label for your configuration entry; it does not choose a game.

### Manual configuration

You can use `config.example.json` as a template, but **do not use the untouched example as `config.json`**. Its Place ID and private link are intentionally blank. Before starting, edit the package entry and provide a valid Place ID or private link for every enabled package. The configuration validator rejects an enabled package with no target.

For example, replace the blank `place_id` value with the numeric Place ID for your chosen Roblox experience:

```json
"place_id": "1234567890"
```

If you use a private-server/share link instead, fill in `private_link`. Keep `config.json` private: it may contain a Discord webhook URL or private-server access information.

Roblox's older direct-app deep-link process is deprecated in its documentation; prefer supported Roblox share links where available. The Python implementation still builds the legacy `roblox://placeId=...` URI when you configure a Place ID without a private link.

- [Roblox deep links documentation](https://create.roblox.com/docs/production/promotion/deeplinks)
- [Android Debug Bridge documentation](https://developer.android.com/tools/adb)

## Accessibility APK

The Android project in `android/` is a separate, experimental implementation. It was **not updated or runtime-tested** as part of the Python 0.6.0 work.

The current source:
- Stores one configured Android package, not a list of packages.
- Listens for accessibility window-state and window-content events from that configured package.
- Looks for a limited set of disconnect/error text phrases.
- After repeated matching events, tries to click a visible **Reconnect**, **Retry**, or **Try Again** control.
- If no matching control is clicked, it attempts to launch the configured Roblox link.
- Does not currently detect a dead Roblox process or independently determine that the app is stuck.
- Does not provide a Start Monitoring button. The accessibility service is connected through Android's Accessibility settings; the app screen provides configuration and a manual test-rejoin action.

Accessibility detection depends on what Roblox exposes through Android's accessibility tree. It may miss dialogs or text that are not exposed as accessible nodes. The current Android source also has unresolved engineering and security work; treat it as experimental rather than a verified recovery solution. See [android/README.md](android/README.md) for the current source-level setup notes and limitations.

Do not assume that running the APK and Python monitor together is safe: both can send launch requests for the same Roblox app.

## Audit and engineering notes

- [Full audit report](docs/audit/2026-12-08-full-audit.md)
- [Python remediation status](docs/audit/PYTHON-REMEDIATION.md)
- [Audit folder index](docs/audit/README.md)
- [Runtime modes guide](docs/MODES.md)
- [Changelog](docs/CHANGELOG.md)

## License

See [LICENSE](LICENSE). The existing license text is community-specific and should not be assumed to be an OSI-approved open-source license.
