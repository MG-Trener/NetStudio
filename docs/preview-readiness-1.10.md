# Consolidated Windows preview readiness — 1.10a

Baseline inspected: e83db8b8df38def8f416f76c14561c29d526d3df. This is a source review, not a successful current build. Historical successful Windows CI run 46950152305 tested 78eb029, not this revision. The owner has paused all builds/CI until explicit authorization. Windows 11 x64 desktop, Debian 11–13 remote. No production clinical systems, real adapter/firewall mutation or unauthorized probes during validation.

## Current scope and acceptance

All native checks below are NOT RUN on the current source. “Source” means an implementation exists, not that the entire original requirement is fulfilled.

| Requirement | Current source scope | Remaining limitation / acceptance |
|---|---|---|
| R01 Ping / terminal | ICMP finite/continuous; SSH PTY with xterm mouse/key/clipboard | Windows→Debian MC, Unicode, resize, close/reconnect; local interactive shell not implemented |
| R02 Debian files | SFTP dual-pane, editor, search, log follow, create/move/delete | Verify conflicts, metadata, backup, symlink and permissions, recursive boundaries |
| R03 Network adaptation | Adapter inventory, on-link discovery, candidate plan, persisted proposal | Actual IP assignment, independent watchdog, rollback and privilege boundary not delivered |
| R04 Transfer | SFTP copy/upload/download, queue and manual download resume; FTP streaming queue | Verify integrity, interrupted delivery, staging, no overwrite; FTP resume absent |
| R05 Scanner / firewall | TCP port scanner; read-only Windows firewall inventory and proposed allow rule | Rule apply/profile toggle/rollback and remote firewall absent; no port-open guarantee |
| R06 SSH | Password/key auth, pinned host, vault profiles, multiple tabs and dedicated PTY | Verify real authentication, key formats, concurrent tabs and cleanup |
| R07 SFTP | Integrated into Remote Manager | Verify real Debian 11–13 interoperability and filesystem semantics |
| R08 IP calculator | IPv4/IPv6, split, membership, compare | Verify boundary cases and copy |
| R09 WHOIS / RDAP | RDAP, cache, special-use and .kz HTTPS fallback | Classic TCP/43 and manual import added in source; live registry acceptance pending |
| R10 Speed Test | One-shot LAN TCP client/server, upload/download | Source only; standalone Debian Python peer added; UDP, external and native acceptance pending |
| R11 Netstat | Integrated diagnostics, interfaces, sockets, routes, neighbors | Verify native output and partial visibility |
| R12 Pktmon | Read-only inventory, offline PCAP/PCAPNG, bounded ETL conversion and TCP/HL7/ASTM analysis | Live capture, ownership and privileged cleanup absent |
| R13 Stack | Rust/Tauri 2/React/Tokio/SQLite source | Locks and exact toolchains missing; compile/lint/tests pending |
| R14 Offline / platform | Bundled UI, Windows-first | Offline NSIS configuration added; no artifact or clean Windows acceptance; Linux desktop deferred |
| R15 Workspace | Single selected tool, empty startup, localized navigation | Planned API/Protocol/Network Monitor/Database Studio are placeholders; Debian remote monitoring exists separately |

## Release gates, in order

| Gate | Acceptance evidence required | Current status |
|---|---|---|
| G01 Dependencies | Authorized candidate lock resolution; review Cargo.lock/pnpm-lock.yaml, exact Rust/Node versions, licenses and known vulnerabilities; commit reviewed files | BLOCKED: explicit authorization and locks absent |
| G02 Static and compile | IPC checker, frontend lint/typecheck/unit/build, rustfmt, Rust workspace tests, clippy, native helper type check, native build | NOT RUN |
| G03 Artifact | All checks green; BUILD.txt identifies exact commit and toolchains; lock and executable SHA256 match | NOT RUN |
| G04 Windows basic | Standard-user clean Windows 11 VM, WebView2, start/close/resize, RU/EN/themes, no unsolicited traffic or console flash; no Npcap installed | NOT RUN |
| G05 Network tools | Authorized loopback/lab TCP/ICMP/DNS/trace; bounded results, stop, no duplicate jobs; diagnostics, RDAP offline/cache | NOT RUN |
| G06 Remote tools | Debian 11/12/13 lab; host-key mismatch before auth; password/key/vault; MC mouse/function keys, separate SSH tabs; SFTP CRUD/copy/queue/resume/uncertain delivery; read-only monitor and explicitly authorized service actions on disposable services | NOT RUN |
| G07 FTP/FTPS | Disposable FTP server, trusted certificate and rejection fixtures, no downgrade, scoped cancellation, unique upload, no replacement, queue stop on failure | NOT RUN |
| G08 Capture | Synthetic nonclinical captures, malformed input, cap/stream gaps, ETL cleanup, memory/page limits, no payload in logs, no live start/stop | NOT RUN |
| G09 SQLite | Backup test DB, upgrade 0–8, rollback on failure, reject future version, interrupted job and vault metadata preservation | NOT RUN |
| G10 Lifecycle | Repeated panel switches/open/close, cancel before registration, lost IPC reply, disconnect, RAM/CPU baseline and trend, hidden polling, no automatic replay | NOT RUN |
| G11 Security/release | Review privileged paths/CSP/dependencies, logs redact secrets and clinical data, SBOM, notices, signed/offline installer if required | NOT RUN / installer absent |

