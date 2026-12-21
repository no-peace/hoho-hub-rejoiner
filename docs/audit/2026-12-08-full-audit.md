# Full source audit — 2026-12-08

## 1. Executive summary

**Repository:** no-peace/hoho-hub-rejoiner  
**Baseline branch:** main  
**Baseline commit:** 0e3d946 (reviewed 0.5.2 snapshot)  
**Remediation branch:** improve/python-core-hardening (merged to main)  
**Primary scope:** Python/Termux implementation  
**Secondary scope:** Android Accessibility APK source review; no APK changes in this work.

The project has a useful split between a lightweight Termux process monitor and an AccessibilityService-based UI recovery path. The Python code is small enough to maintain, uses Android's existing command-line tools, and already has configuration, multiple package entries, cooldowns, webhooks, and an updater.

The main weakness is observability: ordinary Termux Python can see whether an Android process exists, but it cannot reliably inspect Roblox's rendered UI or determine whether a server session is connected. The earlier implementation treated process/activity visibility as stronger evidence than it really is and described launch acceptance as rejoin success. Python 0.6.0 changes make these distinctions explicit rather than claiming a capability the platform does not provide.

The remediation changes have been merged to main. The Python regression matrix was run during the initial remediation and passed on Python 3.10–3.13; the workflow was subsequently removed at the user's request. Do not initiate further CI runs. Physical Android/Termux behavior remains unverified.

### Overall assessment

- **Architecture:** sensible foundation; two implementations cover different Android capabilities.
- **Python reliability:** materially improved, but still process-level only and sequential.
- **Python security:** improved around configuration, subprocess arguments, URLs, updater consistency, and PID handling.
- **APK:** deferred; several security and responsiveness issues remain.
- **Release readiness:** do not describe the Python changes as production-verified until the local regression suite and real-device smoke tests have been completed. Do not run CI.

A single numeric score is intentionally omitted. The runtime environment and Roblox UI state are central to the product, and neither can be validated by source inspection alone.

## 2. Scope and method

Reviewed the baseline Python entry point and modules:

- main.py
- core/config.py
- core/capability.py
- core/detector.py
- core/monitor.py
- core/scanner.py
- core/updater.py
- core/utils.py
- core/webhook.py
- core/antiafk.py
- requirements.txt and config.example.json
- README, modes, plan, changelog, and prior audit notes

Also reviewed the Android manifest, Kotlin service/engine/root helper/config store, layouts, and Android documentation at source level.

The review considered input validation, command execution, process lifecycle, recovery state transitions, timeouts, backoff, update integrity, webhook behavior, file handling, privacy, documentation accuracy, and testability.

**Not performed:** Python execution against Android commands, Gradle/APK build, emulator/device test, rooted/non-rooted Termux test, network failure simulation on-device, or real Roblox server join verification.

## 3. Python/Termux findings

### P0/P1 — Detection and recovery semantics

#### P-01. Process existence is not Roblox session health

**Baseline files:** core/detector.py, core/monitor.py  
**Impact:** critical functional limitation.

A Roblox process can remain alive while the game displays a disconnect/error screen or is otherwise no longer connected. Process existence, an activity-stack match, or a successful launch intent cannot prove a server session is healthy. The original detector returned healthy when a process remained alive and activity inspection was inconclusive. The monitor could therefore miss in-app disconnects.

**Remediation:** detector now reports process-alive only and explicitly states that the Roblox session/UI cannot be verified in Python mode. Monitor states use RUNNING rather than HEALTHY. The README and modes guide describe the limitation. UI-level detection remains the role of the Accessibility APK.

**Status:** merged; capability itself remains unresolved in Python mode by design.

#### P-02. Launch intent acceptance was reported as rejoin success

**Baseline files:** core/monitor.py, core/webhook.py, main.py  
**Impact:** high; misleading metrics and notifications.

Android's am start return code indicates that an activity launch request was accepted/resolved; it does not prove a server join.

**Remediation:** counters, status snapshots, terminal output, and webhook wording now describe accepted launch requests. The loading phase checks whether the process is present after the configured wait, but this is still not server-session verification.

**Status:** merged; server verification remains unavailable to Python mode.

#### P-03. max_concurrent_rejoins did not create concurrency

**Baseline files:** core/monitor.py, config.example.json  
**Impact:** medium; misleading configuration.

The monitor iterated packages synchronously and completed each recovery action before moving to the next package. The active-rejoin counter was incremented and decremented inside the same synchronous operation, so the configured concurrency limit did not provide real concurrent workers.

