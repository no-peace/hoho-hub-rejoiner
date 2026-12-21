# Function-level implementation audit — 2026-12-10

**Repository:** `no-peace/hoho-hub-rejoiner`  
**Audited branch:** `main`  
**Audited source revision:** `c4a8f9b6eac077f330126b3812bb2534264015ad`  
**Scope:** Python / Termux implementation, Android APK source, configuration, installer/updater, notifications, tests, and user-facing operational documentation.

## Executive result

The project is **not yet reliable enough to describe as a fully working automatic Roblox rejoiner**. The Python implementation is substantially safer than the earlier baseline, but several important behaviours are either ineffective on ordinary Android devices or do not match their advertised meaning. The APK has more serious security and lifecycle issues and remains experimental.

This was a source-level and documentation-level audit. It was **not** a device/emulator test. No CI, GitHub Actions workflow, or automated build was run. No code was changed as part of the audit.

### Highest-priority findings

| ID | Severity | Area | Finding |
|---|---|---|---|
| F-01 | Critical | Android root helper | The configured package name is interpolated into a root shell command without validation or quoting. This is command injection if root is enabled. |
| F-02 | High | Python non-root recovery | The non-root recovery path invokes `input keyevent 3` as the Termux app UID. Ordinary Termux cannot inject system input like ADB shell/root; HOME is therefore not a reliable recovery action. |
| F-03 | High | Python anti-AFK | Input injection and foreground detection are not run with root even when root is available. A failed tap leaves the timer unchanged, so it may retry every monitor loop. |
| F-04 | High | Android recovery | Accessibility event throttling plus a two-matching-event threshold can suppress the second event and prevent recovery from triggering. |
| F-05 | High | Android lifecycle | Root checks and shell commands have no timeouts; root detection is called from the UI thread and can hang the screen. |
| F-06 | High | Android config/security | APK config accepts arbitrary package names, links, and webhook URLs. The unquoted package name reaches `su`; arbitrary link schemes can reach an unscoped `ACTION_VIEW` fallback. |
| F-07 | High | Android privacy | `allowBackup=true` leaves ordinary SharedPreferences (including webhook and private-server values) eligible for backup; cleartext traffic is enabled. |
| F-08 | High | Updater | Update discovery checks the latest release, but installation always downloads the current `main` branch commit. The installed code may not correspond to the release/version that was offered. |
| F-09 | High | Python recovery UX | Non-root `force_stop()` sends HOME to the whole device. Even if input injection worked, this could interrupt whichever app the user is currently using; it does not stop Roblox. |
| F-10 | Medium | Python setup/config | `target_type` is validated and stored but never used. When both Place ID and private link are supplied, the private link silently takes precedence. |
| F-11 | Medium | Python installer | `core_ready()` checks only four of ten core modules. A partial installation can be treated as ready and then fail during imports. |
| F-12 | Medium | Python process control | PID identity matching rejects common relative invocation forms such as `python ./main.py start`; a mismatched PID file can also be deleted even when it belongs to a live copy in another checkout. |
| F-13 | Medium | Android UI | The Place ID hint still displays Blox Fruits' Place ID `2753915549`, contradicting the game-agnostic project scope. |
| F-14 | Medium | Android accessibility | Accessibility tree traversal and recovery execute directly in the event callback; stale/large trees can block or throw on the service callback path. |
| F-15 | Medium | Python monitor | A status snapshot is fsynced on every monitor tick (typically every 0.6–1.5 seconds), causing unnecessary frequent disk writes. |
| F-16 | Medium | Python detection | Process-alive is the only health signal. It cannot detect a disconnected UI while Roblox remains running; it also cannot verify a successful server join after launch. |

## 1. Python entry point — `main.py`

### Function review

