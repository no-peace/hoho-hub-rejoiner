# Architecture decision records

This directory records significant design decisions, including the context, selected approach, alternatives considered, and consequences. Records explain **why** the implementation looks the way it does; current implementation details remain in the architecture and feature guides.

## Decisions

- [ADR-0001 — Windows credential storage and authentication boundary](0001-windows-credential-storage.md)
- [ADR-0002 — Read-only Roblox login UI inspection](0002-read-only-login-ui-inspection.md)

## Maintenance

- Add a new numbered record when a decision changes a security boundary, storage model, platform architecture, compatibility contract, or long-term maintenance cost.
- Do not rewrite a decision to hide a later change. Mark it superseded and link the replacement.
- Update the relevant current guide and `CHANGELOG.md` when implementation changes; an ADR is not a substitute for either.