**Remediation:** the monitor is explicitly documented as sequential. The legacy setting remains accepted for compatibility but no longer claims to enable parallel recovery. Example and setup defaults are set to one.

**Status:** fixed by making behavior explicit; real parallel scheduling is not implemented.

### P1 — Security and process lifecycle

#### P-04. Root command construction and shell boundary

**Baseline file:** core/utils.py  
**Impact:** high if untrusted package identifiers reached a root shell.

Root execution must not interpolate unchecked user-controlled values into shell commands.

**Remediation:** subprocess calls use argument arrays; the su -c boundary is built with shlex.join; package IDs are validated against Android package-name syntax; command execution has bounded timeouts and explicit error results. The APK RootHelper issue is separate and remains open.

**Status:** Python path merged; Android path deferred.

#### P-05. Installer downloaded mutable main-branch files independently

**Baseline file:** main.py  
**Impact:** high; mixed-version installs and supply-chain exposure.

Downloading multiple files from a moving branch could install a mixture of commits. A partial download could overwrite some working modules while leaving others unchanged.

**Remediation:** installer resolves one commit SHA through the GitHub API, downloads all fixed allow-listed paths from that immutable commit, stages every file before replacement, enforces per-file size limits, and attempts rollback if replacement fails. It also refreshes main.py itself.

**Remaining limitation:** this is not crash-atomic across the whole set. A device power loss or forced termination during the replacement loop can still leave a partially replaced installation. No signed manifest or independent checksum/signature verification is implemented. GitHub/TLS and the resolved commit SHA are the trust boundary.

**Status:** merged; crash-safe transaction and signed release verification remain future work.

#### P-06. PID file did not prevent duplicate instances or PID reuse

**Baseline file:** main.py  
**Impact:** high; duplicate monitors and unsafe stop behavior.

A shared PID file without a process lock can be stale, overwritten by another run, or point at a reused PID.

**Remediation:** an exclusive POSIX flock lock prevents a second instance from starting. PID writes use a temporary file and replacement. Stop/status/uninstall verify the process command line and checkout before signalling it. Stop waits for termination rather than immediately deleting the PID file.

**Remaining limitation:** process identity checks depend on Android/Linux /proc access and the expected invocation pattern. Validate on Termux variants.

**Status:** merged; device validation pending.

#### P-07. Backoff could grow to an unreasonable duration

**Baseline file:** core/monitor.py  
**Impact:** high operational risk after repeated failures.

A large configured base cooldown and multiplier could produce a cooldown measured in years.

**Remediation:** new max_backoff_sec setting is validated and caps both failure and max-failure cooldown calculations.

**Status:** merged.

### P2 — Configuration, links, webhooks, and robustness

#### P-08. Configuration validation was incomplete and mutated input

**Baseline file:** core/config.py  
**Impact:** invalid configuration could fail at runtime or silently change while being validated.

**Remediation:** strict root/object/list checks, typed numeric bounds, booleans, strictness, Android package syntax, duplicate detection, Place ID/JobId/access-code checks, Roblox URL validation, Discord webhook validation, and non-mutating validation. Configuration writes use a same-directory temporary file and atomic replacement; restrictive permissions are applied where supported.

**Status:** merged; migration against real existing config files still needs testing.

#### P-09. Roblox URL construction did not encode parameters

**Baseline file:** core/utils.py  
**Impact:** private access codes containing reserved characters could be corrupted; malformed values could create invalid intents.

**Remediation:** values are validated and URL-encoded. The generated direct-app URI now uses the documented placeId parameter form. Legacy experiences/start links remain accepted for compatibility.

**Important external dependency:** Roblox's Creator documentation marks the older deep-link process as deprecated and recommends share links for public links. Existing private/share HTTPS links are accepted when they are on Roblox domains. This URI format should be re-tested against the current Roblox Android client.

**Status:** safer construction and validation merged; long-term link compatibility is dependent on Roblox.

#### P-10. Discord webhook handling was fragile

**Baseline file:** core/webhook.py  
**Impact:** notifications could be dropped or spammed; 429 responses were not handled.

**Remediation:** validate Discord HTTPS endpoints, honor Retry-After / retry_after, retry transient 5xx responses, bound deduplication memory, record dedupe only after successful delivery, suppress mentions, reject redirects, and log failed requests without logging the webhook URL.

