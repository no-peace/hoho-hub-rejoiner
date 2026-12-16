# ADR-0001: Windows credential storage and authentication boundary

- **Status:** Accepted for credential storage; authentication automation remains deferred.
- **Date:** 2026-12-16
- **Scope:** Windows CLI credential storage only.

## Context

The Windows controller may eventually need a user-approved recovery workflow when Roblox is signed out. Storing a password in `config.json`, logs, diagnostic reports, or a repository file would expose it to ordinary file handling and accidental disclosure. Reusing a Roblox session cookie would cross a more sensitive boundary and is not an acceptable substitute for normal sign-in.

## Decision

1. Store optional username/password pairs in the current Windows user's Windows Credential Manager as generic credentials.
2. Namespace entries as `HohoRejoiner/Roblox/<account-name>`.
3. Keep password entry hidden and make `status` reveal presence only.
4. Provide explicit `set`, `status`, and `remove` commands. Retrieval remains internal and is not connected to monitoring or login automation.
5. Use `zeroize` for application-owned password buffers and redact credential structures' `Debug` output.
6. Keep Roblox authentication user-controlled. Use normal Roblox sign-in or official Quick Login; do not extract cookies, inject session tokens, type passwords into an uncertain foreground window, bypass CAPTCHA, or automate 2FA.

## Alternatives considered

- **Plaintext in the JSON config:** rejected because it would mix passwords with routine application settings and backups.
- **`.ROBLOSECURITY` cookie storage/replay:** rejected because it stores and reuses an authentication session token rather than following Roblox's normal sign-in flow.
- **Automatic password typing through ADB/keyboard injection:** deferred. Focus, UI state, challenges, and unexpected dialogs make blind credential entry unsafe. A login-state detector must first classify known states and fail closed on unknown screens; any future authentication action requires explicit user consent and separate review.
- **No credential persistence:** remains the safest option for users who do not want to store a password. The vault feature is optional.

## Consequences

- Credentials are scoped to the current Windows user and are not part of the portable Rejoiner configuration.
- Users can remove stored entries independently of their Rejoiner profiles.
- The feature does not sign into Roblox. A saved credential is not evidence that the account is authenticated in a MuMu instance.
- Application-owned password buffers are zeroized on drop where the implementation uses `Zeroizing`; this is best-effort and cannot guarantee erasure of operating-system, allocator, or API-internal copies.
- The retrieved username is currently an ordinary in-memory `String`; callers must not log or persist it.
- The Windows Credential Manager source buffer is owned by Windows and released with `CredFree`.

## Follow-up requirements

- Implement login-state classification independently of password entry, with `Unknown` as the fail-closed result.
- Never save raw UI hierarchy dumps or screenshots containing account information.
- Do not connect credential retrieval to any sign-in action until the detector, consent model, challenge handling, and secret lifetime have been separately reviewed and tested.
- Update this ADR if the storage backend or authentication boundary changes.

## References

- [Storage map](../STORAGE.md)
- [Security model](../SECURITY.md)
- [Windows/MuMu controller](../MUMU-WINDOWS-CONTROLLER.md)
- [Engineering roadmap](../PLAN.md)
