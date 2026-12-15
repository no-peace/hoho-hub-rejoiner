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
 │  Rust CLI       │       │  Android APK        │     │  Windows + ADB       │
 │  Termux local   │       │  Accessibility      │     │  host monitor        │
 │  established    │       │  separate product   │     │  experimental        │
 └────────┬────────┘       └──────────┬──────────┘     └──────────┬───────────┘
          │                           │                           │
          ▼                           ▼                           ▼
  Process death?              Disconnect UI text?          ADB device online?
  → VIEW intent rejoin        → click Reconnect            → -s SERIAL
  Cannot see kick UI          → or deep-link               → same monitor rules
  while process lives         while process lives            as Termux local
```

## Choose a mode

| User situation | Use |
|----------------|-----|
| Phone / cloud phone / emulator **with Termux** | Rust CLI local mode |
| Already-running emulator / phone / cloud phone with ADB on a Windows host | Experimental Windows ADB mode (one device) |
| Needs click **Reconnect** on a dialog | APK |
| Windows PC running multiple MuMu instances | Future multi-instance controller |
| Same package, both APK + CLI | **Don’t** — pick one |

## Recovery guarantees

| Event | CLI | APK |
|-------|-----|-----|
| Roblox process killed / crash | Yes | Relaunch path |
| Disconnect screen, process still alive | No | Best-effort if Accessibility exposes text |
| Proof of server join | Never | Never |
