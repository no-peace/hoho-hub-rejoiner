# Hoho Rejoiner audit archive

This folder preserves dated source reviews and technical research.

- [Launch-readiness audit — 2026-12-18](2026-12-18-launch-readiness-audit.md): installer 404 root cause, monitor state-machine fixes, release blockers, and local verification.
- [Android platform and UX remediation — 2026-12-12](2026-12-12-platform-ux-remediation.md): optional root handling, Accessibility detection, first-run UX, and verification notes.
- [Function-level implementation audit — 2026-12-10](2026-12-10-function-level-audit.md): detailed review of configuration, monitoring, notifications, update checks, tests, and platform behavior.
- [Full baseline audit — 2026-12-08](2026-12-08-full-audit.md): initial repository-wide review.
- [Screen-detection research — 2026-12-14](2026-12-14-roblox-screen-detection-research.md): options and constraints for observing Roblox disconnect/kick UI.

- [Original Rust/Termux rewrite plan](../RUST-TERMUX-REWRITE.md): retained as a historical baseline specification; it predates the Windows/MuMu controller and must not be treated as the current product specification.

## Archive conventions

These reports are historical source-level reviews. Their findings describe the exact snapshots they inspected and may have been superseded by later implementation work. Consult the current [engineering plan](../PLAN.md), [architecture](../ARCHITECTURE.md), and [runtime modes](../MODES.md) for present behavior. The rewrite plan is retained for historical context only.

Do not interpret a source review as evidence of successful runtime behavior. Physical Android and Termux verification must be recorded separately.

No CI or GitHub Actions should be added or triggered.
