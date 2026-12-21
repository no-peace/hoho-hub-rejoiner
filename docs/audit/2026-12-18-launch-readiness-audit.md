# Hoho Rejoiner — Launch Readiness Audit

**Date:** 2026-12-18
**Branch:** `main`
**Scope:** Rust CLI, Windows/MuMu recovery, Android/Termux runtime logic, configuration, installers, updater, build packaging, and current documentation. The separate APK was excluded from this pass, consistent with the existing project priority.

## Executive result

**Status: release candidate built; not ready for public stable release.** Windows and all four Android/Termux ABI binaries now build from the audited source. The stable release channel remains intentionally disabled and no matching GitHub Release/tag is published. No release was published or enabled.

The Windows installer's reported 404 was caused by a real installer bug: it ignored `enabled: false` and called the GitHub Release API anyway. That behavior is fixed. The installer now exits before the API request when the channel is disabled, and provides a specific actionable message if an enabled manifest points to a missing release.

## Findings fixed in this audit

| Severity | Area | Finding | Resolution |
|---|---|---|---|
| High | Windows installer | Ignored the stable manifest's `enabled` switch and exposed a raw GitHub 404 | Validate the Boolean switch and stop before release lookup when disabled; translate 404 into a release/tag explanation |
| High | Recovery state | A late positive active-experience observation could not change `NOT FIXED` to `FIXED` after the recovery deadline had cleared | Permit a later positive active observation to confirm a previously unconfirmed recovery |
| High | Failure backoff | Any process-alive state other than a small list of explicit failures could clear consecutive failures, including Unknown/Loading | Windows failure history now resets only after stable process presence plus positive `ExperienceActive` evidence |
| High | Kick policy | A persistent kick screen could be counted again if an intermediate visual probe returned Unknown | Added a kick-screen latch; Unknown observations retain it, and only known non-kick observations clear it |
| Medium | Release build script | A caller-supplied output directory could resolve outside the repository and be recursively deleted | Canonicalize and constrain output paths to repository children; reject reparse points/junctions |
| Medium | Legacy config migration | The original Python `accounts` format could contain both a private link and Place/access fields, causing an otherwise importable account to fail validation | Private link now takes precedence and incompatible Place/access/Job fields are cleared during migration |
| Medium | Android cross-build | Windows-only imports/functions caused Android compilation errors and dead-code warnings | Gate platform-specific imports/functions and allow test-only Windows subprocess helpers to remain available without Android warning failures |

Regression tests were added for the recovery-state, kick-latch, failure-reset, and legacy-migration cases. Windows-only ADB/MuMu assignment tests are now correctly gated so Linux builds test the supported non-Windows configuration instead of asserting Windows-only behavior.

## Follow-up hardening pass

The follow-up review found that the shared subprocess runner already had a bounded mode, but its default `run()` path still used unbounded capture. The screenshot-to-file path also checked file size only after the child had finished writing. Both paths are now bounded:

- Default subprocess capture is limited to 1 MiB stdout and 64 KiB stderr. Readers continue draining after the cap to avoid pipe deadlocks; callers receive an error instead of incomplete output.
- Screenshot stdout is streamed to a temporary file with the existing 8 MiB screenshot limit enforced while writing. Truncation is explicit and makes the command unsuccessful; the caller removes the partial file.
- Updater version checks compare parsed SemVer values exactly. Android post-replacement and the Windows helper also use exact version equality rather than substring matching.
- Regression tests cover oversized stdout, oversized stderr, bounded file writes, and strict version parsing.

### Follow-up verification

- Windows: `cargo fmt --all -- --check`, `cargo check --locked --all-targets`, `cargo test --locked` (127 passed), `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --release --locked` — passed.
- Linux/WSL: same formatting, check, test (65 passed), Clippy, and release-build gates — passed.
- Android/Termux: `cargo check --locked --all-targets`, Clippy with warnings denied, `cargo test --no-run --locked`, and release builds — passed for ARM64, ARMv7, x86, and x86_64.
- Windows release candidate was rebuilt; Android release assets were rebuilt into the same candidate. All five SHA-256 entries verified, and Windows `--version` / `start --help` smoke checks passed.
- PowerShell syntax checks passed for both installers/build scripts; `git diff --check` passed.
- No CI, release publication, or MuMu VM operations were performed.

## Logic review coverage

