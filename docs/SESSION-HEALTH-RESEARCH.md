# Android session-health signal research

**Updated:** 2026-12-17  
**Status:** Research and read-only preflight only. No new signal in this document is connected to automatic recovery unless explicitly marked implemented.

## The states must remain separate

A reliable detector must not collapse these into a single "running" boolean:

1. Roblox package is installed.
2. The primary Roblox process exists.
3. Roblox owns the top-resumed Android activity.
4. Roblox has an experience-rendering surface.
5. Roblox is exchanging network traffic with a game server.
6. The client is still attached to a live Roblox experience session.

Each level is stronger than the previous one, but none of the first five alone proves the sixth. A process can survive a disconnect, a foreground app can be sitting on Home/Login, and a network socket can remain open without a healthy experience.

## Signal review

| Signal | What it can establish | Limitations | Current decision |
|---|---|---|---|
| Exact primary process name | The main package process exists | Does not detect kicks, freezes, or disconnected sessions | Implemented; :network/:game alone are ignored |
| dumpsys activity activities | Top-resumed activity/package when permission and output format allow | Field names vary; permission denial and dump timeout must mean Unknown | Implemented as a read-only manual-login preflight |
| dumpsys window | Focused-window package as a fallback | IME/system dialog may own focus while Roblox remains resumed | Implemented only as fallback after activity fields |
| SurfaceFlinger --list | Layer names currently registered with SurfaceFlinger | A surface may exist on Home/lobby or be unrelated to the active game; names vary by Android/renderer | Not implemented; needs sanitized real-device fixtures |
| UIAutomator hierarchy | Accessibility-exposed native nodes, text, IDs and controls | It is not a screenshot and cannot be assumed to expose all custom-rendered game UI | Manual command only; node-structured classifier has synthetic tests |
| /proc/<pid>/net/dev | Network-interface counters in the process's network namespace | Not per-PID or per-socket traffic counters | Rejected as a Roblox-specific liveness signal |
| /proc/<pid>/net/udp | UDP socket table for the process's network namespace | Not a per-process packet counter; socket ownership needs FD/inode correlation and permissions | Not implemented |
| PID-scoped logcat | Log records emitted with a selected PID, if the device supports the option and grants access | Roblox may not emit useful markers; logs may be filtered/absent; other-app logs are restricted on ordinary app UIDs | Diagnostic-only CLI probe implemented; still a candidate signal and not connected to monitoring |

## Explicit Roblox experience-disconnect UI evidence

Roblox documents Error 277 as loss of connection to the game server. Roblox's support article describes it as a client/server connection failure; the client can remain open even though the experience session has ended. Roblox's developer forum also describes the disconnect presentation as an in-client dialog rather than an app-process exit. Therefore, process presence cannot be the primary session-health signal.

The read-only UI classifier now has a separate `ExperienceDisconnected` result for explicit accessibility-visible phrases:
- "Lost connection to the game server"
- "Disconnected from the game"
- "Disconnected from this experience"
- "Error Code: 277" / "Error 277"

Generic wording such as "Your device was disconnected" is deliberately insufficient. The new tests cover the documented disconnect phrase, error code 277, and a generic false-positive candidate.

**Important limitation:** this is currently a classifier capability, not a proven live detector. The known MuMu Roblox hierarchy sample exposed only a generic native alert and did not expose any disconnect text. Roblox's custom-rendered surfaces may not expose their contents through UIAutomator. The classifier is not yet called by the monitor and must not trigger recovery until real logged-in, active-experience, disconnected, and generic-alert fixtures are collected from the target Android image.

A reliable detector should distinguish at least:
1. `ProcessAbsent` — the primary Roblox process is not present.
2. `AppBackgrounded` — another package owns the foreground; this is not by itself proof of a lost server session.
3. `RobloxForegroundUnknown` — Roblox is foreground, but the screen does not expose reliable experience state.
4. `ExperienceActive` — requires a validated positive signal, not merely a Roblox process or SurfaceView.
5. `ExperienceDisconnected` — explicit, validated Roblox disconnect UI evidence.
6. `LoginOrChallenge` — user sign-in or verification is required.
7. `DeviceUnavailable` — the ADB/Android observation itself failed.

Only `ProcessAbsent` and a validated `ExperienceDisconnected` should eventually be eligible for recovery. Backgrounding, generic network warnings, loading, challenge screens, and Unknown must not be treated as a confirmed disconnect.

