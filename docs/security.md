# Security

Scope: owned or explicitly authorized systems only. Treat all remote data as untrusted. Local-only UI, restrictive CSP, typed validated IPC; no unrestricted shell/fs/http plugin. No telemetry, startup probes, plaintext credentials or automatic external requests. TCP connect only on explicitly selected targets, bounded concurrency and timeouts. No elevated main process. Future privileged helper requires separate design review, authenticated local IPC, allowlisted actions, independent rollback and VM tests.

SQLite is not encrypted by default. Persist only needed metadata; no secrets or patient data. Prefer structured error codes and avoid logging raw inputs or errors containing credentials. Future secret adapters, host-key verification and retention policies are not implemented.

Threat model and acceptance: specification §13.2, AT-12–14.