The manual workflow currently exists only on the development branch; GitHub workflow_dispatch availability is not guaranteed until the workflow exists on the default branch. Do not merge main or add automatic triggers without owner approval. If necessary, resolve locks locally on an authorized Windows machine using the documented commands.

## Source review caveats

- The status tables in historical requirements/roadmap sections preserve prior snapshots; use this consolidated matrix for the present preview scope.
- Closing a workspace tool hides it and preserves visited state; it does not guarantee that SSH, transfers, captures or active jobs are stopped. Explicit close/cancel/disconnect is required.
- No blanket claim of memory-leak freedom or security certification. Network changes and live packet capture remain gated.
- A development preview may intentionally exclude planned functions; it is not a complete product release. No acceptance gate is marked PASS without evidence.

## Stage 1.11a — LAN TCP Speed Test (source only)

R10/NM-02 first slice: explicit one-shot client/server inside NetStudio, RFC1918/loopback IPv4 only, exact local bind, allowed peer IP and random one-time UUID, optional client source bind, 8/32/128 MiB, single stream, upload or download, receiver-timed Mbps, handshake duration (not RTT), progress and exact-ID cancel. One connection per listener, 60-second total server lifetime and 30-second client deadline, 64 KiB buffer; cancellation/exit drops sockets. Code is plaintext and only for trusted lab LAN; no automatic firewall rule, external endpoint, TLS, UDP, jitter/loss, multistream, duration-based measurement or independent Debian peer yet. Sender's receiver timing is peer-reported. Requires two running NetStudio instances; loopback is not physical throughput. No new dependencies. Added synthetic wire and loopback fixtures, NOT run; native Windows validation and peer interoperability pending. No build, tests, CI or live network operation performed. Speed Test navigation is partial.

## Stage 1.11b — standalone Debian Speed Test peer (source only)

Added tools/speed-peer/speed_peer.py (Python 3.9+ standard library, no new app dependency), explicit private/loopback IPv4 bind and allowed peer, port >=1024, --authorize, one-time UUID, one connection, 60 s absolute deadline and 5 s header/ACK limit, 64 KiB streaming and NST1 8/32/128 MiB upload/download receipt compatibility. No root, daemon, install, firewall changes or automatic SSH execution. Code/receipt not encrypted or authenticated; trusted lab only, no production LIS load without separate approval. Documentation docs/speed-peer.md and matching Rust/Python synthetic header fixture, Python validation/socket-pair tests authored, NOT run. Debian 11–13 and Windows interoperability, timing accuracy and cancellation require authorized acceptance. No build, tests, CI or live network operations.

## Stage 1.17a — source preflight: scanner registration and diagnostic export

Source review of 5cdd63a. Scanner now spawns its owning worker before the first await after registration; initial save failure marks the exact job failed, and a dropped initial acknowledgement cancels before probes and finalizes via existing worker. No guarantee against a reply lost after acknowledgement or process kill. Diagnostic export reconstructs allowlisted typed records, omits malformed/foreign/truncated rows, reports exportOmittedRecords/exportReadFailed, bounds input and output; refuse link/reparse metadata on log path and ancestors, best-effort only (no protection against concurrent path replacement/hardlinks). Raw report files are not a safe substitute for reviewed export. Fixed build-channel string match in const context by runtime match; build.rs observes channel changes. Existing logging retained, no automatic upload. Synthetic redaction fixture added, NOT run. Updated consolidated acceptance scope; reviewed lockfiles and pinned toolchain still absent, rustfmt/clippy/compile/runtime gates outstanding. No build, test, CI, network probe or merge. This is a focused source review, not comprehensive acceptance.

## Stage 1.17b — control-build authorization and focused IPC review

Owner authorizes one control build with internal diagnostics preserved. Source comparison of Tauri registered command names and diagnostic allowlist on e1175e4: 102 registered; 0 missing non-diagnostic names; 0 stale allowlist names. This is a narrow source comparison, not a full TS AST or DTO/runtime check. WHOIS error cleared on target edit; diagnostic export invalidates old report during regeneration and disables download/copy while busy. No main merge or live changes. Missing committed Cargo.lock, pnpm-lock.yaml and exact toolchain pins remain blockers for the locked installer. One-shot candidate validation branch may run dependency resolution and compile/test with candidate locks; installer publication requires reviewed locks and existing locked gates. No claim of passed checks before CI results.
