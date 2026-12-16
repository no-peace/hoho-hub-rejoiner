# Game profiles, start menu, and setup behavior

**Status date:** 2026-12-17

This document defines the CLI profile model and the user-facing contract introduced with the saved-profile picker. Keep it current when profile behavior, launch routing, or setup changes.

## Profile model

A profile represents one Roblox experience destination plus the Android package that should receive its launch intent. A profile has a unique friendly name. Several profiles may use the same Android package; this is the normal way to save multiple games or servers for one Roblox installation.

Supported destinations:

1. **Public experience:** a numeric Place ID or a public Roblox game URL containing `/games/<place-id>/`. Setup normalizes the URL to its numeric Place ID.
2. **Private/share link:** a supported Roblox HTTPS share/private-server URL or supported `roblox://` URI. The full value is treated as secret configuration.
3. **Private server credentials:** a Place ID plus an access code and optional Job ID.

Only one destination representation is allowed per profile. Existing configuration schema version 1 remains compatible; no migration is required for this feature. Existing profile names, links, access codes, package IDs, and global settings are preserved when the user chooses **Add a game profile**.

## Start behavior

### Default: interactive selection

`rejoiner start`:

1. Loads and validates the saved configuration.
2. Lists every saved profile, including disabled profiles.
3. Shows the friendly name, destination category, public Place ID where applicable, and enabled/disabled state. It never prints private URLs or access codes. The selected package is confirmed after selection and is available in `rejoiner target list`.
4. Lets the user choose a profile or cancel.
5. Checks that the selected Roblox package is installed.
6. Sends the selected profile's saved launch destination to Android using a package-scoped VIEW intent.
7. Starts the foreground process monitor for that one profile.

The launch request is not proof that Roblox joined a server. Android may accept the request while Roblox is already running; the app's deep-link handler determines whether it navigates to the requested experience. Rejoiner acquires the single-instance monitor lock before dispatching the selected launch. It then passes the initial launch state into the monitor so it can wait for process appearance instead of immediately issuing a duplicate recovery request. A cold initial launch is counted only after the process is observed; a request sent while the process was already running is not counted. The CLI can observe process presence only, not the active Roblox server or in-game connection state.

Disabled profiles remain visible so the user can see what is saved. Selecting one displays the command needed to enable it; the picker does not silently change configuration.

### Direct selection

`rejoiner start --target "Profile name"` skips the picker. A package identifier is accepted only when it maps to exactly one profile. If multiple profiles share that package, the user must select by unique profile name.

### All-profile monitoring

`rejoiner start --all` is an advanced mode. It monitors every enabled profile without opening the picker or issuing a single user-selected initial launch.

- **Android / Termux:** process presence is package-scoped on one device, so duplicate enabled package IDs are rejected. Multiple profiles can share a package for interactive selection, but cannot be monitored as separate processes on the same Android installation.
- **Windows:** every enabled account must have a distinct MuMu VM or explicit ADB device assignment. Different VMs may use the same Roblox package because each has its own Android runtime. Rejoiner validates device assignments and creates separate backend/monitor runtimes.

In both modes, process presence does not establish that the Roblox server session is healthy.

## Setup behavior

First-time setup:

- Detect installed Roblox package IDs and suggest the first detected package.
- Use a safe default package ID if detection returns nothing, while clearly telling the user it may need changing.
- Ask for a profile name and destination type.
- Normalize public game URLs into Place IDs.
- Collect private links and access codes through hidden terminal input.
- Use the existing recommended monitoring defaults unless the user opts into advanced settings.
- Make Discord notifications optional.
- Validate the complete configuration before atomically saving it.

When a configuration already exists, setup offers:

1. Add a profile while preserving all existing profiles and settings.
2. Replace the configuration, but only after the user types `REPLACE`.
3. Cancel without modifying anything.

`rejoiner target add` uses the same destination-specific prompts. Removing a profile still requires the explicit `REMOVE` confirmation.

## Secret-handling requirements

- Never print private share URLs, access codes, or webhook URLs in the picker, target list, status, diagnostics, or logs.
- Do not put raw launch URIs in error messages: Android command output may echo private launch parameters.
- Show public Place IDs only where useful; do not expose private server credentials.
- Keep configuration permissions restrictive and continue using atomic writes.
- Avoid asking users to paste private links into ordinary, echoed terminal prompts.

## Future work and verification

- Add an interactive Termux test matrix covering public Place IDs, public game URLs, private share links, and access-code profiles.
- Verify Android's VIEW intent behavior for a selected profile when Roblox is closed and when it is already running.
- Confirm that share links from current Roblox clients are accepted and resolve to the intended server.
- Consider a profile rename/edit command without requiring manual JSON changes.
- Consider a profile-specific launch test that clearly separates “Android accepted intent” from “server joined”.
- Test long profile names and large profile counts in narrow Termux terminal widths.
- [x] Add unit tests for public URL normalization, private-link rejection from the public path, same-package profiles, ambiguous package selection, and `--all` duplicate-package rejection.
- Add interactive Termux tests for keyboard selection, disabled-profile handling, and cancellation.
- Preserve the distinction between process presence and actual session health; do not add claims of successful joining without observable evidence.

Do not add CI or trigger GitHub Actions for this work. Record local and physical-device verification separately.

## MuMu instance setup is separate from game-profile setup

The game-profile wizard and Windows device assignment are separate workflows. A profile stores the Roblox destination and Android package. On Windows, the account-to-device assignment selects a MuMu VM index or an explicit ADB serial; it does not change the game destination.

The Windows controller currently:

1. Reads MuMu's live inventory and displays VM index, instance name, player/Android state, ADB status, and assignment conflicts in the account-management flow.
2. Assigns a selected account to a MuMu VM, or clears the assignment with choice 0.
3. Prevents two account profiles from sharing the same MuMu VM.
4. Preserves explicit ADB serial assignments and clears the alternative assignment when switching device type.
5. Resolves the current ADB endpoint from MuMu inventory at runtime; it does not persist or calculate a port from the VM index.
6. Waits for player, Android, ADB, and Android boot readiness before device operations.
7. Uses independent backend/monitor runtimes for assigned accounts in `rejoiner start --all`.

This implementation has passed local Windows Rust verification. It does not prove independent Roblox account sessions: a previous test used the same Roblox account in two VMs and produced a session conflict. Validate account isolation only with different Roblox accounts and record the exact live results in [the device-testing record](DEVICE-TESTING-AND-MUMU-ADB.md). Do not use copied device identifiers such as IMEI as an instance key.