# Security model and boundaries

## Sensitive data

The configuration file may contain private-server links, access codes, Job IDs, and a Discord webhook URL. Protect it as user data. Windows Credential Manager may separately contain an optional Roblox username/password pair saved through the Windows-only credentials commands.

Never commit or publish:
- Real configuration files.
- Roblox passwords, recovery codes, or 2FA codes.
- `.ROBLOSECURITY` cookies or other session tokens.
- Private-server URLs or access codes.
- Discord webhook URLs.
- Raw UI hierarchy dumps or diagnostic captures containing account data.

## Credential storage

The optional Windows credential vault uses the current Windows user's Credential Manager generic-credential API. Its target is namespaced by account name. The CLI can save, check, and remove entries without printing the password.

The retrieval function is not integrated into login automation. The monitor and `rejoiner login status` do not read saved credentials. Credential storage is not an automatic-login feature and remains optional groundwork.

The current Windows implementation wraps retrieved password text in `SecretString`, backed by `zeroize::Zeroizing<String>`, and redacts both username and password in `RobloxCredentials`' `Debug` output. The password's UTF-8 destination buffer and temporary UTF-16 buffer are zeroized when their owners are dropped. This is best-effort memory hygiene: it cannot guarantee erasure of copies made by the operating system, allocator, compiler, or API internals. The username remains an ordinary Rust `String`; do not treat the returned struct as safe to log or persist. The Credential Manager source buffer remains owned by Windows and is released through `CredFree`.

Roblox authentication remains within the official app's normal sign-in flow. The planned Windows feature may enter saved username/password credentials only after Rejoiner positively identifies the Roblox foreground package, supported login form, username/password fields, and submit control. It must never type into an uncertain foreground window or expose a password in process arguments, logs, status, screenshots, or diagnostics. CAPTCHA, 2FA, passkeys, device approval, and other security challenges remain manual; Rejoiner must pause and notify rather than bypass them. Official Quick Login may be used manually. Rejoiner must not extract/replay cookies, read private Roblox app databases, or inject session tokens.

## Read-only login UI inspection

The Windows-only `rejoiner login status ACCOUNT` command inspects an already-running assigned ADB/MuMu device. It refuses to auto-start MuMu. UIAutomator writes a temporary hierarchy file under `/data/local/tmp`; Rejoiner checks the file size before reading it (maximum 1 MiB), parses it in memory, and attempts to remove it on every normal return path. The captured XML, per-node text, and aggregated classification strings use zeroizing buffers. Raw hierarchy XML and screen text must never be logged, committed, or included in diagnostic reports. A process crash or device disconnection can prevent remote cleanup, so cleanup is best-effort rather than an absolute guarantee. The ADB foreground-package preflight reads only the resumed/focused component identifier; it does not retain or print full `dumpsys` output. If another package is reliably foreground, manual login inspection skips UIAutomator. A missing or denied foreground result is treated as unknown, not as proof that Roblox is backgrounded.

The classifier requires the first reported UI package to be `com.roblox.client` and preserves each node's class, resource ID, text, content description, password/clickable flags, and parent index. It recognizes a login form only when a button-like sign-in control and at least two EditText fields (including password evidence) share the same immediate UI parent. Challenge phrases are evaluated on their own node and may be corroborated by a related control; locale-independent resource-ID markers are also supported. A likely-authenticated UI requires a button-like sign-out control plus an authenticated navigation marker. Challenge and network-error phrases are handled before other labels. Generic Play/Continue labels and process presence are not authentication evidence. Ambiguous screens return `Unknown`. `LikelyLoggedIn` does not prove a live Roblox server session and must not independently resume monitoring. No screenshots, keyboard injection, taps, or credential entry are used.

## Process and device commands

- Execute external programs using argument arrays, not shell strings built from user-controlled input.
- Bound process execution with timeouts.
- Scope ADB operations to the selected serial.
- Discover MuMu ADB endpoints from current MuMu inventory; never infer ports from VM index.
- Treat stale or unavailable ADB state as a device error, not as proof that Roblox is absent.
- Do not repeat a launch request automatically when a timeout leaves its outcome uncertain.

## Logs and diagnostics

The updater verifies downloaded binaries against the release SHA-256 checksum file using an in-process streaming SHA-256 implementation. This confirms byte-for-byte integrity relative to that checksum file; it does not authenticate the publisher. Current Windows release binaries are unsigned, so SmartScreen reputation warnings remain possible. The Windows self-updater still uses a temporary PowerShell helper to replace the running executable after exit; its execution-policy override is a known hardening/reputation concern, not evidence that the binary is malicious.

Operational logs and doctor reports must not contain passwords, cookies, access codes, private URLs, or webhook credentials. Diagnostic output should contain only the minimum device and application information needed to troubleshoot.

When sharing a report, inspect it first for device identifiers or personal information. Never attach a raw credential-vault export or Roblox UI dump.

## Product safety invariants

- No anti-AFK behavior, gameplay macros, synthetic taps, movement, or input automation.
- No CAPTCHA bypass or 2FA automation.
- No credential harvesting, cookie extraction, session replay, or token injection.
- No unauthenticated LAN ADB exposure.
- Do not claim a successful Roblox server join from process presence or Android launch acceptance.
- Do not claim account isolation until different-account multi-instance testing supports it.

## Reporting a security issue

Do not post secrets or exploit details in a public issue. Provide a concise description, affected version/platform, reproducible non-sensitive steps, and sanitized logs. Keep credentials and real Roblox account identifiers out of the report.