| Function | Result | Notes |
|---|---|---|
| `_ensure_requests()` | Mostly works | Checks/imports Requests and uses pip with a timeout. Installation still depends on network, pip availability, and the active Python environment. |
| `core_ready()` | Incorrect/incomplete | Checks only `monitor.py`, `config.py`, `utils.py`, and `detector.py`. It omits `antiafk.py`, `capability.py`, `scanner.py`, `updater.py`, `webhook.py`, and `__init__.py`. A partially installed tree can pass this check and fail later. |
| `cmd_install()` | Partially correct | Resolves a commit SHA, downloads each file from that immutable SHA, bounds individual downloads, stages files, and attempts rollback on ordinary replacement exceptions. Multi-file replacement is not crash-atomic: power loss or process kill during replacement can leave mixed files. There is no signed manifest/hash verification. The `force` argument is unused. Concurrent install invocations are not serialized. |
| `ensure_core()` | Inherits F-11 | The incomplete readiness check means it may not repair a partial installation. |
| `write_pid()` | Mostly works | Uses POSIX `flock` and atomic PID replacement. Requires Termux/Linux and a writable home directory. A temporary PID file may remain if replacement fails after `mkstemp`. |
| `remove_pid()` | Mostly works | Removes the PID only when it matches the current process and releases the lock. |
| `signal_handler()` | Works with caveats | Removes PID/lock and exits. `cmd_start()` replaces the handlers with a monitor-aware handler after startup. |
| `get_version()` | Works | Reads VERSION; falls back to 0.0.0 on error. It does not validate semantic-version syntax here. |
| `cmd_start()` | Partially works | Starts the monitor after capability detection/config validation. Update discovery is synchronous before monitoring and can delay startup. A constructor/import exception after acquiring the lock but before entering the monitor's `try/finally` can leave a stale PID file (the OS lock itself releases on process exit). |
| `_pid_is_ours()` | Incomplete | Works for common `python main.py start` and absolute-path invocation. It can reject `python ./main.py start` because `./main.py` is neither the literal `main.py` nor an absolute path. |
| `cmd_stop()` | Partially works | Safely checks PID identity before signalling, but deletes a mismatched PID file even if it points to a still-running instance from another checkout. The lock file is global to the home directory, so multiple checkouts share process-control state. |
| `cmd_status()` | Mostly works | Reports PID identity and last status snapshot. It silently suppresses all snapshot parsing errors, making corrupt/stale status files hard to diagnose. Snapshot freshness is not prominently reported. |
| `cmd_update()` | Incorrect version targeting | `prompt_and_update()` checks the latest GitHub release, but `cmd_install()` then resolves and downloads `main`. It does not install the release tag that was checked. |
| `cmd_test()` | Partially works | Sends one recovery attempt using the same monitor recovery path. It is not a connection test and inherits the non-root HOME side effect. |
| `cmd_setup()` | Partially works | Validates before saving and cancels if no package is selected. It accepts both Place ID and private link; the link wins later even though `target_type` is set to `place` when a Place ID was supplied. Invalid values fail only at save time rather than being re-prompted. The wizard does not expose access-code or JobId entry. |
| `cmd_uninstall()` | Partially works | Requires explicit confirmation and tries to stop a matching monitor. It shares the mismatched-PID deletion issue; an interrupted/failed deletion can leave a partial install. It does not remove the global lock file. |
| `_print_tips()` | Misleading | The advice that non-root operation sends HOME implies the action works; Android input-injection permission restrictions mean this is not reliable from Termux. |
| `main()` | Works | Dispatches the documented commands. Unknown commands are reported; there is no structured exit status for most failures. |

### Python recovery and process-control conclusions

- `force_stop()` is correctly quoted at the root `su -c` boundary through `shlex.join`.
- On non-root, it invokes `input keyevent 3`. Android's input injection service requires `INJECT_EVENTS`; Termux is an ordinary app UID and is not equivalent to ADB shell or root. This action should be treated as unavailable, not as a working non-root fallback.
- Even if HOME injection were permitted, HOME is global device navigation, not a Roblox-specific stop. It can interrupt a different foreground app.
- The monitor ignores the boolean return value of `force_stop()` and proceeds to launch. This is acceptable only if the failure is clearly reported and the launch path remains safe.
- `am start` acceptance only proves Android accepted/handled the intent. It does not prove that Roblox reached the intended server.

## 2. Python core modules

### `core/antiafk.py`