## Foreground activity probe

The current Windows ADB probe checks these fields in order:

1. `topDisplayFocusedRootTask` (when available; includes the active task's `A=<uid>:<package>` identity)
2. `topResumedActivity`
3. `mResumedActivity` / `ResumedActivity`
4. `mCurrentFocus`
5. `mFocusedApp`

The top-display focused root task is preferred when available, followed by top-resumed/resumed activity, then focused-window and focused-app fallbacks. This ordering matters on MuMu Android 15: its activity dump can list the launcher as an earlier topResumedActivity on display 0 while Roblox owns the focused root task/window on display 2. The parser recognizes the A=<uid>:<package> task form and prefers the active display rather than the first launcher record. Keyboard or system-dialog focus can still differ from the resumed app, so ambiguous results must remain Unknown. If a different package is reliably foreground, rejoiner login status skips UIAutomator rather than dumping another app's hierarchy.

This is not a game-session detector. A Roblox foreground result means only that Roblox owns the resumed activity; it does not distinguish Home, Login, an experience, a modal, or a frozen renderer. The probe is not connected to monitor recovery.


## Live MuMu Android 15 observation (2026-12-17)

A controlled VM 0 test confirmed the multi-display issue:
- VM 0 was started through Rejoiner; VM 1 remained stopped.
- The Roblox package was installed. Before app launch, no Roblox process existed and the Lawnchair launcher was foreground.
- After launching the package's resolved main activity, the primary `com.roblox.client` process appeared.
- `dumpsys activity activities` reported a launcher `topResumedActivity` on display 0, but also reported Roblox as `topDisplayFocusedRootTask`, `ResumedActivity`, and the focused root task on display 2.
- `dumpsys window displays` reported the Lawnchair launcher on display 0 and the Roblox window as `mCurrentFocus`/`mFocusedApp` on display 2.
- The old first-match parser selected Lawnchair and skipped UIAutomator. The parser was corrected to prefer `topDisplayFocusedRootTask`, then top-resumed/resumed activity, and finally focused-window/focused-app fallbacks. This preserves normal single-display top-resumed priority while selecting the correct display on MuMu.
- The device's `logcat --help` advertised `--pid=PID` and `-T TIME`; this confirms option presence only, not that Roblox emits useful markers or that a production monitor should consume them.
- SurfaceFlinger initially showed Roblox splash/activity layers. After the app settled, it exposed `SurfaceView[com.roblox.client/com.roblox.client.ActivityNativeMain]`; this establishes a native SurfaceView for Roblox's activity, not an active 3D experience. It may also exist on Home/lobby, so it is not a sufficient experience-liveness signal.

The test did not interact with Roblox controls, authenticate, capture screen pixels, or retain raw UI hierarchy text. After the parser fix, `rejoiner login status "Main Account"` reported foreground `com.roblox.client`, successfully ran the bounded UIAutomator capture, and returned `Unknown`. A sanitized in-memory structural inspection showed a six-node Roblox hierarchy: root `android.widget.FrameLayout`, two `ScrollView`, two `TextView`, one `Button`, three text-bearing nodes, no password fields, and one clickable node. Resource IDs were limited to a generic alert title/message/button panel and scroll view. No sign-in, challenge, network-error, sign-out, authenticated-navigation, or loading markers were present. No text values or raw XML were printed or retained. This is one real Roblox hierarchy sample, but it does not establish a known logged-in/logged-out state. The command completed without a capture-skipped warning. VM 0 was then stopped through Rejoiner; final inventory confirmed VM 0 and VM 1 stopped. ADB retained an `offline` row for the stopped VM.

## Live screenshot OCR and automatic rejoin validation (2026-12-17)

A second controlled MuMu Android 15 test validated the screenshot/OCR path and its connection to the Rust monitor:

- MuMu VM 0 was running as Android 15 at ADB endpoint `127.0.0.1:16384`; VM 1 remained stopped. The Roblox package was `com.roblox.client`.
- The VM exposes logical displays 0, 2, and 3. The launcher owns display 0; Roblox's focused window and activity are on display 2. `dumpsys display` maps logical display 2 to physical SurfaceFlinger display ID `4619827767814508545`. A default-display screenshot showed the launcher and would have been the wrong evidence.
- Rejoiner now parses the focused-window display, maps it to the physical display ID, captures that display with ADB `screencap -d`, and runs Windows-native OCR. The temporary screenshot is deleted from both host and device after recognition. No OCR text or image was persisted.
- On the Blox Fruits `Pick A Side` screen, OCR supplied generic gameplay evidence (including Bounty/Honor/team-related text); `rejoiner login status "Main Account"` reported likely inside a Roblox experience. This is visual evidence, not authoritative proof of server connectivity.
- A controlled temporary Wi-Fi interruption produced Roblox's in-client `Disconnected` dialog with the text "Please check your internet connection and try again" and Error Code 1026. The classifier returned `NetworkError`, even though the Roblox process remained running.
- After Wi-Fi restoration, a manual launch request returned to the Blox Fruits loading screen and then to likely active experience state.
- The monitor now performs asynchronous visual probes every 15 seconds, requires two consecutive explicit disconnect/network-error observations, and expires pending probes/observations after 45 seconds. Loading, Unknown, backgrounding, stale observations, and ADB/device errors do not trigger session rejoin.
- In the automatic test, `rejoiner start --all` displayed the active experience. After a controlled 20-second Wi-Fi interruption and restoration, the monitor displayed `Network or connection error`, then `rejoining` with "A confirmed Roblox disconnect was detected; rejoin requested". It subsequently displayed `Loading` and finally `running` with "Likely inside a Roblox experience". The process remained alive, so the cold-start counter correctly remained at zero.
- The monitor was stopped with `rejoiner stop`. MuMu VM 0 was left running, Wi-Fi was verified enabled, and Roblox remained in the experience. No VM shutdown/restart, APK changes, CI, or GitHub Actions were used.

This validates one end-to-end live recovery cycle on one Roblox game and one MuMu Android 15 instance. It does not establish that all Roblox games expose equally readable gameplay text, nor does it prove server connectivity independently of the client UI. The generic classifier must be validated on additional games before claiming broad detection accuracy.

## Second-experience observation — Natural Disaster Survival (2026-12-17)

A follow-up live test successfully entered Natural Disaster Survival (Place ID 189707) on MuMu Android 15 VM0. The previous apparent tap failure was a coordinate-selection error: the screenshot showed Roblox's idle-disconnect dialog (Error Code 278), not the game-details Play button. Android's input service confirmed logical display 2 was focused and had a touchscreen viewport; injecting a touch at the actual Reconnect control restored the experience. After dismissing an in-game overlay and accepting the experience's welcome prompt, a live round began and displayed a Sandstorm warning, the player's avatar, and the standard mobile movement/jump controls.

Despite the visible active round, `rejoiner login status "Main Account"` returned `Unknown (no reliable experience indicator)`. The current OCR classifier's two-marker threshold did not match this game's visible HUD. This is a confirmed false-negative for one active-game screenshot. Do not solve it by adding Natural Disaster Survival-specific terms or by broadly lowering the text threshold; either would risk game-specific overfitting and false positives.

### Candidate visual signal: paired mobile controls

A local, temporary OpenCV Hough-circle experiment found the expected left movement-control circle and right jump-control circle together in the lobby and active-round captures. The pair was absent in the idle-disconnect dialog capture and was not jointly detected in an obstructed key-overlay capture. This suggests that paired Roblox mobile controls may provide a useful non-text positive signal when Roblox is running on an Android touchscreen emulator.

This remains exploratory, not a production signal. Evidence is limited to one Roblox experience, one MuMu Android 15 image, and a handful of screenshots. Other experiences can hide, replace, move, or restyle controls; overlays can also produce circular shapes. The experiment used OpenCV on the test host, which is not a project dependency. No image classifier has been added, no raw screenshots or OCR text were committed, and the candidate must not influence automatic recovery until tested against Roblox Home, details, loading, lobby, active gameplay, disconnect, and modal states across multiple experiences and device layouts.

### Follow-up control-detector validation — 2026-12-17

The paired-control experiment was repeated with explicit non-game and second-experience baselines. Screenshots were captured from the Roblox Home screen, Natural Disaster Survival, and the configured Blox Fruits experience. The test host used temporary OpenCV scripts only; no OpenCV dependency or production image-processing code was added.

Observed results:
- Natural Disaster Survival lobby/welcome screen and two later in-round captures showed the same left movement joystick and right jump control at the expected lower-corner positions. A simple Hough-circle detector found a pair in all three.
- The same Hough-circle approach also reported a false pair on Roblox Home because Home contains other circular UI elements. It is therefore not suitable as a production detector by itself.
- A stricter normalized template-matching experiment used 220×220 crops of the Natural Disaster Survival joystick and jump controls. Scores were 1.00/1.00 on the lobby and both in-round captures, but only 0.414/0.129 on Roblox Home, 0.236/0.252 on the Blox Fruits team-selection screen, and 0.248/0.229 on a Roblox in-game menu screenshot. The leave-confirmation overlay, which dims the controls behind it, scored 0.623/0.549. These are exploratory scores from a template taken from the same emulator/game session, not a calibrated threshold or independent cross-device validation.
- The Blox Fruits team-selection screen had no matching mobile-control templates, but the existing OCR classifier reported `ExperienceActive` from visible game UI text such as team, Bounty, and Honor. That is an in-experience visual indication, not proof of server connectivity.
- Roblox Home remained `Unknown` in the production CLI. This is the expected fail-closed result for an authenticated Home screen.

The combined evidence supports a possible *supplementary* mobile-control signal when OCR is inconclusive, but it does not yet justify implementation. A robust implementation would need multi-scale matching, brightness/modal handling, orientation and resolution variation, multiple game experiences, and negative fixtures for Home, game details, loading, reconnect dialogs, and unrelated circular UI. A one-game screenshot template must never be used as a standalone recovery trigger.



The monitor was deliberately not started for this test: the saved account target still points to Blox Fruits (Place ID 2753915549), so recovery could have launched the wrong game. VM0 was left running and VM1 was not touched. This test establishes a successful second-experience join and a detection false-negative; it does not establish automatic rejoin compatibility for Natural Disaster Survival.

## /proc and network counter correction

/proc/<pid>/net exposes network information for the process's network namespace, not counters owned by that PID. In particular, /proc/<pid>/net/dev reports interface-level statistics, so sampling it cannot attribute RakNet traffic to Roblox.

A possible future investigation is to enumerate /proc/<pid>/fd socket symlinks, extract socket inodes, and correlate them with the namespace's UDP tables. Even then:
- access to another app's /proc/<pid>/fd may be denied;
- UDP table fields do not provide simple per-socket byte/packet deltas;
- socket presence is not proof of a healthy server session;
- a Roblox client may legitimately be quiet while idle or loading.

Do not implement a "zero traffic means disconnected" rule from interface counters.

## PID-scoped logcat

Android's logcat command-line options vary by OS image. Query `adb shell logcat --help` on the actual device before relying on `--pid` or timestamp-cursor options. ADB shell may have log-reading privileges that an ordinary Termux app UID does not; normal apps cannot assume they can read other apps' logs. Even with PID filtering, absence of a matching line is not evidence of a healthy session.

Current Android/AOSP findings:
- `--pid=PID` is a native logcat filter for one process; AOSP passes the PID into the logger-list allocation API rather than filtering text in a shell pipeline.
- `-t N` requests the most recent N log entries and implies dump-and-exit; `-T N` requests a tail cursor but does not imply dump-and-exit. `-T TIME` supports timestamp-based reads, but time precision, clock changes, and device support need validation before it is used as a persistent cursor.
- `-m N` limits emitted matches; `-e REGEX` filters messages. Regex filtering must not be treated as proof that unrecognized logs are irrelevant.
- Android's documentation explicitly says available options depend on OS version and some options are root-only. Access to other UIDs' logs is restricted to root/log/system users.
- A bounded one-shot diagnostic candidate is `logcat -d -t 80 --pid=PID`. The Windows CLI now exposes `rejoiner adb logcat-probe SERIAL PACKAGE`. It checks whether the device advertises `--pid` and `-t`, obtains the current package PID, performs one bounded PID-scoped read (65,536 stdout bytes, 4,096 stderr bytes, 10-second timeout), and checks the PID again afterward. It prints only capability/read outcome and captured byte count; raw log lines are discarded and never persisted or printed.
- `src/command.rs::run` remains the general unbounded-output API for existing callers. `run_bounded` is used for the diagnostic command and provides independent stdout/stderr byte caps with continuous pipe draining. Truncation, permission denial, timeout, PID change, unsupported options, failed process lookup, and empty output are reported as inconclusive/Unknown diagnostic outcomes. The probe does not parse log messages, infer session health, or affect monitor/recovery decisions.
- Runtime validation against MuMu Android 15 remains pending. The probe must only be run after a VM is already ready and the Roblox process is already running; it must not start, stop, or restart any VM.

If this is later prototyped:
- use the current primary Roblox PID and reset any cursor whenever it changes;
- use bounded in-memory stdout/stderr capture in addition to logcat's entry-count limit;
- parse only explicit markers confirmed in sanitized real Roblox logs across multiple states;
- never persist or print raw Roblox log lines;
- treat unsupported flags, permission denial, empty output, truncated output, PID changes, and parser uncertainty as Unknown;
- keep the result diagnostic-only until false-positive/false-negative rates are measured.

## UIAutomator and native rendering

UIAutomator returns an accessibility-node hierarchy, not the screen's pixels. Native Android controls and exposed accessibility nodes can be classified. Custom-rendered surfaces may not expose their internal game HUD or Lua UI as ordinary Android nodes. The exact Roblox Android rendering behavior must be verified with sanitized fixtures rather than assumed from the presence of a SurfaceView.

The current classifier now retains per-node class, resource ID, text, content description, password/clickable flags, and parent index. It requires structural evidence for login controls and recognizes resource-ID markers. Its tests are synthetic; real Roblox screen accuracy is still unverified.

UIAutomator must remain out of the 1.5-second healthy polling loop. It is currently invoked only by the explicit manual login status command, and no monitor recovery decision consumes its result.


### UIAutomator exit-status behavior on MuMu

On the same MuMu Android 15 image, `uiautomator dump --compressed` returned exit code 139 for both Android Settings and Roblox while still writing valid, parseable XML. The Settings control produced 22 nodes; the Roblox capture produced six nodes. This confirms why the ADB implementation must validate the bounded output file independently of the process exit code. One earlier Roblox attempt returned `null root node returned by UiTestAutomationBridge`; a later attempt succeeded, so capture failure appears state/transition-dependent. The UIAutomator help output exposes only `--compressed` and a destination path; no display-selection option was advertised. The Roblox hierarchy root was positively identified as `com.roblox.client`, so the later `Unknown` result was due to insufficient classification evidence rather than a wrong-package dump. Marker checks were performed in memory only and returned false for login, challenge, network/error, sign-out, authenticated-navigation, and loading indicators. A synthetic regression test now models this sanitized six-node alert shape and asserts `Unknown`. Do not broaden the classifier to guess from a generic alert dialog.

## APK accessibility bridge

The optional Android APK bridge remains outside the current implementation scope. Do not add APK dependencies or change RejoinAccessibilityService.kt as part of this Rust/Windows workstream. Any future bridge requires an authenticated, versioned, minimal IPC contract, stale-heartbeat handling, and real-device validation before its state can influence recovery.

## Next validation sequence

1. Capture sanitized UI hierarchy fixtures on MuMu for logged-out, authenticated Roblox Home, challenge, network error, and active experience states. Never commit raw account identifiers or private text.
2. Capture dumpsys activity activities, dumpsys window, and SurfaceFlinger --list for the same states; record only the minimum relevant package/layer identifiers.
3. Verify which fields and commands are available on MuMu Android 15 and on a normal Android device. Permission denial must remain Unknown.
4. Prototype optional PID-scoped logcat only after confirming runtime support and ADB shell access.
5. Define a structured observation type only after the fixture matrix establishes reliable meanings for Absent, BackgroundOrCached, ForegroundIdle, and ForegroundActive.
6. Keep monitor recovery fail-closed until real-screen false-positive and false-negative rates are measured.

## References

- [Roblox Support: Error Code 277 — Lost connection to the game server](https://en.help.roblox.com/hc/en-us/articles/36795858515860-Error-Code-277-Lost-connection-to-the-game-server-please-reconnect-Please-check-your-internet-connection)
- [Roblox Developer Forum: Reconnect to Game, Improved Join and Teleport errors](https://devforum.roblox.com/t/reconnect-to-game-improved-join-and-teleport-errors/195983)
- [Android dumpsys documentation](https://developer.android.com/tools/dumpsys)
- [Android logcat command-line documentation](https://developer.android.com/tools/logcat)
- [Android AccessibilityNodeInfo reference](https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo)
- [OWASP MASTG: Inspecting the UI Hierarchy](https://mas.owasp.org/MASTG-TECH-0177/)
- [Linux kernel procfs documentation](https://docs.kernel.org/filesystems/proc.html)
- [AOSP logcat implementation and option help](https://android.googlesource.com/platform/system/logging/+/refs/heads/main/logcat/logcat.cpp)

## Classifier complexity and allocation optimization — 2026-12-17

The XML classifier previously re-scanned the complete node list for each challenge label and candidate login button. With the 20,000-node input ceiling, adversarial or unusually large hierarchies could cause quadratic work. It now builds a per-parent sibling summary in one pass, then performs constant-time lookups for challenge controls and login fields. A regression fixture with 8,000 sibling nodes exercises the large-flat-hierarchy path.

The OCR classifier previously allocated a `HashSet` containing every distinct non-generic content word on every probe. The existing acceptance rule only needs two distinct gameplay markers and five distinct content words. It now tracks those bounded thresholds directly and exits the token scan once both are satisfied. Existing classification fixtures continue to pass; the evidence threshold and fail-closed behavior were not relaxed.

This is a CPU/allocation optimization only. It does not improve Natural Disaster Survival recognition, add a new visual detector, or establish live server connectivity. The detector research conclusions remain unchanged: naive Hough circles are unsafe, and the sampled template matching is not production-ready.

## Follow-up hot-path allocation work — 2026-12-17

The UI hierarchy parser now aggregates direct-child facts into the parent node while parsing. A separate sibling `HashMap` and post-parse scan are no longer required. The classifier still checks only direct siblings for login fields and challenge controls, so the structural evidence rules are unchanged. This reduces temporary data structures and avoids a second pass over the parsed hierarchy.

OCR normalization now writes directly into a pre-sized zeroizing string while collapsing whitespace and applying ASCII lowercase conversion. The previous implementation built a temporary vector of word slices and then joined them into a second string. Mixed tabs/newlines/repeated whitespace are covered by a regression test. No OCR markers, thresholds, or recovery rules changed.

These changes target per-probe CPU and allocation overhead. No benchmark suite has yet quantified the speedup, so no percentage improvement is claimed.

## Screenshot transport optimization — 2026-12-17

The screenshot path previously issued a remote `screencap` to `/data/local/tmp`, a separate `adb pull`, and a remote `rm`. It now uses ADB's `exec-out` transport to stream the PNG bytes directly to a host-side temporary file. The command runner directs stdout to a file rather than decoding PNG bytes as UTF-8 or buffering the complete image in a Rust `String`. Stderr remains drained, process execution remains timeout-bounded, and the existing 8 MiB file-size check still runs before OCR. The host temporary file is removed after OCR or on capture failure.

A MuMu Android 15 VM0 probe confirmed that `exec-out screencap -d <physical-display> -p` produced a valid PNG (704,586 bytes). The production release subsequently completed `login status` through the new path and still returned `Unknown` for the current screen. This validates transport compatibility, not improved game-state detection. The binary file-output helper has unit tests for raw byte preservation and timeout handling. One production command timing sample was about 4.1 seconds; a previous sample was about 4.7 seconds, but the measurements are not controlled and should not be treated as a measured performance gain.


## Idle-disconnect message handling — 2026-12-17

A live MuMu Android 15 VM0 screenshot showed Roblox's native disconnect dialog with the exact text: "You were disconnected for being idle 20 minutes (Error Code: 278)", plus a Reconnect control. The Roblox process remained in the foreground. This is a distinct session-ended state even though it is not a network failure.

The OCR and UI hierarchy classifiers now recognize the explicit phrase "disconnected for being idle" as `ExperienceDisconnected`. They do not classify the number 278 by itself, and generic occurrences of "idle" remain insufficient. Regression tests cover the exact message in both OCR text and a TextView hierarchy node. The monitor's existing two-consecutive-observation requirement remains unchanged; no new recovery shortcut was added.

The same emulator session's Reconnect action returned to Blox Fruits loading and then its "Pick A Side" screen. The production CLI classified that team-selection screen as `ExperienceActive` from visible game UI text, although the player had not selected a team. This confirms the current state label means Roblox is rendering experience UI, not that the player is in ordinary gameplay or that server connectivity is independently verified. The paired mobile-control candidate was absent on this team-selection screen, reinforcing that it can only be supplementary.

Roblox's current official error-code index does not list code 278. The implementation therefore keys off the observed explicit message phrase rather than treating the numeric code as authoritative. References: [Roblox Error Codes](https://en.help.roblox.com/hc/en-us/articles/36639955031060-Roblox-Error-Codes); [Roblox Wiki error reference](https://roblox.fandom.com/wiki/Error). The latter is community-maintained and is contextual research, not an official Roblox specification.

This remains one observed idle-disconnect screen on MuMu Android 15. The classifier change has synthetic regression coverage; the idle-timeout message has not yet been reproduced in a second Roblox experience or on physical Android hardware. VM0 remains running, VM1 was not touched, and the temporary screenshots used in this test were deleted.


## Roblox mobile-control detector: platform variability research — 2026-12-17

Official Roblox documentation confirms that default mobile controls are not a universal property of an active experience:

- `DevTouchMovementMode` supports `UserChoice`, `DynamicThumbstick`, `Thumbstick`, `ClickToMove`, and `Scriptable`. `ClickToMove` uses tap-to-move with a jump button; `DynamicThumbstick` places a virtual thumbstick where the player first touches the lower screen and uses a separate jump button. `Scriptable` allows the experience to define its own controls.
- Experiences can disable the default touch controls through `GuiService.TouchControlsEnabled = false`.
- Roblox's mobile-input guidance explicitly calls out device orientation and cross-platform input differences.
- Roblox announced updated default thumbstick and jump-button positions and sizes on April 30, 2026.

Primary references:
- [Roblox Creator Hub: DevTouchMovementMode](https://create.roblox.com/docs/reference/engine/enums/DevTouchMovementMode)
- [Roblox Creator Hub: Disable Default UI](https://create.roblox.com/docs/players/disable-ui)
- [Roblox Creator Hub: Mobile input](https://create.roblox.com/docs/input/mobile)
- [Roblox announcement: Character Controller Library update](https://devforum.roblox.com/t/full-release-the-future-of-character-movement-character-controller-library/4565267)

### Detector implications

The paired thumbstick/jump detector can only be an optional positive hint when both controls are visibly present. It must not:
- treat missing controls as evidence of Home, loading, or disconnect;
- assume fixed pixel coordinates, dimensions, or one control scheme;
- require the default Roblox controls for an experience to be considered active;
- infer server connectivity or a healthy session from a static screenshot;
- trigger recovery by itself.

The observed Hough-circle false positive on Roblox Home remains disqualifying for a circle-only detector. The earlier one-template correlation experiment is also insufficient: it used one game, one emulator, and a small set of screenshots, and a dimmed leave-confirmation overlay retained substantial similarity.

A future prototype should be a multi-signal *candidate hint*, not a binary state classifier. It should first normalize image coordinates to display dimensions and inspect several scale ranges. Candidate evidence could combine control-shape geometry, local contrast/edge structure, expected relative regions, and temporal persistence across independent captures. Each feature must be tested against negative UI states. Template correlation alone is not robust to restyling, transparent controls, scaling, brightness, or overlays.

### Required validation matrix before implementation

Collect a labeled, sanitized image set on at least two Roblox experiences and more than one display size/orientation. Include:
1. Roblox Home and experience details.
2. Experience loading and teleport transitions.
3. Lobby and active gameplay.
4. In-game menu, chat, inventory, and leave-confirmation overlays.
5. Explicit disconnect and reconnect dialogs.
6. Screens with controls hidden, custom controls, click-to-move, or no visible default controls.
7. Dimmed/brightened images and UI elements partially occluded by overlays.

For every sample, record only state label, display dimensions/orientation, experience identifier if public, and detector feature scores. Do not commit account identifiers, raw OCR text, or private screenshots. Split evaluation by experience/device rather than randomly splitting near-identical screenshots. Report false-positive and false-negative counts per state, and choose thresholds on held-out samples.

### Current decision

No production visual-control detector is justified yet. The official platform variability makes a universal control-presence detector impossible by design, while the current sample set is too small to calibrate a supplementary positive hint safely. Continue gathering independent fixtures and improve the test harness first. Until then, retain the existing OCR classifier and fail-closed `Unknown` behavior. The monitor's two-observation disconnect requirement remains unchanged.
