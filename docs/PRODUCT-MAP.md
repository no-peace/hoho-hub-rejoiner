# Product map (one page)

```
                    ┌─────────────────────────────────────┐
                    │         Hoho Hub Rejoiner           │
                    └─────────────────────────────────────┘
                                      │
          ┌───────────────────────────┼───────────────────────────┐
          │                           │                           │
          ▼                           ▼                           ▼
 ┌─────────────────┐       ┌─────────────────────┐     ┌──────────────────────┐
 │  Rust CLI       │       │  Android APK        │     │  Windows + MuMu      │
 │  (Termux)       │       │  Accessibility      │     │  host controller     │
 │  v0.1.0         │       │  ~0.6.0             │     │  scaffold            │
 └────────┬────────┘       └──────────┬──────────┘     └──────────┬───────────┘
          │                           │                           │
          ▼                           ▼                           ▼
  Process death?              Disconnect UI text?          Emulator up?
  → VIEW intent rejoin        → click Reconnect            → ADB -s SERIAL
  Cannot see kick UI          → or deep-link               → then same process
  while process lives         while process lives            rules as Termux
 ```

## Choose a mode

| User situation | Use |
|----------------|-----|
| Phone / cloud phone / emulator **with Termux** | Rust CLI |
| Needs click **Reconnect** on a dialog | APK |
| Windows PC running **MuMu** multi-instance | Windows controller (in progress) |
| Same package, both APK + CLI | **Don’t** — pick one |

## Recovery guarantees

| Event | CLI | APK |
|-------|-----|-----|
| Roblox process killed / crash | Yes | Relaunch path |
| Disconnect screen, process still alive | No | Best-effort if Accessibility exposes text |
| Proof of server join | Never | Never |