| Function | Result | Notes |
|---|---|---|
| `_foreground_package()` | Not reliable as written | Runs `dumpsys window windows` without root. Dump access is restricted on production Android builds; failures return an empty string, disabling anti-AFK. |
| `_display_size()` | Device-dependent | Runs `wm size` without root and parses Physical/Override size. Command availability/permission varies. |
| `light_tap()` | Broken for normal Termux use | Runs `input tap` without root, even when the monitor detected root. Input injection requires a privileged caller. |
| `maybe_antiafk()` | Logic bug | If a tap fails, it returns the old timestamp. Once the interval has elapsed, the monitor calls it on every loop, causing repeated foreground/display/input command attempts instead of waiting another interval. |

Anti-AFK is disabled by default, which is appropriate. It should not be advertised as functional until it uses an actually permitted input path, applies root when available, and backs off after failed attempts. A coordinate tap can also hit an in-game control; the fixed lower-middle target is not inherently safe.

### `core/capability.py`

| Function/type | Result | Notes |
|---|---|---|
| `Capabilities.summary()` | Mostly works | Displays detected values. `can_logcat` and `can_force_stop` are simplified root proxies, not verified command capabilities. |
| `_run()` | Works | Uses argument arrays, timeout, and captured output. |
| `detect_root()` | Mostly works | Tests `su -c id`; root manager prompts/denials and OEM behaviour can vary. |
| `detect_android()` | Mostly works | Reads Android release and SDK via getprop. |
| `detect_termux()` | Heuristic | Uses PREFIX/TERMUX_VERSION/path presence. |
| `detect_capabilities()` | Partially accurate | `can_logcat` is set equal to root, but no current Python code uses logcat. Root does not guarantee every root command will be allowed later. |

### `core/config.py`

| Function | Result | Notes |
|---|---|---|
| `_valid_webhook()` | Mostly works | Restricts HTTPS Discord host/path and standard port. It does not require a specific webhook path shape or reject query/fragment values. |
| `_valid_private_link()` | Too permissive / incomplete | HTTPS validation checks Roblox domain ownership, not whether the URL is an experience or private-server link. It can accept a Roblox profile/item/other URL that will not join a game. Roblox deep-link validation requires Place ID even though Roblox's reference documents a userId alternative. |
| `validate_config()` | Mostly works | Rejects invalid types/ranges, duplicate package IDs, invalid IDs, and enabled targets without a Place ID/link. Empty/whitespace names are accepted. Package-name regex is broader than strict Java package identifier rules. `target_type` is validated but does not control runtime behaviour. |
| `load_config()` | Works with caveats | Validates then merges defaults without mutating the input. Error messages are useful. It does not reject unknown keys, which is acceptable for forward compatibility but can hide typos. |
| `save_config()` | Mostly works | Uses same-directory temp file, fsync, restrictive mode where supported, and atomic replacement. Directory metadata is not fsynced, so crash durability is not absolute. |

### `core/detector.py`

| Function | Result | Notes |
|---|---|---|
| `check_health()` | Correctly scoped, limited capability | Validates package syntax and delegates to process detection. It honestly reports process-alive only. It cannot distinguish an active game session from a disconnected/error screen while the process remains alive. |

### `core/monitor.py`

| Function/type | Result | Notes |
|---|---|---|
| `Monitor.__init__()` | Mostly works | Builds per-package runtime state and sets webhook interval. Assumes caller supplied validated config. Stores `target_type` although no later logic uses it. |
| `request_stop()` | Works | Sets loop stop flag. |
| `_webhook()` | Works | Returns configured webhook or empty string. |
| `_hysteresis_needed()` | Works | Maps strictness to 2/3/4 failed process checks. |
| `_get_deeplink()` | Works with target ambiguity | Delegates to link builder; private link takes precedence over Place ID. |
| `_enter_cooldown()` | Works | Uses monotonic time and enforces a minimum cooldown. |
| `_write_status()` | Mostly works | Atomic snapshot with fsync; errors are suppressed. Called every tick, including healthy 1.5-second polling cycles, causing frequent fsync/write operations. |
| `_do_rejoin()` | Partially works | Applies capped backoff and records accepted launches. Ignores force-stop result; non-root path has HOME issue. Notifications are synchronous and can delay the monitor. |
| `tick()` | Mostly works within process-only scope | Hysteresis, loading wait, cooldown and retry transitions are coherent. A running Roblox process resets state to RUNNING even if the game is disconnected, by design. |
| `status_lines()` | Works | Reports state and accepted launch requests; wording should continue to avoid implying server joins. |
| `find_package()` | Works | Case-insensitive name/package lookup. |
| `force_rejoin_once()` | Works as a manual launch attempt | Does not verify server entry; resets consecutive failures and bypasses ordinary health-trigger conditions. |
| `run()` | Partially works | Sequential loop and shutdown handling are clear. Poll timing is based on a suspect flag calculated before `tick()`, so the first suspect transition may wait for the healthy interval. Webhook calls and recovery sleeps run inline and can delay polling. |

