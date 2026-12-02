# ADR 0002 — E0/E1 bounded local scan

Status: proposed; implementation and tests authored, not verified.

Use bundled rusqlite instead of SQLx in E0 to keep local database dependencies small. All runtime SQL operations execute in spawn_blocking; startup migration is synchronous. WAL, foreign keys, busy timeout, user_version migration v1 and default workspace. Persist scan snapshots, not secrets. UI receives structured errors; no input logging. Future retention and multi-instance locking must be reviewed; run a single desktop instance during development.

Initial scanner only accepts literal unicast IPs and explicit authorized flag. Max 256 endpoint combinations, 32 parallel connects, 1–3 s timeout, one active job. No DNS, discovery, privilege, stealth or service probing. Tokio cancellation stops new connects and drops in-flight futures. IPC polling 2 Hz replaces a streaming channel for this first slice; richer job subscriptions planned. On process crash persisted running jobs become interrupted on next startup; partial progress may be lost. Shutdown cleanup and live cancellation need native validation.

No OS firewall or network configuration. Native capability currently reports OS/architecture, not validated system tool availability. Dependency constraints and stable toolchain are provisional until actual lockfiles/MSRV/audit can be generated.