- **CLI and commands:** command dispatch, interactive picker, bulk mode, target enable/disable, default MuMu assignment, distinct-device validation, restart/stop flow, and status serialization.
- **Configuration:** schema defaults, validation bounds, Roblox URL/Place ID checks, secret redaction, atomic persistence, and both legacy migration formats.
- **Monitor:** primary-process checks, absence hysteresis, asynchronous visual probes, probe timeout/staleness, disconnect confirmation, recovery cooldown/backoff, cold-start counting, kick/ban handling, terminal VM-stop policy, snapshots, and dashboard state.
- **ADB/device backend:** serial validation, package/process detection, focused display selection, screenshot/UI hierarchy capture, launch argument construction, force-stop, output sanitization, and reconnect boundaries.
- **MuMu backend:** inventory parsing, VM-to-ADB endpoint mapping, readiness deadline, auto-start behavior, backend refresh, and VM-scoped stop.
- **Visual classifier/OCR:** bounded XML parsing, per-node evidence, conservative disconnect/kick/ban/login classification, active-experience heuristics, OCR timeout and capture cleanup.
- **Process/control/storage:** bounded subprocess execution, authenticated local stop channel, path discovery, atomic file replacement, and platform-specific process parsing.
- **Notifications/updater:** Discord webhook allowlist, no-mention payloads, rate limiting/deduplication, manifest validation, release asset selection, SHA-256 verification, and staged update replacement.
- **Install/build scripts:** Windows manifest and release checks, checksum/version verification, rollback path, PowerShell syntax, WSL Android build path, output cleanup boundaries, and release asset generation.

This is a source-level logic review plus local automated verification. It is not proof of correctness on every Android/MuMu/Roblox version.

## Local verification

### Windows

- `cargo fmt --check` — passed
- `cargo check --locked --all-targets` — passed
- `cargo test --locked` — 127 passed, 0 failed
- `cargo clippy --locked --all-targets -- -D warnings` — passed
- `cargo build --release --locked` — passed
- `git diff --check` — passed
- PowerShell parser validation — passed for `install-windows.ps1` and `scripts/build-release.ps1`
- Windows installer disabled-channel test — passed; it stopped before release API lookup
- Windows release executable — `--version` and `start --help` smoke checks passed

### Linux / WSL host

- `cargo fmt --check` — passed
- `cargo check --locked --all-targets` — passed
- `cargo test --locked` — 65 passed, 0 failed
- `cargo clippy --locked --all-targets -- -D warnings` — passed
- `cargo build --release --locked` — passed

### Android / Termux

- Android NDK r29 found in WSL; API 23 Clang wrappers used
- `cargo check --locked --all-targets` — passed for ARM64, ARMv7, x86, and x86_64
- `cargo clippy --locked --all-targets -- -D warnings` — passed for all four Android targets
- `cargo test --no-run --locked` — test harness compiled for all four Android targets; tests were not executed on a physical Android device
- Release binaries built for all four ABIs
- ELF headers confirmed AArch64, ARM, Intel 80386, and x86_64 architectures
- `scripts/build-android-wsl.sh` — Bash syntax passed; it built all four assets while preserving the Windows executable

### Combined release candidate

- Candidate directory: `dist/release-candidate-0.1.0`
- Contains Windows x64 plus all four Android/Termux ABI binaries
- Combined `SHA256SUMS.txt` verification passed for all five binaries
- Final Windows x64 candidate SHA-256: `063077f8fd2f2fa1edbd382deabe50d66b8de6e96d9e1f0047974b8cb40613e3`
- Final candidate was rebuilt after the final source changes; Windows `--version` and `start --help` smoke checks passed
- Windows and WSL Android build output guards rejected external paths and preserved sentinel files
- No CI or GitHub Actions were run

## Release blockers and residual risks