The state machine is coherent for the signal it actually observes: Android process existence. It is not a reliable game-session detector. `max_concurrent_rejoins` is intentionally legacy-only and does not create concurrency.

### `core/scanner.py`

| Function | Result | Notes |
|---|---|---|
| `list_installed_packages()` | Device-dependent | Parses `pm list packages`; returns an empty list for command errors/timeouts, indistinguishable from no installed packages. |
| `find_roblox_packages()` | Limited but safer | Finds known Roblox IDs and package names containing “roblox”. It intentionally does not guess generic executor package names; clones with unrelated package IDs require manual entry. |

### `core/updater.py`

| Function | Result | Notes |
|---|---|---|
| `get_local_version()` | Works | Reads and validates VERSION. |
| `fetch_latest()` | Mostly works | Checks latest GitHub release, then falls back to raw main VERSION when releases are absent/rate-limited. |
| `_version_key()` | Mostly works | Implements core SemVer ordering for supported syntax; build metadata is not supported. |
| `is_newer()` | Works for supported versions | Invalid values safely compare false. |
| `check_for_update()` | Works as discovery | Compares local version to release/fallback version. |
| `prompt_and_update()` | Misleading as installer | It asks for consent and returns a boolean; it does not install. The caller then installs main, not the selected release tag (F-08). |

### `core/utils.py`

| Function | Result | Notes |
|---|---|---|
| `_valid_roblox_uri()` | Incomplete | Accepts documented Place ID deep links and a legacy experiences/start form. Requires Place ID even though Roblox documents userId as an alternative. |
| `run_cmd()` | Mostly works | Uses argument arrays and safely quotes root commands. Timeouts and common OS errors are converted to return codes. |
| `_valid_package()` | Broad validation | Blocks shell metacharacters and malformed strings but accepts some names that are not valid Android package identifiers. |
| `is_package_running()` | Best-effort | Uses pidof then ps fallbacks. Output formats vary across Android versions/OEMs; process existence does not prove foreground or game connection. |
| `force_stop()` | Root path works in principle; non-root path ineffective | Root uses safely quoted `am force-stop`. Non-root invokes privileged input injection for HOME, which is not available to ordinary Termux. |
| `launch_deeplink()` | Partially works | Validates scheme and Roblox host, constrains package name, tries package-targeted launch then unscoped fallback. Background activity launch restrictions and OEM intent handling require device testing. A successful return is not server-join confirmation. |
| `random_delay()` | Works | Validates range and sleeps uniformly. |
| `build_deeplink()` | Works for legacy Place ID URI; share-link semantics unverified | URL-encodes Place ID/accessCode/gameInstanceId. Private link is returned as supplied after host/scheme validation. It does not verify that the URL is a game/private-server link. Roblox marks the older deep-link process deprecated and recommends share links for public links. |
| `safe_clear_screen()` | Works | ANSI terminal clear; terminal support varies. |

### `core/webhook.py`

