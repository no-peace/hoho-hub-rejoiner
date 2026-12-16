# ADR-0002: Read-only Roblox login UI inspection

- **Status:** Accepted
- **Date:** 2026-12-17
- **Scope:** Windows CLI controlling an already-running MuMu or ADB device

## Context

The credential vault is optional groundwork, but the project needs to distinguish a signed-out Roblox client from a challenge, loading screen, network error, or an ambiguous screen before any future recovery workflow can be considered. The prior MuMu Android 15 experiment showed that UIAutomator can return a non-zero exit code while still producing readable XML. It did not establish reliable login-screen markers.

## Decision

Implement a read-only command, `rejoiner login status ACCOUNT`, that inspects only the device already assigned to the selected account.

- Do not start a stopped MuMu instance as a side effect.
- Do not enter passwords, tap controls, inject keyboard input, or interact with CAPTCHA/2FA.
- Use Android UIAutomator hierarchy XML, not screenshots or OCR.
- Use a temporary device-side file, check its size before reading (maximum 1 MiB), parse in memory, attempt cleanup on all normal return paths, and zeroize the captured XML and parsed text buffers.
- Never log, persist, or commit raw hierarchy XML or UI text.
- Require the first package reported in the hierarchy to be `com.roblox.client`.
- Classify only strong, explicit signals. Require a sign-in indicator plus password and multiple edit fields for `LoggedOut`; require sign-out plus authenticated navigation for `LikelyLoggedIn`; prioritize challenge and explicit network-error indicators.
- Return `Unknown` when the screen is ambiguous or package identity is absent.
- Keep this command disconnected from monitor decisions. A likely-authenticated UI is not proof of a Roblox server session.

## Alternatives considered

1. **Automatic username/password typing:** rejected because focus can change, Roblox may show CAPTCHA/2FA, and UI state has not been validated. Credentials must not be typed into an uncertain foreground window.
2. **Cookie/session extraction or injection:** rejected; it bypasses Roblox's normal authentication boundary.
3. **Screenshots and OCR:** rejected for the initial implementation because screenshots retain more personal screen content and OCR introduces additional ambiguity.
4. **Third-party Python/Node/MCP MuMu wrapper:** rejected as a runtime dependency. The existing Rust MuMuManager/ADB layer already provides lifecycle and device transport.
5. **Assume Play/process presence means logged in:** rejected; neither is authentication evidence.

## Consequences

- Adds the pinned `quick-xml` parser only to Windows builds.
- Adds synthetic tests for strong markers, wrong package, generic Play labels, malformed XML, and size limits.
- The first live command smoke test returned `Unknown`; known logged-in, logged-out, challenge, loading, and network-error screens still need separate validation.
- The feature is diagnostic only. It does not resume monitoring or use the credential vault.
- Remote cleanup is best-effort: if the device disconnects or the host process crashes, a temporary device-side file may remain until manually removed or the device is cleaned up.

## Revisit when

Known real Roblox UI fixtures can be captured and sanitized for each relevant client state, or Roblox changes its UI in a way that invalidates the current signals.
