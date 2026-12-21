# Runtime modes and platform support

**Status date:** 2026-12-16

Hoho Rejoiner has a Rust CLI/controller and a separate Android APK. The CLI supports local Android/Termux operation and Windows-hosted Android control. The APK has its own Accessibility-based detection path and is not integrated with the CLI monitor.

## Platform support

| Platform | Rust CLI/controller | Notes |
|---|---|---|
| Android / Termux | Primary supported runtime | Local package/process monitoring, launch recovery, foreground operation |
| Windows 10/11 x64 + MuMuPlayer | Implemented controller | MuMu lifecycle, live ADB endpoint discovery, account-to-VM assignment, per-account monitor runtimes, reconnect handling |
| Windows + other ADB devices | Backend supported | Explicit serial assignment for a reachable Android device; MuMu remains the primary Windows workflow |
| Android APK | Separate application | Accessibility-based screen observation; not a dependency of the CLI |
| macOS / desktop Linux | Not a supported runtime | May be useful for source inspection, but no supported device-controller workflow is claimed |

A source build or unit test is not the same as device verification. The device-testing record documents what has actually been tried and what remains unverified.

## Android / Termux CLI

- Installs the `rejoiner` executable into the Termux prefix.
- Uses Android package/process commands and package-scoped launch intents.
- Root is not required for normal process detection or relaunch.
- Runs the monitor in the foreground by default.
- Supports a profile picker, `--target`, and `--all` for enabled profiles with distinct package IDs.
- Uses an authenticated local control channel for monitor coordination and stop requests.
- Uses repeated absence checks, launch verification, cooldowns, exponential backoff, and bounded retries.

- Supports optional low-memory local OCR (`tesseract`, `pkg install -y tesseract`) on both rooted (`su -c screencap`) and non-root Wireless Debugging (`adb exec-out screencap`) setups to detect in-game disconnect, kick, and ban modals while Roblox stays alive. Without `tesseract`, it falls back cleanly to process-based crash/exit recovery.
- Supports configurable speed presets (`rejoiner config speed fast|balanced|conservative`).

## Windows / MuMu controller

Windows is a host-side controller. It does not use Termux paths or execute Android-local package commands directly.

- MuMu instances are discovered through MuMu's management CLI.
- ADB host/port endpoints are read from live inventory; VM-index-to-port formulas are not used.
- Each configured account is assigned a distinct MuMu VM. Existing assignments are reserved before deterministic default assignment.
- The controller can start the assigned VM, wait for player/Android readiness, connect ADB, and wait for Android boot completion.
- Every device-specific ADB operation is scoped to the selected serial.
- Recoverable ADB errors trigger a bounded inventory refresh/reconnect attempt.
- Each account runtime has an independent backend and monitor state.
- Windows has an authenticated local control channel for single-instance coordination and stop requests.
- Stopping the monitor does not automatically shut down MuMu.
- Visual error-screen checks run asynchronously every 15 seconds; the monitor does not require a positive active-gameplay classification to complete a rejoin action.
- Two consecutive disconnect/network-error observations trigger a rejoin request.
- Error 267/600 or explicit experience-ban text triggers shutdown of only the assigned MuMu VM and a notification.
- Error 268 or explicit kick text triggers an ADB shell `am force-stop` of Roblox followed by a relaunch request (no Android root required for host ADB). Three distinct kick events within ten minutes stop only the assigned VM and notify.
- Unknown UI, loading, Home, ADB loss, and stale observations never trigger a ban shutdown.

For a generic ADB device, an explicit serial can be assigned to a profile. Use the MuMu assignment path for MuMu instances so the controller can resolve the current endpoint after restarts.

### Windows commands

```powershell
rejoiner mumu list
rejoiner mumu start VM_INDEX
rejoiner mumu stop VM_INDEX
rejoiner mumu endpoints
rejoiner adb list
rejoiner adb connect HOST:PORT
rejoiner target mumu "Account name" VM_INDEX
rejoiner target device "Profile name" SERIAL
rejoiner start --all
rejoiner status
rejoiner stop
```

## Roblox sign-in

Roblox sign-in is manual. Rejoiner does not request, collect, or store Roblox usernames or passwords, and does not automate password entry, CAPTCHA, 2FA, passkeys, or device approval. The Windows `rejoiner login status ACCOUNT` command is read-only and never enters credentials.

## Android APK

The standalone Android APK (`com.hohohub.rejoiner`) uses an AccessibilityService combining three layers:
- Native Accessibility tree inspection for standard Android dialogs.
- Low-memory on-device ML Kit OCR via `AccessibilityService.takeScreenshot()` (Android 11+, no root needed; optional root `screencap` fallback on Android 7–10) to read in-game Roblox `SurfaceView` error modals and tap **Reconnect** before falling back to a full deeplink relaunch.
- Automatic Leave/Crash absence relaunch and immediate Roblox launch when tapping **Start monitoring**.

The APK supports one configured Roblox package and must not be run alongside the CLI monitor against that same package.

## Detection semantics

Keep these states distinct:

1. MuMu player process started.
2. Android environment reported ready.
3. ADB transport connected and authorized.
4. Roblox package installed.
5. Roblox process observed.
6. Android accepted a launch request.
7. Explicit Roblox failure UI observed (disconnect, kick, ban, login/challenge).

The recovery workflow does not need to positively verify that Roblox joined the intended server. It reports that Android accepted a launch request, then monitors the process and supported failure screens. Do not label launch acceptance as independently verified server connectivity.

## Background operation

Foreground monitoring is the default. Android/OEM power management can stop background processes. Battery-unrestricted settings and a Termux wake lock may improve reliability but cannot guarantee continuous operation.

See [Architecture](ARCHITECTURE.md), [MuMu controller](MUMU-WINDOWS-CONTROLLER.md), [device testing record](DEVICE-TESTING-AND-MUMU-ADB.md), and [roadmap](PLAN.md).