| Function | Result | Notes |
|---|---|---|
| `set_min_interval()` | Works | Clamps interval. |
| `_valid_webhook()` | Mostly works | Validates HTTPS Discord hosts/path and standard port. |
| `_reserve()` / `_record_success()` | Race possible | Reservation is not marked in-flight. Concurrent callers can both pass `_reserve()` before either records success. Current monitor calls are mostly synchronous, so this is a latent concurrency issue rather than a guaranteed single-thread failure. |
| `send_webhook()` | Mostly works | Suppresses mentions, bounds content/embed lengths, retries 429 and selected 5xx, and logs errors. Requests execute synchronously; a slow/retrying webhook can block monitor progress. No durable queue/retry across process restarts. |
| `notify_started()` | Works | Sends start embed when configured. |
| `notify_stopped()` | Works | Sends accepted-launch count, not verified joins. |
| `notify_rejoin()` | Works with dedupe tradeoff | Correctly distinguishes accepted launch request from server join. Dedupe can suppress repeated same-package/same-outcome messages inside its window. |
| `notify_stuck()` | Works | Wording is appropriately inconclusive. |
| `notify_summary()` | Works with truncation | Includes at most 20 package lines; long aggregate embed may approach Discord limits. |
| `notify_status()` | Unused | No current call site found. |

## 3. Android APK source

The APK is not equivalent to the Python implementation. It stores one package, has no real start/stop toggle, and its recovery logic is based on accessibility UI text.

### `ConfigStore.kt`

| Function | Result | Notes |
|---|---|---|
| `load()` | Works as storage read | Defaults to `com.roblox.client`, `useRoot=true`, and enabled. |
| `save()` | Unsafe/incomplete | Saves raw package, Place ID, private link and webhook without validation. Uses ordinary SharedPreferences. |
| `buildDeeplink()` | Unsafe/incomplete | Returns privateLink without validating it; otherwise concatenates raw Place ID into URI. Does not URL-encode or validate Place ID. |

### `MainActivity.kt`

| Function/callback | Result | Notes |
|---|---|---|
| `onCreate()` | Partially works | Wires settings, save, battery, and manual test actions. Save only checks that one target field is nonblank; it does not validate fields. |
| Accessibility settings callback | Works | Opens system accessibility settings. |
| Battery callback / `requestBatteryUnrestricted()` | Mostly works | Uses Android battery-optimization settings intents; actual exemption is user/OEM controlled. |
| Save callback | Unsafe | Accepts arbitrary package name, link, Place ID and webhook. Root use defaults checked. |
| Test callback | Partially works | Launches immediately and logs a boolean; no server join verification. |
| `loadIntoUi()` | Works | Loads stored values. |
| `refreshStatus()` | Can block UI | Calls `RootHelper.hasRoot()` synchronously on the main thread; that helper has no timeout. |
| `isAccessibilityEnabled()` | Mostly works | Reads secure settings and matches expected component string; should be verified on OEMs because component serialization can vary. |
| `appendLog()` | Works | Bounds displayed log text. |

### `RejoinAccessibilityService.kt`

| Function | Result | Notes |
|---|---|---|
| `onServiceConnected()` | Partially works | Sets static instance and tries to promote service to foreground. Foreground promotion exceptions are logged and swallowed; status may still say accessibility is enabled while persistent notification failed. |
| `onDestroy()` | Works | Clears static instance. |
| `onInterrupt()` | Minimal | Empty callback is legal, but there is no cancellation/cleanup for in-flight recovery because no worker is used. |
| `onAccessibilityEvent()` | Unreliable trigger | Filters package and event types, but throttles all scans to one per 900 ms and requires two matching scans. If the second relevant event arrives inside the throttle window and no later event occurs, recovery never triggers. It reads config and traverses nodes synchronously on the callback path. |
| `collectText()` | Partially works | Recursively reads text/content descriptions to depth 16. No total node/text cap; stale or changing accessibility trees can throw or be expensive. |
| `clickByLabels()` | Partially works | Searches Reconnect/Retry/Try Again variants. Does not include Play. Nodes returned by text search are not recycled on API 24–32. |
| `tryClickChain()` | Resource issue | Walks up to six parents and clicks a clickable ancestor, but does not recycle parent/node objects on API 24–32. |
| `clickByTreeScan()` | Partially works | Fallback clicks a node only when that node itself is clickable and contains the label. |
| `startAsForeground()` | Platform-dependent | Manifest declares specialUse and its permission/property. Notification permission is declared but never requested; Android 13+ can hide FGS notifications from the notification drawer when permission is denied, although the service can still run. |