**Remaining limitation:** delivery is synchronous and no durable queue exists. A slow webhook can delay a monitor tick; notifications that exceed the inline retry budget are logged and dropped rather than queued.

**Status:** merged; unit tests pass, but stress and real Discord rate-limit tests remain pending.

#### P-11. Anti-AFK used fixed coordinates and advanced its timer after failed taps

**Baseline file:** core/antiafk.py  
**Impact:** device-dependent taps could hit unintended UI.

**Remediation:** taps are still disabled by default; when enabled, the script checks that a configured Roblox package is foreground, reads display dimensions, scales the tap point, and updates the timer only after a successful command.

**Remaining limitation:** no screen-layout analysis can prove that a coordinate is safe. Anti-AFK remains an opt-in feature that can interact with game UI.

**Status:** merged; real-device testing required.

#### P-12. Package scanner used generic executor-name substrings

**Baseline file:** core/scanner.py  
**Impact:** unrelated apps with names such as delta or codex could be suggested as Roblox packages.

**Remediation:** automatic discovery now uses known Roblox package IDs and package names containing Roblox. Custom package IDs can be entered manually.

**Status:** merged.

#### P-13. Status file writes could be interrupted

**Baseline file:** core/monitor.py  
**Impact:** truncated JSON could make status unreadable.

**Remediation:** write to a same-directory temporary file, flush/fsync, then replace.

**Status:** merged.

#### P-14. Update command asked for confirmation twice

**Baseline files:** core/updater.py, main.py  
**Impact:** confusing update flow.

**Remediation:** update approval is returned to main.py, which performs the staged install after the single confirmation.

**Status:** merged.

## 4. Android/APK findings — deferred

No Android files were changed in this work. These findings remain open.

| ID | File | Severity | Finding | Required work |
|---|---|---:|---|---|
| A-01 | android/.../RootHelper.kt | High | User-configured packageName is interpolated into a root shell command | Validate package name and use safe command construction |
| A-02 | RejoinAccessibilityService.kt / RejoinEngine.kt / RootHelper.kt | High | Shell/process operations run synchronously from accessibility callbacks; waits may block indefinitely | Move work to executor/coroutine, add timeouts, cancellation, and duplicate-job guard |
| A-03 | AndroidManifest.xml / ConfigStore.kt | High | Backup is enabled while configuration may contain webhook/private-server secrets | Disable backup or exclude sensitive preferences; consider encrypted storage |
| A-04 | Android config model | Medium | APK supports one package while Python supports multiple | Decide and implement list-based configuration |
| A-05 | Android UI and service | Medium | No complete explicit monitoring start/stop/pause/status control | Add persistent monitor state, status, last event, and counters |
| A-06 | AndroidManifest.xml / MainActivity.kt | Medium | POST_NOTIFICATIONS is declared but runtime permission flow was not found | Request and handle notification permission on Android 13+ |
| A-07 | AndroidManifest.xml | Medium | Cleartext traffic and broad package visibility appear unnecessary for inspected code | Remove unless a documented feature requires them |
| A-08 | Android README and UI | Medium | Documentation refers to a Start monitoring control not found in inspected UI | Correct docs or implement the control |
| A-09 | Android README | Medium | Docs claim process-death monitoring not implemented independently by the APK | Correct the capability description |
| A-10 | Android build | Medium | No Gradle wrapper committed despite wrapper-based build instructions | Add pinned Gradle wrapper and reproducible build |
| A-11 | Android tests/release | Medium | No automated Android tests or release pipeline in baseline | Add tests, CI build, signing/release process |
| A-12 | Android manifest | Low/Medium | Permission surface should be minimized and justified | Review every permission and exported component |

## 5. Repository and release engineering

### Baseline issues

- Python VERSION, README version, Android versionName, and changelog were inconsistent.
- No Python test suite existed in the reviewed tree.
- No Python CI workflow existed in the reviewed tree.
- No Gradle wrapper was committed.
- No GitHub releases or release pipeline were present in the reviewed snapshot.
- LICENSE text combines an all-rights-reserved statement with community-use permission; the exact grant is ambiguous.

### Remediation merged into main

- Python VERSION and README now identify 0.6.0; changes were merged to main.
- Android APK version remains separately identified and unchanged.
- unittest regression coverage has been added for configuration, URLs/subprocesses, monitor state, updater version comparison, webhooks, and package scanning. The matrix passed on Python 3.10, 3.11, 3.12, and 3.13.
- A GitHub Actions matrix was run during remediation and passed on Python 3.10–3.13; the workflow was then removed at the user's request. Regression tests remain available for local/manual execution.
- Full audit and remediation notes are stored under docs/audit/.

