# Runtime modes

Hoho Hub Rejoiner has two independent implementations. They are not interchangeable because Android restricts what a normal Termux process can observe and control.

## 1. Termux / Python

Best for:
- Monitoring several configured Android package IDs from one Termux process.
- Rooted devices where force-stop is available.
- Non-root devices where relaunching via HOME + an Android intent is sufficient.
- Lightweight process monitoring.

Detection:
- Checks whether the configured Android process exists using Android process tools.
- Reports process-alive state only. It cannot inspect Roblox's rendered game UI or prove that a server session is connected.
- A Roblox disconnect screen can remain visible while the process remains alive. Python mode may not detect that state.

Recovery:
- Root: attempts am force-stop, waits briefly, then starts the configured Roblox URI/share link.
- Non-root: sends HOME (it cannot force-stop another app through ordinary Android permissions), then requests the link launch.
- A successful Activity Manager response confirms that Android accepted the launch request, not that Roblox joined a server.

Scheduling:
- Multiple package entries are monitored in sequence.
- Recovery is intentionally serialized. The legacy max_concurrent_rejoins config value is accepted for compatibility but does not create concurrent workers.

## 2. Accessibility APK

Best for:
- Detecting visible reconnect, retry, error, and disconnect text.
- Clicking reconnect/retry UI controls where the app exposes accessible nodes.
- Non-root devices where UI-level recovery is required.

Source: android/ — build with Android Studio.

Important limitations and known work:
- Android source has not been changed in Python 0.6.0.
- The APK currently stores one configured package, unlike Python's package list.
- Accessibility events can be delivered on the service callback path; shell/process work must be moved off that callback and bounded by timeouts.
- System-owned dialogs may be outside the configured app package's accessibility event stream.

## 3. Running both

Both modes can target the same Roblox process, which can produce duplicate launches. Avoid running both against the same package unless their recovery policies are coordinated and tested.

## Recommendation

| Setup | Suggested mode |
|---|---|
| Several Roblox package IDs on a cloud phone/emulator | Python/Termux, with process-level limitations understood |
| One phone where visible reconnect dialogs matter | Accessibility APK |
| Rooted phone with reliable process-level recovery | Python/Termux |
| Non-root phone where disconnect UI remains open | Accessibility APK |