The service does not detect a dead Roblox process or a frozen process. It only reacts to accessible UI text. It also obtains `rootInActiveWindow` after checking the event package; the active window may not always be the same window that produced the event. The two-event trigger should be redesigned around stable screen state/debounce rather than raw event count.

### `RejoinEngine.kt`

| Function | Result | Notes |
|---|---|---|
| `canRejoinNow()` / `markRejoin()` | Weak clock choice | Uses wall-clock time. Clock changes can lengthen or shorten cooldown; use monotonic elapsed time for intervals. |
| `launchDeeplink()` | Partially works / unsafe config boundary | Root stop result is ignored. It uses `setPackage(packageName)`, then falls back to an unscoped ACTION_VIEW if the targeted launch fails. The URL itself is not validated. Background activity launch restrictions and handler behaviour need device testing. |
| `notifyWebhook()` | Unsafe/incomplete | Only checks `startsWith("http")`; does not restrict HTTPS or Discord host. Cleartext traffic is enabled in the manifest. Manual JSON escaping omits other control characters; response status is ignored; connection cleanup is not in a finally block. |

### `RootHelper.kt`

| Function | Result | Notes |
|---|---|---|
| `hasRoot()` | Can hang | Runs `su -c id`, reads output, and waits without timeout. Called on the UI thread by MainActivity and during recovery. |
| `forceStop()` | Critical security defect | Executes `am force-stop $packageName` through a root shell with raw interpolation. A crafted package value can add shell syntax/commands. No package validation, quoting, timeout, or output handling. |

### Android manifest/build/resources

- `android:allowBackup="true"`: SharedPreferences containing webhook/private-link values are not excluded from backup.
- `android:usesCleartextTraffic="true"`: broad cleartext network allowance is unnecessary for a Discord webhook implementation and increases exposure.
- `QUERY_ALL_PACKAGES` is declared but no APK source code uses PackageManager to enumerate installed apps; remove unless a documented feature requires it.
- `POST_NOTIFICATIONS` is declared but no runtime request flow exists. Android documentation says this permission is not required to start an FGS, but denied permission affects notification visibility.
- `specialUse` FGS type, permission, and service-level property are structurally present. Google Play requires the special-use case to be declared/reviewed if distributed through Play.
- `android/app/src/main/res/layout/activity_main.xml` still uses Blox Fruits Place ID `2753915549` as the Place ID hint. This is not a runtime default, but is misleading and should be replaced with a neutral numeric example or generic hint.
- Android Gradle configuration targets SDK 34, minimum SDK 24, Java/Kotlin 17, AGP 8.2.2 and Kotlin 1.9.22. No Gradle wrapper is checked in, so command-line `./gradlew` instructions are not reproducible from a fresh clone without adding a wrapper or using a locally installed Gradle distribution.
- No Android unit/instrumentation tests exist in the repository.

## 4. Tests and verification quality

The repository contains Python unit tests for configuration, monitor transitions, scanner parsing, SemVer comparison, utilities, and webhook basics.

The test suite does **not** currently exercise:
- `main.py` command dispatch, setup prompts, install rollback, PID/lock lifecycle, stop/uninstall edge cases.
- `core/antiafk.py` permissions, retry cadence, foreground detection, or coordinate safety.
- `core/capability.py` root/Android/Termux detection.
- Updater network/release-tag-to-install consistency.
- Webhook concurrent reservations, transient 5xx exhaustion, long Retry-After, or synchronous blocking.
- Actual Android process detection, root behaviour, deep-link resolution, Android background launch restrictions, accessibility event sequences, notification permission, or backup behaviour.
- Any Kotlin/Android source at all.

Existing tests use mocked subprocess/network calls. They demonstrate selected logic, not device-level correctness. The audit did not run the tests or CI.

## 5. External behaviour checked against documentation

