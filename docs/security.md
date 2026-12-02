# Security

Scope: owned or explicitly authorized systems only. Treat all remote data as untrusted. Local-only UI, restrictive CSP, typed validated IPC; no unrestricted shell/fs/http plugin. No telemetry, startup probes, plaintext credentials or automatic external requests. TCP connect only on explicitly selected targets, bounded concurrency and timeouts. No elevated main process. Future privileged helper requires separate design review, authenticated local IPC, allowlisted actions, independent rollback and VM tests.

SQLite is not encrypted by default. Persist only needed metadata; no secrets or patient data. Prefer structured error codes and avoid logging raw inputs or errors containing credentials. Future secret adapters, host-key verification and retention policies are not implemented.

Threat model and acceptance: specification §13.2, AT-12–14.

SSH profile credentials: optional Windows Credential Manager entry, no plaintext password in SQLite, no credential-read IPC, per-profile identity binds UUID, host, port, username and verified fingerprint. User explicitly authorizes connect, verifies first host key independently, every subsequent auth compares negotiated host key before sending password. Same-user processes may access vault; no master-password isolation. Backend and UI memory/IPC copies are not guaranteed erased. Profile and vault updates span two stores and are not atomic; partial errors are surfaced, metadata may remain, delete/remove retry cleans credential. No cloud sync/export.

Interactive remote shell is explicit user action on authenticated pinned session, not arbitrary local command IPC. One PTY, no command logging, bounded queue/scrollback, no automatic replay after unknown delivery errors, no auto reconnect. Typed passwords cleared on tool hide as well as save/connect; memory copies still not guaranteed erased. No external link addon. Test terminal escape handling and CSP before release.

Remote editor: explicit save and connection UUID, SHA256 content+metadata version, exclusive private temporary and backup, verified read-back; no chmod/chown on original, no delete fallback when rename fails. Replacement can lose ACLs/xattrs/hardlink identity; user acknowledgement required and ordinary uid/gid/mode verified. Optimistic check not atomic compare-and-swap. Never auto-apply/restart configuration. Backups remain on remote server; no auto deletion.

Remote mutations require explicit confirmation and exact connection UUID. Permanent deletion requires typing source path; no recursive delete, no root, no overwrite, no intentional link traversal. Parent lstat and size/mtime checks are best effort and not race-free. Remote error after request may be ambiguous; no automatic retry. No privileged shell or permission escalation.

Network Auto-Adapt planning only: no automatic address or DHCP changes. Microsoft documents New-NetIPAddress disabling enabled DHCP, so no alias apply until dedicated privileged helper and independent rollback are verified. Manual CIDR, candidate addresses are unobserved only, not confirmed available. No subnet sweep or egress.

Unprivileged SQLite v4 preparation is a single replaceable read-only proposal, never trusted for future privileged changes. No rollback commands from DB, no automatic apply, no secrets. Snapshot includes network inventory; explicit user storage, discard supported. Future helper must independently read/validate live state, use protected recovery journal and prove rollback armed before mutation.

Pure network transaction model is not a security boundary, watchdog or IPC permission. Only a future trusted helper may originate arm/commit/rollback evidence and monotonic timestamps. No exposed apply endpoint. Runtime implementation and protected helper distribution remain mandatory.

Helper prototype has no privileged IPC or live CLI. Optional experimental native primitive is unsafe to call without independent live preflight and trusted installed helper; no elevated PowerShell, no arbitrary command, no persistent settings. Identity read-before-delete not atomic. OS lifetime is a fallback hypothesis requiring crash/sleep/reboot tests, not proof of rollback. Default simulation only.

Firewall read-only first slice, exact one-port inbound allow proposal, explicit profile and restricted source (LocalSubnet or private /24–/32), no arbitrary command or mutation. ActiveStore evidence not effective policy solver; no ownership implied by proposed ID. No global disable or bypass.

xterm renders dynamic CSS for ANSI and cell measurements. Allow inline CSS only; Tauri asset CSP modification disabled specifically for style directives, not script-src. Local assets, IPC connection restrictions and script-src self retained. No remote HTML injection. Packaged WebView2 validation pending.

Every remote operation now selects explicit connection UUID; no global active target. Per-connection jobs, no cross-session fallback. Max 8 open connections, serialized connection establishment, no auto credential replay. Same-connection mutex still serializes SFTP and shell operations.

2026-12-02 transport split supersedes the shared mutex statement above: two separately pinned SSH handshakes and password authentications within the same explicit Connect, no new persistence or credential replay after connect. A failed second transport prevents registry publication; host-key mismatch is preserved as a hard failure. One logical ID routes both independently locked transports. Maximum eight logical connections/16 authenticated transports; disconnect removes both; no auto reconnect.

Private-key login: explicit local file selection, bounded textual OpenSSH/PEM envelope, key read only after user confirms or selects a pinned host. Frontend File/text/IPC copies are transient but not guaranteed erased; Rust-owned key/passphrase wrapped in Zeroizing and dropped after the two authentication attempts or on error. No raw key/passphrase in diagnostics, SQLite, settings, vault or remote file API; ssh2 computes public key and performs proof of possession locally. Both SSH transports check host pin before authentication, exactly one method per request, no password fallback or reconnect. Clear file selection/passphrase on hide, profile/auth-mode change and completed attempt; guard asynchronous file read against stale selection. This is not protection from compromised local processes or WebView code. PPK, agent, key generation and persistent key configuration deferred.