1. **No public stable release exists.** The stable manifest points to `v0.1.0` with `enabled: false`; GitHub has no published Release or tag. Do not enable the manifest until the matching tag, all five platform assets, and `SHA256SUMS.txt` are published.
2. **No current live MuMu recovery test was run.** No VM was started, stopped, or restarted during this audit. A reproducible disconnect-to-active test and controlled kick/ban shutdown tests remain necessary.
3. **Visual active detection is heuristic.** It is game-agnostic text evidence, not an authoritative Roblox session/server signal. Some games or languages may expose too little text and remain Unknown/NOT FIXED.
4. **Account isolation is unproven.** The historical same-account multi-instance test produced a session conflict. Use distinct Roblox accounts per concurrently running VM and do not claim isolation until independently validated.
5. **Windows binaries are unsigned.** SmartScreen reputation warnings may occur. SHA-256 protects against accidental/corrupt downloads relative to the published checksum; it does not authenticate the publisher.
6. **Dependency scan completed in the follow-up below.** The initial baseline scan found two high-severity `quick-xml` advisories; both are fixed by the upgrade to 0.41.0.
7. **APK excluded.** Its AccessibilityService and Gradle build path were not audited or rebuilt in this pass.

## Release decision

Keep `updates/stable.json` disabled. A complete local release candidate now exists for Windows x64 and all four Android ABIs, with verified combined checksums. Do not publish or enable it until current live MuMu recovery and controlled kick/ban tests are recorded, the remaining release-security decisions are addressed, and the matching GitHub Release/tag is published.

## Follow-up: dependency security and installer validation

A RustSec audit was run against the committed lockfile using the official `cargo-audit 0.23.0` Windows release binary. The downloaded archive SHA-256 was verified against the digest published by the GitHub Releases API before execution.

### Findings and remediation

The initial scan covered 121 crate dependencies and identified two high-severity advisories in the Windows-only `quick-xml 0.38.3` dependency:

- `RUSTSEC-2026-0194` (CVSS 7.5): quadratic-time duplicate-attribute checking on large XML start tags.
- `RUSTSEC-2026-0195` (CVSS 7.5): unbounded namespace declaration allocation in `NsReader`.

Both are fixed upstream in `quick-xml 0.41.0`. The dependency is pinned to `=0.41.0`; the package MSRV and its README/development documentation were raised from Rust 1.75 to 1.88. The locked `clap_builder 4.6.10` dependency uses the Rust 2024 edition (minimum Cargo/Rust 1.85), while the locked ICU 2.4.0 dependency family requires Rust 1.88. The actual lockfile therefore requires Rust 1.88. The Windows XML attribute decoding call now uses the explicit XML 1.0 normalization API.

A second `cargo audit` scan completed successfully: 121 dependencies scanned, zero known vulnerabilities reported.

### Additional installer issue

The Windows installer previously checked whether the binary's `--version` output contained the manifest version. That could accept a longer, non-equal version token. The installer now extracts the final Semantic Version token and compares it with the manifest using exact case-sensitive equality for both the staged and installed executable. The exact-token helper was tested with an exact version and a different valid SemVer build-metadata token.

### Verification

- Windows `cargo fmt --all -- --check` - passed.
- Windows `cargo check --locked --all-targets` - passed.
- Windows `cargo test --locked` - 127 passed, 0 failed.
- Windows `cargo clippy --locked --all-targets -- -D warnings` - passed.
- Windows `cargo build --release --locked` - passed.
- Windows executable `--version` and `start --help` smoke checks - passed.
- PowerShell parser checks for `install-windows.ps1` and `scripts/build-release.ps1` - passed.
- `bash -n` checks for `install.sh` and `uninstall.sh` - passed.
- Windows installer version-token helper accepted exact SemVer output and rejects non-equal tokens by exact comparison.
- `cargo audit` - passed with zero known vulnerabilities across 121 dependencies.
- Rust 1.88 MSRV: `cargo +1.88.0 check --locked --all-targets`, `cargo +1.88.0 test --locked` (127 passed), and `cargo +1.88.0 clippy --locked --all-targets -- -D warnings` - passed. The current stable rustfmt was used for formatting checks because rustfmt output differs between toolchain releases.
- WSL Linux host: formatting, `cargo check --locked --all-targets`, `cargo test --locked` (65 passed), Clippy with warnings denied, and release build - passed.
- Android ARM64, ARMv7, x86, and x86_64 each passed `cargo check`, Clippy with warnings denied, `cargo test --no-run`, and release build using the WSL NDK. The WSL builder now exports the NDK `llvm-ar` tool required by `ring`.
- The local release candidate was rebuilt for all four Android ABIs and Windows after the dependency and source updates; all five SHA-256 entries verified. Final Windows candidate SHA-256: `063077f8fd2f2fa1edbd382deabe50d66b8de6e96d9e1f0047974b8cb40613e3`.
- No CI, MuMu VM operations, or public release actions were performed.