### Remaining work

- Do not run CI. Run the regression suite locally only when explicitly requested.
- Clarify the license with a recognized license or explicit custom terms.
- Add release tags and release notes only after real-device validation.
- Add a security policy/contact and dependency update process if the project is distributed publicly.
- Decide whether the Python installer should verify a signed release manifest.

## 6. Research references

The following primary documentation informed the Python changes:

- Roblox Creator Hub — Deep links: https://create.roblox.com/docs/production/promotion/deeplinks  
  Documents the supported URL parameters, URL-encoding requirements, and deprecation of the older deep-link process in favor of share links.
- Python — subprocess security considerations: https://docs.python.org/3/library/subprocess.html  
  Recommends argument sequences and explains shell-injection responsibility when invoking a shell.
- Android Developers — Android Debug Bridge / Activity Manager: https://developer.android.com/tools/adb  
  Documents Android shell tools and Activity Manager operations such as starting activities and force-stopping packages.
- Discord API — Rate limits: https://discord.com/developers/docs/topics/rate-limits  
  Documents HTTP 429 responses and the Retry-After / retry_after fields.
- GitHub REST API — Rate limits: https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api  
  Documents primary and secondary API rate limits and retry guidance.
- Python — pathlib and file replacement: https://docs.python.org/3/library/pathlib.html  
  Documents replacement semantics used for same-filesystem atomic file updates.

## 7. Required validation matrix

Before calling Python 0.6.0 production-ready, test at least:

| Scenario | Expected result |
|---|---|
| Process absent for one poll | SUSPECT, no immediate restart |
| Process absent for hysteresis threshold | One recovery attempt |
| Android accepts launch intent | LOADING, count accepted launch request only |
| Process appears before loading timeout | RUNNING; do not claim server join |
| Process never appears after launch | stuck diagnostic, failure increment, bounded backoff |
| Repeated failed attempts | cooldown never exceeds max_backoff_sec |
| Roblox disconnect screen with process alive | Known Python limitation is visible; no false claim of joined state |
| Root force-stop denied or times out | Continue/diagnose safely; never hang indefinitely |
| Non-root mode | HOME action + link launch; no claim of force-stop |
| Invalid package/URL/webhook | Configuration rejected before Android command |
| Access code contains +, &, spaces, or Unicode | Correct percent-encoding |
| Multiple package entries | Monitored sequentially without overlapping recovery actions |
| Discord 429 | No retry before Retry-After |
| Discord 5xx/network timeout | Bounded retries; monitor remains recoverable |
| Interrupted download before replacement | Existing installation remains untouched |
| Replacement exception | Best-effort rollback restores previous files |
| Two start commands | Second instance refused |
| Stop with stale/reused PID | No unrelated process is signalled |
| Reboot/device sleep | Behavior documented and manually verified |
| Anti-AFK enabled with another app foreground | No tap is sent |

Device matrix:
- Rooted and non-rooted Android/Termux.
- At least one physical Android device and one emulator/cloud phone.
- Android versions actually claimed in README; do not claim compatibility until tested.
- Multiple Roblox package IDs, including one non-standard clone package entered manually.

## 8. Game scope and CI policy

The project is intended for Roblox experiences generally, not one specific game. The original `BF-Main` example label and hardcoded Blox Fruits Place ID were misleading. The label is now `Roblox-Main`, and the default Place ID is blank; the setup wizard asks for the user's actual experience Place ID and optional private-server/share link. The package label is user-defined; the configured Place ID and optional server link identify the actual experience/server.

GitHub Actions CI was added during the initial remediation. At the user's direction, the workflow has since been removed and CI must not be run. Regression tests remain available for local/manual execution when explicitly requested.

## 9. Final verdict

The Python codebase is materially safer and more honest after the merged remediation, and the regression suite passes on Python 3.10–3.13. It is still not fully device-verified. The most important unresolved product limitation is that Python mode cannot reliably detect an in-app disconnect while Roblox's process remains alive. That is a platform-observability boundary, not a bug that can be solved by more aggressive process polling.

The APK is the appropriate path for UI-level recovery, but its root command handling, callback blocking, secret backup exposure, and monitoring controls need a separate remediation pass.

Do not publish as a production-ready release until the required Android/Termux tests are completed.
