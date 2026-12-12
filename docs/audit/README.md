# Hoho Hub Rejoiner audit archive

This folder contains the source audits and remediation records.

- [Platform and UX remediation — 2026-12-12](2026-12-12-platform-ux-remediation.md): Android root-shell library adoption, non-blocking root checks, first-run UX, platform boundaries, free app prerequisites, and verification status.
- [Function-level implementation audit — 2026-12-10](2026-12-10-function-level-audit.md): source review of Python functions, Android source, configuration, updater, notifications, tests, and Android/Roblox platform behaviour.
- [Full baseline audit — 2026-12-08](2026-12-08-full-audit.md): baseline review of the Python and Android implementations.
- [Python remediation status](PYTHON-REMEDIATION.md): file-by-file summary of the Python changes merged to main.

## Audit conventions

- **Baseline** refers to the reviewed 0.5.2 source snapshot at commit 0e3d946 on main.
- **Merged** means the change is in main. It is not evidence of a successful Android runtime test or public release.
- **Open / deferred** means the issue remains in the repository or requires device-level validation.
- **Not tested** means no physical Android, Termux, rooted device, cloud phone, or emulator validation was performed.

The audits are source-level unless they explicitly state otherwise. A Python CI matrix was run during the earlier remediation phase, before the user instructed that CI must not be run. The workflow has since been removed. **Do not run CI or trigger GitHub Actions unless the user explicitly reverses that instruction.**
