# Roblox Disconnect / Kick Screen Detection Research

**Date:** 2026-12-14  
**Scope:** Feasibility for the Rust Termux CLI. This is research, not a claim that detection is implemented.

## Executive finding

A normal Termux process cannot be assumed to read another app's rendered UI or capture the screen. Process polling alone cannot meet the primary requirement: detect a disconnect or kick screen while Roblox remains alive.

The strongest non-root path is an explicitly enabled Android AccessibilityService companion/bridge that reads only the relevant accessible UI text and emits a small classification event to the Rust CLI. The existing Android APK already has an accessibility-service code path and should be evaluated as the bridge host before building another APK.

A second possible path is a screenshot/OCR bridge, but it requires an Android-supported capture API and explicit user consent. Do not assume a stock Termux installation has a supported screenshot command.

## Evidence and source findings

### 1. Android AccessibilityService can inspect accessible UI text

Android's official documentation says an accessibility service receives UI events and can request access to the active window hierarchy when configured with `canRetrieveWindowContent=true`. The service can inspect node text and descriptions. It only sees nodes exposed as important to accessibility; custom-rendered game surfaces may expose little or no useful text.

Sources:
- Android: [Create your own accessibility service](https://developer.android.com/guide/topics/ui/accessibility/views/service)
- Android: [AccessibilityService API](https://developer.android.com/reference/android/accessibilityservice/AccessibilityService)
- Android: [AccessibilityNodeInfo.getText](https://developer.android.com/reference/android/view/accessibility/AccessibilityNodeInfo#getText())

Implications:
- This capability belongs in an Android AccessibilityService, not directly in a Rust Termux process.
- The user must explicitly enable the service in Android settings.
- The bridge should filter to the Roblox package, debounce events, cap tree traversal, and return only signature IDs/state/confidence.
- The bridge must not collect arbitrary content from unrelated apps.
- Roblox may render important UI inside a game surface that is not exposed as accessible text. This must be verified on physical devices.

### 2. UI hierarchy dumps are not a reliable universal Termux solution

OWASP documents `uiautomator dump` as a way to inspect a foreground window's accessibility hierarchy through ADB. This is useful during development and fixture collection. It does not establish that an ordinary Termux app UID can run the same operation on every retail Android device.

Source:
- OWASP MASTG: [Inspecting the UI Hierarchy](https://mas.owasp.org/MASTG/techniques/android/MASTG-TECH-0177/)

Implications:
- Use it as a diagnostic probe only when the device confirms it is available.
- Treat root/ADB access as optional capability, not a baseline requirement.
- Never poll it rapidly or trigger recovery based on a failed/empty dump.

### 3. Screenshot capture is not a baseline Termux capability

Termux:API is an add-on exposing selected Android APIs to command-line programs. Its official project documents the API model and matching-signature requirement between Termux and add-ons. The current public API documentation does not establish a generally available, stable screenshot command for ordinary Termux installs.

Sources:
- [Termux:API project](https://github.com/termux/termux-api)
- [Termux:API package](https://github.com/termux/termux-api-package)
- [Termux:API screenshot request history](https://github.com/termux/termux-api/issues/51)
- [Termux:API screenshot enhancement discussion](https://github.com/termux/termux-api/issues/456)

There are recent screenshot-related pull requests in the Termux ecosystem, but an open PR is not a released feature. Do not make the installer depend on an unreleased command.

Implications:
- Do not add `termux-api` as a mandatory screenshot dependency until a released command is confirmed and tested.
- If OCR is pursued, prefer a small companion app using a supported Android capture mechanism with explicit user consent, or a user-granted accessibility screenshot capability on supported Android versions.
- OCR should be optional, local-only, low-frequency, and disabled until permission is granted.
- A screenshot must never be silently captured or uploaded.

### 4. Roblox disconnect screens are distinct from process death

Roblox has described an in-game disconnected prompt with reconnect behavior. A lost connection can leave the game/client process alive while showing an overlay. This confirms why process existence cannot be the primary disconnect signal.

Source:
- Roblox Developer Forum announcement: [Reconnect to Game, Improved Join and Teleport errors](https://devforum.roblox.com/t/reconnect-to-game-improved-join-and-teleport-errors/195983)

Roblox support also documents kick/error cases such as error code 268. The precise visible text and layout may change across app versions, locales, and failure types.

Source:
- Roblox Support: [Error Code 268](https://en.help.roblox.com/hc/en-us/articles/36793498799380-Error-Code-268-You-have-been-kicked-due-to-unexpected-client-behavior)

Implications:
- Maintain a signature catalog, not a single hard-coded phrase.
- Classify disconnect, kicked/error, loading, Roblox home/menu, and unknown separately.
- Match both text and context where possible; generic words such as "error" or "reconnect" alone are insufficient.
- Use repeated observations and a confidence threshold.
- Capture real device fixtures before automatic recovery is enabled.

## Recommended implementation order

1. Inspect the existing APK AccessibilityService and determine whether it can become a narrow, optional status bridge without interfering with its current UI recovery behavior.
2. Define a small versioned IPC protocol (localhost loopback with authentication/random per-install token, or another Android-safe channel). The bridge should report package, state, signature ID, confidence, timestamp, and service health only.
3. Add a Rust bridge client with heartbeat/staleness checks. If the bridge is absent, status must say UI detection is unavailable and clearly fall back to process-only mode.
4. Build a manual observe-only command that displays classifications without launching or force-stopping Roblox.
5. Collect and test examples for disconnect, kick, loading, Roblox home, active experience, app closed, and unrelated UI across multiple Android/Roblox versions.
6. Only after detection accuracy is established, enable configurable automatic recovery.

## Non-goals and safety

- Do not claim that Rust alone can inspect the Android UI.
- Do not infer a disconnect from process existence or a generic log line.
- Do not use OCR or screen capture without a visible permission/onboarding step.
- Do not save screenshots by default.
- Do not automatically install unrelated third-party automation apps.
- Do not make an accessibility permission a hidden prerequisite; explain its purpose and provide a process-only fallback.
- Do not run anti-AFK input; that feature is removed from the rewrite.

## Current confidence

| Method | Non-root stock Termux | Rooted Termux | Notes |
|---|---|---|---|
| Process detection | Available, subject to Android process visibility | Usually stronger | Detects app open/closed, not game connection |
| Logcat | Restricted/variable | Usually broader | Supplement only; not authoritative |
| UI hierarchy dump | Not guaranteed | Device-dependent | Probe only; ADB is the documented workflow |
| Accessibility bridge | Requires companion APK + user enablement | Also available | Preferred UI text source if Roblox exposes nodes |
| Screenshot + OCR | Requires supported capture API + consent | Root screenshot may be possible | Optional research track; avoid high-frequency polling |

**Release gate:** If accessible text does not expose Roblox's disconnect/kick overlay on the tested device, the product must report that limitation rather than silently fall back to process-only detection while claiming screen detection.
