# Product map

**Status date:** 2026-12-16  
**Current implementation overview:** see [Architecture](ARCHITECTURE.md) and [Runtime modes](MODES.md).

```text
                         Hoho Rejoiner
                              |
               +--------------+--------------+
               |                             |
          Rust CLI/controller           Android APK
               |                       (separate product)
        +------+------+
        |             |
   Android/Termux   Windows host
        |             |
  LocalBackend    MuMu manager / ADB
        |             |
  Android package   Per-account VM mapping
  + process APIs    + live endpoint discovery
        |             |
        +------ Monitor engine ------+
                      |
            process state / recovery
                /             \
           local storage    Discord webhook
```

## Choose a runtime

| Situation | Use |
|---|---|
| Android phone/emulator with Termux | Rust CLI local mode |
| Windows PC with MuMuPlayer | Windows/MuMu controller |
| Windows PC with another ADB-connected Android device | Explicit ADB serial backend |
| Needs best-effort reconnect-button detection | Separate Android APK |

## Important boundaries

- The Rust monitor detects Android process state, not Roblox server-session health.
- The APK's AccessibilityService is separate and has no state bridge to the CLI.
- Windows account-to-VM assignments create separate device runtimes, but do not by themselves prove Roblox account/session isolation.
- Roblox sign-in remains user-controlled. The Windows Credential Manager feature is storage groundwork only; automatic login is not implemented.
- The tool supports any configured Roblox experience, not a specific game.
- No anti-AFK, macros, synthetic gameplay input, CAPTCHA bypass, cookie extraction, or session-token injection.

See [README](../README.md) for user workflows and [docs index](README.md) for the full reference.
