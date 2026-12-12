# Hoho Hub Rejoiner

Hoho Hub Rejoiner is a configurable Roblox experience/server relaunch helper for Android. It has two separate implementations:

- **Python / Termux (0.6.0):** monitors Android app processes and requests relaunches when a configured process is no longer detected.
- **Accessibility APK (Android source):** Android-native implementation that watches accessibility events and can attempt to interact with visible reconnect UI. Root is optional.

It is intended for **any Roblox experience**, not a particular game.

## Supported platforms and free prerequisites

| Environment | Supported | What to install |
|---|---|---|
| Android 7.0+ APK | Yes | Roblox Android + Hoho Rejoiner APK. No root or terminal app required. |
| Android / Termux Python | Yes | Termux from [F-Droid](https://f-droid.org/packages/com.termux/) or [official GitHub releases](https://github.com/termux/termux-app/releases), plus Python. |
| Windows / macOS / desktop Linux | Build tools only | Android Studio is free and can build the APK, but the Python monitor does not control desktop Roblox clients. |
| Android emulator / cloud phone | Device-dependent | Android/Termux or APK mode; test process visibility, accessibility and battery restrictions on that image. |

Install Termux and its add-ons from the **same distribution source**; F-Droid and GitHub APK signatures are not interchangeable. The Termux app itself is free. The optional [Termux:Boot](https://f-droid.org/packages/com.termux.boot/) add-on can start a Python script after reboot; it is not required for normal use. Review the official [Termux installation notes](https://github.com/termux/termux-app#installation).

For APK users, Android Studio is only needed if you are building from source: [download Android Studio](https://developer.android.com/studio). Gradle downloads the project's dependencies automatically, including libsu. You do not need to install libsu, RootBeer, Shizuku, Magisk, or Termux just to use the APK. Root is optional; do not root a device solely for this app.

> **Important: Python cannot detect every disconnect.** It checks whether the configured Android app process exists. A disconnect screen may remain open while that process is alive, and a successful Android launch request does not prove that Roblox joined a server. The APK has a different set of limitations; see [Accessibility APK](#accessibility-apk).

## Python / Termux quick start

Install Termux from [F-Droid](https://f-droid.org/packages/com.termux/) or the [official GitHub releases](https://github.com/termux/termux-app/releases). Open Termux and run:

```bash
pkg update && pkg upgrade
pkg install git python
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
python main.py install
python main.py setup
python main.py start
```

The setup wizard asks for your Roblox package and experience target. Keep the optional Discord webhook blank if you do not need notifications. Root is not required for link launching; without root, Python mode cannot force-stop Roblox.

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
- Offers optional anti-AFK input. It is disabled by default and only attempts taps when a root shell is available; ordinary Termux input injection is not assumed to work.

### Python recovery behaviour

- **Rooted device:** attempts `am force-stop` for the configured package, then requests the configured Roblox link.
- **Non-rooted device:** cannot normally force-stop another app. Python mode does not send HOME because Android may deny input injection and HOME would only interrupt the foreground app. It requests the configured Roblox link without claiming to stop Roblox.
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

The Android project in `android/` is a separate Android-only implementation. It has been updated with asynchronous libsu root handling, safer configuration validation, a start/pause control, and bounded background accessibility scans. It remains unverified on physical devices and across Android/OEM versions.

The current source:
- Stores one configured Android package, not a list of packages.
- Listens for accessibility window-state and window-content events from that configured package.
- Looks for a limited set of disconnect/error text phrases.
- After repeated matching events, tries to click a visible **Reconnect**, **Retry**, or **Try Again** control.
- If no matching control is clicked, it attempts to launch the configured Roblox link.
- Does not currently detect a dead Roblox process or independently determine that the app is stuck.
- Requires both Android Accessibility to be enabled in system settings and the app-level Start Monitoring control to be enabled.

Accessibility detection depends on what Roblox exposes through Android's accessibility tree. It may miss dialogs or text that are not exposed as accessible nodes. The Android source still needs physical-device and OEM testing; treat automatic recovery as best-effort rather than guaranteed. See [android/README.md](android/README.md) for the current source-level setup notes and limitations.

Do not assume that running the APK and Python monitor together is safe: both can send launch requests for the same Roblox app.

## Audit and engineering notes

- [Full audit report](docs/audit/2026-12-08-full-audit.md)
- [Python remediation status](docs/audit/PYTHON-REMEDIATION.md)
- [Audit folder index](docs/audit/README.md)
- [Runtime modes guide](docs/MODES.md)
- [Changelog](docs/CHANGELOG.md)

## License

See [LICENSE](LICENSE). The existing license text is community-specific and should not be assumed to be an OSI-approved open-source license.