1. **Roblox deep links:** Roblox Creator Hub documents `roblox://placeId=...` as a direct-to-app format, lists Place ID/accessCode/gameInstanceId/linkCode/userId/launchData parameters, and states the older process is deprecated in favour of share links for public links. The Python builder's Place ID form is syntactically aligned, but its use should be treated as legacy and real link behaviour tested against the installed Roblox app.
   - https://create.roblox.com/docs/production/promotion/deeplinks
   - https://create.roblox.com/docs/production/promotion/share-links

2. **Android input injection:** Android's input service requires `android.permission.INJECT_EVENTS`. Termux's maintainers explain that ordinary Termux commands do not have ADB shell/root input capabilities. This directly affects the non-root HOME command and Python anti-AFK tap implementation.
   - https://android.googlesource.com/platform/frameworks/base/+/master/services/core/java/com/android/server/input/InputManagerService.java
   - https://github.com/termux/termux-app/discussions/3093

3. **Accessibility nodes:** Android documents that accessibility node hierarchies can be stale/change at any time; `AccessibilityNodeInfo.recycle()` was deprecated in API 33, but remains relevant for older supported API levels. The current APK minimum is API 24 and its parent/search-node paths are not recycled.
   - https://developer.android.com/reference/android/accessibilityservice/AccessibilityService
   - https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo

4. **Foreground services/notifications:** Android 14 requires appropriate FGS types and permissions. The manifest includes the specialUse type, permission and subtype property. Android 13+ notification permission is not required to start an FGS, but denial hides the FGS notification from the notification drawer.
   - https://developer.android.com/about/versions/14/changes/fgs-types-required
   - https://developer.android.com/develop/background-work/services/fgs/service-types
   - https://developer.android.com/develop/ui/compose/notifications/notification-permission

5. **Package visibility:** Android recommends requesting the smallest package visibility necessary. The APK declares QUERY_ALL_PACKAGES but the current Kotlin source does not enumerate packages.
   - https://developer.android.com/training/package-visibility/declaring

6. **Background activity launches:** Android restricts activity launches from the background. Both Python's `am start` and the APK's service-side `startActivity` need verification on supported Android versions and OEMs; the source currently treats successful calls as a boolean launch result.
   - https://developer.android.com/guide/components/activities/secure-bal

## 6. Recommended remediation order

1. Fix APK root command injection immediately: validate Android package syntax, use argument-safe root execution, add bounded timeouts, and default root off.
2. Remove non-root HOME injection from Python recovery; launch directly or make the limitation explicit. Do not claim HOME is a working non-root stop path.
3. Repair anti-AFK permission handling and failure backoff; otherwise keep it disabled and label it experimental.
4. Rework APK accessibility detection to debounce stable screen content, avoid callback blocking, cap tree traversal, handle stale nodes, and suppress duplicate recovery jobs.
5. Validate APK package/Place ID/link/webhook inputs; restrict webhook to HTTPS Discord URLs; disable cleartext; exclude secrets from backup.
6. Make updater install the exact release tag it checked, or change update discovery to explicitly report that it installs the latest main branch commit.
7. Make `core_ready()` verify every required module and serialize installation.
8. Fix PID matching and avoid deleting another checkout's live PID record.
9. Remove the dead `target_type` field or implement its documented semantics; clarify private-link precedence.
10. Remove the Blox Fruits Place ID hint and game-specific test fixture; use a neutral fixture.
11. Reduce status writes (for example, write on state changes or at a lower fixed cadence).
12. Add tests for the missing cases above, then separately perform rooted/non-rooted Termux and Android device/emulator tests.

## Final assessment

- **Python / Termux:** useful process monitor and launcher foundation; not a verified session-aware rejoiner. Core config validation, command quoting in the Python root path, status reporting, and much of the monitor state logic are sound. Non-root HOME recovery and anti-AFK are not reliable as implemented; updater targeting and installer readiness need fixes.
- **Android APK:** experimental and currently unsafe to enable root mode. Its UI detector may work on some accessible Roblox dialogs but is event-sensitive and unverified. It needs security, lifecycle, and device testing before being presented as dependable.
- **Overall:** several functions work within their narrow stated scope, but important functions do not work as users would reasonably expect. Fix F-01, F-03, F-04, F-05, F-08, and F-09 before treating the project as reliable.

