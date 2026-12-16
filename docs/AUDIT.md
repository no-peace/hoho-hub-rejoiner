# Audit index

The repository's dated source audits and technical research are retained in the [audit archive](audit/README.md). These reports preserve what was observed at the time; they are not automatically current implementation documentation.

For current behavior, start with the [documentation index](README.md), especially:

- [Architecture](ARCHITECTURE.md)
- [Runtime modes](MODES.md)
- [Storage locations](STORAGE.md)
- [Security boundaries](SECURITY.md)
- [Engineering roadmap](PLAN.md)
- [Device testing record](DEVICE-TESTING-AND-MUMU-ADB.md)

The source code and tests are authoritative for implemented behavior. Device-testing records are authoritative only for the specific environments and actions they document. Never infer a successful runtime result from a source audit alone.

No CI or GitHub Actions should be run for this project.
