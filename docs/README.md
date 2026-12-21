# Documentation index

This directory contains the maintained technical documentation for Hoho Rejoiner.

## Source of truth

When documents disagree, use this order:

1. Current source code and tests for implemented behavior.
2. [README](../README.md) for the user-facing product overview and supported workflows.
3. [Architecture](ARCHITECTURE.md), [runtime modes](MODES.md), and [storage map](STORAGE.md) for current technical behavior.
4. [Engineering plan](PLAN.md) for remaining work only.
5. [Changelog](../CHANGELOG.md) for a chronological record of changes.
6. [Audit archive](audit/README.md) for historical findings tied to the source snapshot each audit reviewed.

A historical audit or plan snapshot is not proof that a feature is still missing or currently works. Verify claims against the current source and the latest device-testing record.

## User documentation

- [Installation and Setup Guide (All 4 Types)](INSTALLATION.md)
- [Non-Root Android Setup Guide](NON-ROOT-ANDROID-GUIDE.md)
- [Android APK Guide](../android/README.md)
- [Configuration](CONFIGURATION.md)
- [Runtime modes and platform support](MODES.md)
- [Troubleshooting](TROUBLESHOOTING.md)
- [MuMu Windows controller](MUMU-WINDOWS-CONTROLLER.md)
- [MuMu tooling research and UI inspection findings](MUMU-TOOLING-RESEARCH.md)
- [Roblox session and credential boundaries](ROBLOX-SESSION-RESEARCH.md)

## Engineering documentation

- [Architecture and component responsibilities](ARCHITECTURE.md)
- [One-page product map](PRODUCT-MAP.md)
- [Architecture decision records](decisions/README.md) — rationale and consequences of significant implementation choices.
- [Engineering worker brief](WORKER-BRIEF.md)
- [Storage locations and data lifecycle](STORAGE.md)
- [Security model and boundaries](SECURITY.md)
- [Development and verification](DEVELOPMENT.md)
- [Versioning policy](VERSIONING.md)
- [Release build and publishing procedure](RELEASING.md)
- [Engineering roadmap](PLAN.md)
- [Historical Android/Termux rewrite baseline](RUST-TERMUX-REWRITE.md) — retained for context; not the current product specification or work tracker.
- [Device testing record](DEVICE-TESTING-AND-MUMU-ADB.md)
- [Android session-health signal research](SESSION-HEALTH-RESEARCH.md) — signal reliability, permission limits, and validation sequence.
- [Audit overview](AUDIT.md)

## Where to record future work

- **Implemented feature or behavior change:** update the relevant user/technical guide and add an entry to the Unreleased section of [CHANGELOG.md](../CHANGELOG.md) in the same change.
- **New design decision:** add the rationale and consequences to [Architecture](ARCHITECTURE.md) or a focused decision record under `docs/decisions/`; index it in [decisions/README.md](decisions/README.md).
- **Bug investigation:** add a dated report under [audit/](audit/), link it from [audit/README.md](audit/README.md), and distinguish source findings from runtime evidence.
- **Device or emulator test:** append the date, environment, exact test, observed result, and limitations to [Device Testing Record](DEVICE-TESTING-AND-MUMU-ADB.md). Never record passwords, private links, access codes, or session tokens.
- **Remaining work:** update [PLAN.md](PLAN.md); remove completed items rather than leaving them marked pending.
- **Version/release change:** follow [VERSIONING.md](VERSIONING.md) and [RELEASING.md](RELEASING.md).

## Scope invariants

- Support any Roblox experience; do not add game-specific assumptions.
- Keep Android/Termux and Windows/MuMu workflows distinct.
- The Android APK is a separate product; APK feature work is outside the current Windows/login-recovery workstream.
- No CI or GitHub Actions.
- No anti-AFK, macros, synthetic gameplay input, CAPTCHA bypass, credential harvesting, cookie extraction, or session-token injection.
- A running Roblox process is not proof of a healthy server session; an accepted launch request is not proof of a successful join.
