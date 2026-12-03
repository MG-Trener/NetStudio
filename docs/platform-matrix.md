# Platform matrix

**Active milestone: Windows 11 x64 desktop only.** Debian 13 desktop column records historical source status, not supported/current acceptance; its builds and local features are deferred under [ADR 0008](decisions/0008-windows-first.md). Debian 11–13 remain remote SSH/SFTP targets.

| Capability | Windows 11 x64 | Debian 13 x64 (deferred) |
|---|---|---|
| Desktop runtime | source added / not verified | source added / not verified |
| IP calculation | source added / not verified | source added / not verified |
| TCP connect | source added / not verified | source added / not verified |
| SQLite + cancellation | source added / not verified | source added / not verified |
| ICMP Ping | PowerShell/.NET adapter; source added | iputils-ping; source added |
| Interfaces / routes / neighbors / Netstat | NetTCPIP PowerShell; source added | iproute2 ip/ss; source added |
| DNS Lookup | Resolve-DnsName; source added | dig (dnsutils); source added |
| CIDR compare/contains/split | source added | source added |
| RDAP | HTTPS/rustls + SQLite; source added | HTTPS/rustls + SQLite; source added |
| Traceroute | tracert (ICMP); source added | traceroute (UDP); source added |
| SSH/SFTP | planned | planned |
| Network changes/firewall | planned | planned |
| Capture | Pktmon file-only planned; live unproven | AF_PACKET planned |
| Offline installer | not verified | not verified |

Windows 10 compatibility is secondary/unverified; all Linux desktop targets are deferred. Debian 11 is a remote target, not a guaranteed desktop host. CI Ubuntu is not Debian 13 native acceptance. Npcap/WinPcap independence is a release gate: inspect dependency tree and run clean VM tests.

CI evidence (foundation run 46800836097): native binary compilation, Rust and frontend tests passed on Windows Server 2022 and Ubuntu 24.04; formatting failed. These runners do not prove runtime smoke on Windows 11 or Debian 13. UI-01 native visual check pending.

UI-01 CI run 46804457486: Ubuntu all checks passed; Windows Rust and frontend unit tests passed but TypeScript TS6231 prevented native build. Explicit project and copy import remediation pending verification.

Development preview checklist: preview-acceptance.md. Target Windows 11/Debian 13 runtime not tested. CI trace loopback passed on Windows Server 2022 and Ubuntu 24.04; executable upload requires all checks to pass.

Windows preview 46818963189: all CI checks passed; executable artifact 15574997241 published. Owner confirmed app launches and demonstrated TCP, trace and .com RDAP. Windows console flash and trace encoding issue observed; UI-02 and adapter corrections pending retest.

E2 source: libssh2-based SSH/SFTP read-only connection for Windows desktop to Debian remote hosts; vendored OpenSSL build and native functionality unverified (owner build pause).

Windows SSH password storage: keyring 3.6.3 windows-native; native vault use and dependency integration pending. No Linux credential storage implementation (desktop deferred).

SSH PTY xterm.js frontend and libssh2 channel source added, Windows host to Debian remote; unverified.

E2 Windows local file listing and libssh2 upload/download source added; local publish requires hard links, SFTP server must honor no-overwrite rename; native acceptance pending.

Remote text editor via libssh2 SFTP source added; Windows UI/remote Debian behavior unverified.

Remote recursive search and log polling use authenticated SFTP only; no remote grep/find/tail command, no extra permissions. Unbuilt.

Remote SFTP mutation source for Debian: mkdir, rename/move and nonrecursive delete, server permissions apply; Windows client integration pending verification.

Windows local mutations use unprivileged filesystem APIs and MoveFileExW with flags 0. Debian same-server copy via SFTP streaming through client memory; no remote shell and no local file staging. Native checks pending.

E3 read-only Windows adapter inventory via fixed hidden PowerShell NetAdapter/NetTCPIP/DNS cmdlets, bounded JSON. Linux desktop deferred. No privileges or configuration changes.

Windows IPv4 discovery uses IP Helper SendARP, no packet driver. Restricted on-link scope and explicit source; cache may be updated by OS. Native API untested.

Windows adapter GUID and persisted preparation added in source; independent elevated helper and watchdog not implemented.

Windows native lease experiment (feature native-lab): IP Helper Create/Get/DeleteUnicastIpAddressEntry, GUID→LUID, 90-second lifetime, nonpersistent. Default helper only simulation, no real change or elevation. Not compiled/tested.

Windows Firewall profiles/rules via fixed NetSecurity read-only PowerShell ActiveStore, no elevation; native verification pending. Debian firewall backend not yet implemented.

Windows WebView2 SSH PTY: binary mouse forwarding, explicit clipboard controls and adaptive polling added in source. Clipboard permission/support, Shift selection override and MC mouse reporting require Windows-to-Debian acceptance; no Linux desktop delivery change.

Windows-to-Debian SSH/SFTP: independent authenticated PTY and file transports added; server must allow two parallel TCP/SSH connections per logical tab. Native concurrency, server limits and idle behavior unverified.

Windows WebView2 to Debian SSH: user-selected key file via HTML file input and ssh2 0.9.6 vendored OpenSSL userauth_pubkey_memory; OpenSSH/PEM formats accepted for parsing. RSA/Ed25519/ECDSA and encrypted key compatibility, WebView2 file selection and IPC require native validation; no new dependency or Linux delivery change.

Windows/Debian recursive SFTP source: local Windows regular files and real directories only, remote SFTP lstat/opendir, explicit Windows drive paths, NTFS or hard-link support for download publication. Case-fold collision preflight is best effort; OS-specific name and filesystem semantics need native verification. Same-server directory copy streams via client memory. No Linux desktop change.

Windows-to-Debian manual single-file download resume: local filesystem retains UUID-suffixed partials, exact pinned endpoint and source metadata binding in SHA-256 name, fresh staging and hard-link no-overwrite publication. Requires local filesystem hard-link support and sufficient disk space for old and new partials. SFTP prefix validation re-reads prior bytes over network. Native Windows 11 and Debian 11–13 behavior unverified.

Windows 11 WebView2 remote editor: bundled CodeMirror 6 and local language packages, no CDN/network service, uses existing local style CSP policy; dark/light/system palette and contentEditable behavior require native verification. Debian UTF-8 editor supports uniform LF/CRLF/CR and BOM; no non-UTF-8 conversion or MLLP editing. No Linux desktop change.

Windows WebView2 terminal preferences use existing xterm.js, local font fallbacks, existing SQLite schema (no migration), and CSS in-window maximize. Native font rendering, palette contrast, fit/resize, clipboard permission and MC mouse behavior still require Windows-to-Debian tests. No Linux desktop change.

Debian monitor uses Linux /proc, /etc/os-release, POSIX sh and timeout/coreutils, procps, iproute2 on authorized Debian 11–13 hosts; tools may be absent or permission-limited. No package installation or remote configuration changes. Windows 11 WebView2 displays snapshots in memory; no third SSH connection or new dependency. Native verification pending.

Debian 11–13 service manager requires systemd and journalctl, coreutils timeout, existing SSH permissions; no additional agent. Root or appropriately authorized account is necessary for lifecycle operations; no sudo or password prompting. Service inventory/journal may be limited by permissions and output limits. Native verification pending.

Windows UX follow-up: new bounded private IPv4 ICMP discovery uses existing OS ping adapter; missing replies not vacancy. SFTP file previews use readonly textarea and local clipboard; MC mouse reporting still requires Shift for local selection. SQLite migration 0005 adds auth_method (existing profiles default password); existing vault identity unchanged. Prior executable is not forward-compatible with schema 5; back up local DB before migration if rollback is required. Windows adaptation inventory reads each category independently and returns incomplete snapshot when missing; planning and ARP reject incomplete data. Native re-verification pending.

TCP scanner full-range source follow-up: same Tokio TCP-connect implementation, 65535 endpoint cap with 32 concurrent sockets; page-size 100 IPC, not repeated transfer of entire result list. Native resource usage, long-run cancellation and Windows socket behavior remain unverified.

Combined local discovery reuses Windows SendARP and existing OS Ping adapter, sequentially within the existing 120 s soft job budget. ICMP is only a fallback and uses OS routing, not source-bound sockets; cached/known addresses do not get ICMP measurements. Native SendARP can wait past cancellation or deadline; no new dependencies or adapter mutations. Large/unresponsive scopes may return partial results.

Windows temporary address prototype retains a fixed 90-second OS lifetime and SkipAsSource. New read-only baseline checks and native-lab typed create outcomes are source only; no live address creation/removal, helper launch or elevation performed. Actual lifetime/DAD/route behavior and crash recovery unverified.

Windows firewall analysis remains read-only ActiveStore inventory; related-rule classification conservatively handles Any, TCP/UDP names/numbers, numeric port ranges and unknown dynamic tokens. No new dependencies or actual Windows firewall writes. Isolated helper lifecycle policy is platform-independent pure Rust.

E4 Pktmon inventory source: Windows 11 x64 only current desktop target. System32 executable, fixed CLI, six-second per-query timeout, 256 KiB accepted UTF-8 output per query (shared runner caps read at 4 MiB). Five sequential queries, partial successes retained, non-Windows unsupported. Actual permissions, Windows build syntax, codepage and component/counter JSON schema need native validation.

Offline PCAP/PCAPNG parser is platform-independent Rust with Windows-first Tauri UI, no Npcap/new dependencies. Explicit file selector uses FileReader base64 and bounded local IPC (8 MiB input), not arbitrary local paths; no network capture or elevation. Native WebView2 memory and IPC size, large real-world Pktmon output and parser interoperability pending.

Pktmon capture plan targets Windows 11 x64; CLI arguments follow Microsoft Learn pktmon-start and pktmon-filter-add. Component ID is manually entered from inventory, not a verified adapter binding. Circular ETL cap 1–64 MB and limited packet length are proposed settings, not observed native guarantees. No privileged helper or runtime capture enabled; current offline parser retains 8 MiB limit.

ETL converter uses Windows 11 system Pktmon CLI, no Npcap/new dependencies. Non-Windows explicitly unsupported. Microsoft reference https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/pktmon-etl2pcap. Default excludes dropped packets; drop-only and component restriction optional; PCAPNG loses Pktmon-specific drop/path metadata. Conversion syntax, unprivileged availability and actual ETL interoperability pending native acceptance.

TCP stream reconstruction is pure Rust, no additional dependency, platform-independent offline core with Windows-first desktop UI. Existing capture caps (8 MiB/2000 packets) retained; bounded stream output added to same capture DTO. Native WebView2 responsiveness and comparison against independent analyzer remain unverified.

HL7/ASTM offline framing is dependency-free Rust, Windows-first React display, same PCAP/PCAPNG/converted ETL input via reconstructed TCP streams. No serial hardware or network I/O; no native runtime verification yet. Protocol references: https://docs.cosyte.com/pathways/send-and-receive-mllp and https://deforay.github.io/intelis-interfacing/technical/protocols/.

FTP Client separate tool source targets Windows 11 x64, pure Tokio TCP without external FTP executable or new dependencies. IPv4/IPv6 literal endpoints, EPSV with IPv4 PASV fallback, passive port >=1024 on same peer. Local download publication reuses Windows no-replace move. Legacy non-UTF-8 MLSD and server-specific LIST/STOU interoperability not verified; plain FTP is unencrypted, use SSH/SFTP for protected transport.

FTP Site Manager source: Windows Credential Manager keyring service NetStudio.FTP.v1, credential identity SHA-256 of profile UUID/canonical IP/port/login, isolated from SSH vault entries. SQLite schema version 6 stores metadata only; no new dependencies. Save/reopen/migrate and native vault behavior pending authorized verification. Non-Windows vault operations unsupported.

FTP dual-pane UI reuses existing Windows file manager style and Windows path validation. Native file selection/upload reads from explicitly chosen local listing path, with Rust metadata validation, no new dependencies. Existing local home/drive path operations require Windows; native drag-and-drop and layout not yet verified.

FTP streaming source uses existing Tokio TCP and standard filesystem operations; Windows no-replace move publishes downloaded file after final server confirmation and size check where SIZE is available. No new dependencies. Local filesystem operations are synchronous per bounded chunk; OS-blocked I/O can delay timeout/cancellation. Native throughput/compatibility not verified.

FTPS source targets Windows 11 x64, tokio-rustls 0.26 ring/tls12 and webpki-roots 1 declared in desktop Cargo manifest (dependency resolution/lock generation not run by owner instruction; repository has no tracked root Cargo.lock). TLS 1.2/1.3 safe defaults, shared connector config for control/data resumption, explicit and implicit server interoperability including session reuse not yet verified. Public CA bundle only, no Windows enterprise CA import. DNS resolves once and pins one valid returned IP; no automatic address failover; single-label/Unicode hostnames unsupported (ASCII punycode FQDN accepted). References RFC 4217 https://datatracker.ietf.org/doc/html/rfc4217 and MS-FTPS implicit negotiation https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-ftps/429df132-928f-4802-ba5f-94c546183b89. Native tooltips use WebView title; actual timing/appearance pending Windows verification.

FTP mutations use standard FTP commands over selected FTP/FTPS transport; require MLSD and absolute PWD. Legacy raw LIST-only servers cannot mutate through this UI. SQLite migration 8 preserves existing profiles and vault identities, adds empty default directories. No new dependencies. Native server semantics and Windows local initial directory opening unverified.

Audit stabilization uses existing SQLite schema 8 and Windows vault, no new dependency. Idle status polling eliminated for four network checks; live/uncertain jobs continue reconciliation. Existing WebView2, SSH, FTP and capture memory lifecycles unchanged. Native verification pending.

Audit network optimization source only: existing Tokio TCP connect and Windows SendARP/PowerShell ICMP adapters. No new packages. Native ARP calls cannot be cancelled mid-call; drain workers, 120 s soft discovery budget, inventory reread may extend completion. ICMP still uses OS routing; no source-bound ping. TCP mode launch intervals are minimum scheduler spacing, not measured network traffic rate.

Transfer stabilization uses existing streaming 64 KiB buffers and no new dependencies or SQLite changes. SFTP phase/progress and listing reconciliation are source-only. FTPS remains protected and FTP cleartext warnings unchanged. No measured bandwidth gains, full cross-session resumable journal, FTP REST resume, or native verification.

Capture paging source uses existing Rust/Tauri/React/serde_json, no extra dependencies. One in-memory capture on desktop backend, single import/analysis semaphore (owned permit retained by blocking parse/analysis worker); no new disk staging for PCAP/PCAPNG. ETL existing temporary conversion files and native converter limits unchanged. Actual memory usage and responsiveness not measured.

PCAP/PCAPNG incremental reader is pure Rust, uses existing base64 IPC and File.slice; at most 256 KiB input slices and 1 MiB individual record/block. Bounded metadata retained in RAM (not constant memory); no new runtime dependency. serde_json added as core dev dependency using existing workspace version. ETL converter unchanged. Actual Windows performance and RAM high-water marks remain unmeasured.

Shared UI controls use React, native HTML progress/table/buttons and existing WebView clipboard API. No new dependency, migration or OS permissions. Clipboard success/failure and context positioning need actual Windows WebView2 testing; sorting is per displayed page, not global backend sorting.

Audit resource lifecycle slice: no new dependencies, schema changes or OS operations beyond existing SSH close, FTP cancellation and local memory release. Windows WebView terminal background timers are event-woken and slowed while hidden; actual CPU/RAM measurements and shutdown behavior remain unverified. OS process exit ultimately closes local sockets; does not guarantee remote command termination or file cleanup.

## Audit stabilization 1.8a — dependency reproducibility gate (source only)

Manual Windows CI separates candidate lock resolution (no compilation, no install scripts) from locked preview. The latter requires committed Cargo.lock, pnpm-lock.yaml and exact Rust and Node versions, uses frozen pnpm and locked Cargo validation/tests/lint, verifies lockfiles are unchanged after native build, and records toolchain versions and lock hashes in BUILD.txt. No preview artifact on failed checks. Earlier successful run 46950152305 at 78eb029 supplied artifact 15646691296; its Cargo.lock predates direct tokio-rustls and webpki-roots dependencies and must not be committed as current. Candidate review/pinning still pending; byte-for-byte executable reproducibility is not established. No build, workflow dispatch, tests, or network mutation performed. Next authorized steps: resolve current candidate locks, review versions/provenance/licenses, commit exact locks/toolchains, then locked-preview and IPC/SQLite migration acceptance.

## Audit stabilization 1.9a — IPC registry and SQLite migration guards

Added a source-level IPC registry/diagnostic allowlist checker using the existing TypeScript compiler AST. It recognizes literal and conditional command names, reports unknown commands or unreviewed dynamic calls outside the central wrapper, and is included in the future locked-preview gate. It does not validate all payload fields/serde DTOs or execute native IPC. SQLite startup now reserves the writer lock before reading migration version, rejects unsupported schema versions before migration, applies the ordered migration list transactionally, and retains the existing recovery logic. Synthetic Rust fixtures cover upgrades from every version 0–8, preservation of SSH/FTP metadata/defaults and appearance settings, repeat initialization, future-schema refusal, and rollback of partial migration 8. Authored only, not executed. No schema version change, build, tests, CI, or live network operation. Next: audit request/response payload shapes, cancellation/error paths and native acceptance; verify the checker and fixtures during the next owner-authorized validation.

## Audit stabilization 1.9b — scoped FTP cancellation and wire fixtures

FTP commands now require a frontend-generated operation UUID (including saved-site connections), separate from transfer progress IDs. Cancellation returns whether that exact active operation was found; stale IDs cannot cancel a successor. Frontend retries a not-yet-registered cancellation only while its exact IPC request remains outstanding, with 250 ms pacing, and clears its active operation on command settlement before local refresh. Existing shutdown, timeout and uncertain transfer handling remain. Synthetic Rust fixtures cover stale/current/missing IDs, stale guard cleanup, invalid UUIDs and FTP/SSH camelCase payload acceptance and rejection of unknown fields. Authored, NOT run. Next authorized checks: rapid cancel-before-register, during saved-profile lookup, FTP/FTPS transfer and disconnect, between queue items, failed cancellation IPC/retry and late replies; verify TS/Rust compile, tests and all other DTOs. No build, CI, tests or live network operations executed.

## Audit stabilization 1.9c — SSH search reconciliation and terminal cleanup

Remote Search now polls the authoritative per-connection backend slot after both successful and failed start replies. A lost start response no longer unlocks other file operations prematurely; successful null/terminal snapshots or explicit disconnected errors release the search gate. Transient IPC failures keep the operation marked as recovering with paced polling. No automatic restart or mutation replay. Abandoned terminal closes retry only explicit busy for the original shell ID, up to ten attempts, and never retry uncertain errors. A disconnected exchange releases local shell state; stale open completions cannot reset another terminal's opening gate. Added synthetic TypeScript recovery fixtures, NOT run. Next authorized checks: lost start reply, terminal/null/replaced snapshots, cancellation while recovering, transient/permanent IPC failure, reconnect and multi-tab isolation, busy close and uncertain close, MC input/clipboard, repeated mount/unmount. Permanent IPC outage still requires recovery of the application connection; no unbounded replay or forced unlock. No build, tests, CI or live connections executed.

## Audit stabilization 1.10a — consolidated readiness and navigation

See [current preview readiness](preview-readiness-1.10.md) for the current R01–R15 source scope, explicit gaps and ordered acceptance gates. Historical tables above are not current implementation guarantees. Navigation now marks planned tools and partially implemented tools (adaptation, firewall, packet/Pktmon, WHOIS/RDAP), canonicalizes aliases centrally, and highlights the Pktmon quick launch when its canonical packet workspace is active. Synthetic layout fixtures added, NOT run. No compile, CI, tests, live probes or mutations. Remaining blockers include current locks, authorized Windows verification, and original capabilities not yet implemented (actual IP/firewall changes, live capture and Speed Test). No merge to main.

## Stage 1.11a — LAN TCP Speed Test (source only)

R10/NM-02 first slice: explicit one-shot client/server inside NetStudio, RFC1918/loopback IPv4 only, exact local bind, allowed peer IP and random one-time UUID, optional client source bind, 8/32/128 MiB, single stream, upload or download, receiver-timed Mbps, handshake duration (not RTT), progress and exact-ID cancel. One connection per listener, 60-second total server lifetime and 30-second client deadline, 64 KiB buffer; cancellation/exit drops sockets. Code is plaintext and only for trusted lab LAN; no automatic firewall rule, external endpoint, TLS, UDP, jitter/loss, multistream, duration-based measurement or independent Debian peer yet. Sender's receiver timing is peer-reported. Requires two running NetStudio instances; loopback is not physical throughput. No new dependencies. Added synthetic wire and loopback fixtures, NOT run; native Windows validation and peer interoperability pending. No build, tests, CI or live network operation performed. Speed Test navigation is partial.

## Stage 1.11b — standalone Debian Speed Test peer (source only)

Added tools/speed-peer/speed_peer.py (Python 3.9+ standard library, no new app dependency), explicit private/loopback IPv4 bind and allowed peer, port >=1024, --authorize, one-time UUID, one connection, 60 s absolute deadline and 5 s header/ACK limit, 64 KiB streaming and NST1 8/32/128 MiB upload/download receipt compatibility. No root, daemon, install, firewall changes or automatic SSH execution. Code/receipt not encrypted or authenticated; trusted lab only, no production LIS load without separate approval. Documentation docs/speed-peer.md and matching Rust/Python synthetic header fixture, Python validation/socket-pair tests authored, NOT run. Debian 11–13 and Windows interoperability, timing accuracy and cancellation require authorized acceptance. No build, tests, CI or live network operations.

## Stage 1.11c — TCP pacing and measured graph (source only)

Local sender defaults to 100 Mbps application pacing; explicit 50/100/250/500 Mbps or unlimited, 64 KiB chunk delay before each write, no catch-up. Actual throughput can be lower due to scheduling/socket delays; not a hard wire-rate cap. Upload controlled by client, download by server (Debian --rate-mbps); unchanged NST1 wire, no remote cap negotiation or automatic retry. Receiver-time final Mbps unchanged. Rust records initial and approximately 200 ms cumulative samples, max 320; UI graph derives local adjacent interval rates from monotonic microseconds, labels send buffering versus receive; no fabricated zero samples on stalled reads. Existing absolute deadlines remain; slow tests can time out including 128 MiB with conservative pacing. Synthetic Rust/Python pacing and TS sample fixtures authored, NOT run. No build, CI, tests, probes or network changes. UDP, loss/jitter, combined bidirectional runs and native acceptance remain pending.

## Stage 1.12a — Firewall transaction guard (source only)

Separate helper library now models trusted durable intent before compare-and-apply, exact post-readback before ownership commit, and pending-state refusal after uncertain outcomes. Read-only recovery classifies observed before/after/unknown without granting ownership or clearing pending records. Pure interfaces and in-memory fixtures only: no durable privileged journal, interprocess lock, native compare-and-apply implementation, UAC, IPC or live Windows rule mutation. Ownership evidence must not come from UI, name prefix or ordinary inventory. Read-only planner additionally treats unknown local/inbound rule permissions and duplicate profiles as blockers. Synthetic lifecycle, foreign rule, changed rule, intent failure, lost reply, failed commit and readback mismatch fixtures authored, NOT run. Actual Windows mutation remains unavailable until trusted helper installation, durable storage, native full-condition readback, explicit authorization and disposable VM acceptance. No build, tests, CI, network or firewall changes. No global firewall disable path. Speed Test UDP/extensions deferred in favor of audit priorities.

## Stage 1.12b — targeted native Windows rule inspection (source only)

Added experimental read-only PersistentStore inspection by exact NetStudio UUID name. Fixed NetSecurity commands collect rule and associated port/address/application/service/interface/interface-type/security filters, reject missing or ambiguous filter objects, provider errors and malformed response; no wildcard or caller command interpolation. Existing bounded subprocess runner (20 seconds / 4 MiB) reused. Successful empty store query means no matching returned rule; candidate is NOT ownership, effective-policy proof or complete native compare-and-apply evidence. Missing properties can be empty, provider mappings and privileged environment hardening require Windows VM verification. No IPC exposure, no elevation, no native mutation command, no trusted durable journal yet. Synthetic ID and malformed-response fixtures authored, NOT run. Native Windows inspection not executed. References: Microsoft Learn Get-NetFirewallRule, Get-NetFirewallSecurityFilter and associated NetSecurity filters. No build, tests, CI or live policy changes. Apply remains disabled until protected helper, journal, exact full-condition readback and VM acceptance.

## Stage 1.12c — persistent firewall operation journal (source only)

Added isolated SQLite journal to net-helper, using existing rusqlite version 0.32.1 with bundled SQLite. Explicit create-new provisioning and open-existing only, separate application ID/schema version, rollback journal DELETE and synchronous FULL, transactional record replacement, bounded 1024 records / 4096 bytes each, strict UUID/spec/pending-transition validation and bounded recovery listing. Refuse absent, corrupt, malformed or future-version database; no automatic recreation. Pending intent survives reopen and prevents replay through existing transaction guard; evidence does not grant ownership. Synthetic persistence/reopen, malformed/future schema, invalid identity/transition and uncertain-write fixtures authored, NOT run. This is storage logic, NOT yet a protected production journal: Windows installer ACLs, reparse/file identity checks, privileged service identity, authenticated authorization, interprocess transaction lock covering OS write, native readback and mutation adapter remain blockers. SQLite transaction serializes database writes only, not the full OS operation. No IPC or helper executable integration, no UAC or actual firewall change. New direct helper dependency requires candidate lock review; no new SQLite version. No build, tests, CI or live operations.

## Stage 1.12d — bounded helper request and exclusive transaction lock (source only)

Added typed v1 firewall envelope (4096-byte EOF-delimited JSON, UUID correlation, narrow create fields and ID-only existing rule operations, no command/path/ownership/elevation claims). Separate executable --firewall-validate mode returns validation_only / applied=false, waits at most 5 s for input, never opens journal or calls OS backend. Existing --simulate retained; live apply remains refused. Added LockedJournal using std File::try_lock (Rust >=1.89, check eventual pinned toolchain), existing firewall.lock in an already verified directory, fixed firewall.sqlite, lock held across complete transaction, no auto-create/unlink or blocking retry. This is OS lock logic, not verified Windows ACL/file identity protection or authenticated IPC; all helper callers must use same trusted directory and lock. Synthetic malformed requests, process validation and independent-handle contention fixtures authored, NOT run. No UAC invocation or privileged mutation. Microsoft guidance: https://learn.microsoft.com/en-us/windows/win32/secbp/running-with-administrator-privileges/ ; future installer must protect binaries and data (including SQLite sidecars), verify identity, authenticate local channel and bind explicit elevated consent to exact operation. No launch from mutable development directories. Native compare-and-apply, ACL/reparse checks, installed UAC path and Windows VM acceptance still blocked. No builds, tests, CI or live operations.

## Stage 1.12e — native NetSecurity operation preview (source only)

Added helper-side typed Windows operation preview for Create/Enable/Disable/Delete. Strict known-field candidate comparison against owned receipt, refuse pending/missing/foreign/changed/unknown fields and no-op, fixed PersistentStore/UUID, parameter values separated from fixed module-qualified PowerShell text. All four scripts unconditionally use -WhatIf; no runner, no IPC/elevation, no actual mutation. This is not an implementation of Backend::compare_and_apply: candidate defaults and normalization (including package, IPsec, dynamic target) are unverified and may conservatively refuse actual rules. Windows provider has no guaranteed atomic compare-and-apply against external administrators. New direct workspace dependency netstudio-platform (existing crate; review lockfile). Synthetic preview and mismatch fixtures authored, NOT run. References: https://learn.microsoft.com/en-us/powershell/module/netsecurity/new-netfirewallrule ; https://learn.microsoft.com/en-us/powershell/module/netsecurity/set-netfirewallrule ; https://learn.microsoft.com/en-us/powershell/module/netsecurity/remove-netfirewallrule . Remaining: protected installer/ACL, authenticated elevated consent/channel, exhaustive native readback and independent preflight, trusted real mutation adapter, disposable VM acceptance. No build, tests, CI or live operation; desktop Apply still unavailable. Carry these blockers into combined acceptance instead of claiming Firewall complete.

## Stage 1.13a — shared independent temporary-IP preflight (source only)

Added shared conservative IPv4 /24–/30 lease check in platform and independent helper fresh-inventory entry point (not wired to CLI/IPC/native mutation). Desktop saved-proposal review uses the same blockers with RU/EN labels, preserving apply_available=false and watchdog_available=false. Require unique nonnil physical adapter GUID/index, link Up, DHCP disabled, complete parseable inventory; reject candidate known in any local address/neighbor/gateway/DNS, local target, IPv4/IPv6 default route on selected adapter, and overlapping non-default route/address on any interface including the selected interface. Conservative unknown/malformed evidence refuses; no vacancy proof, no automatic mask guessing, no change to adapters, DNS, DHCP or routes. Existing 90-second native lease primitive remains isolated. Synthetic clean/overlap/duplicate/DHCP/incomplete/observed-candidate fixtures authored, NOT run. Added uuid workspace dependency to platform (existing version, lockfile review needed). Future trusted installation/UAC, exact authorized request, protected helper lock, fresh native identity/DAD/route checks, source-bound connectivity and independent expiry/rollback VM evidence remain required. No builds, tests, CI or live network operations.

## Stage 1.13b — temporary IP watchdog lifecycle (source only)

Added isolated helper watchdog wrapping existing cleanup supervisor: immutable 90 s lease, DAD wait 10 s, connectivity verification 15 s (bounded by lease), fresh monotonic observations max age <5 s, explicit adapter/baseline, source-bound route, selected target and optional critical SSH evidence. DAD duplicate/invalid, configuration/route/target/SSH failure, lost client, cancellation, expired lease, stale evidence or clock regression leads to one cleanup attempt; terminal outcome distinguishes Removed/Absent/IdentityChanged/Unknown, no automatic retry or permanent commit. Native receipt adds explicit tentative/preferred/duplicate/invalid DAD mapping; existing identity and finite lifetime checks retained. No actual route/target/SSH probe producer, UI countdown integration, elevated channel, persistent lease receipt or crash recovery implemented; helper library is not connected to native creation. Abrupt process loss cannot execute Drop, so native expiry and full baseline restoration require disposable VM evidence; never claim guaranteed rollback. Synthetic clock/phase/expiry/conflict/disconnect/SSH/stale-evidence fixtures authored, NOT run. No builds, tests, CI or live network changes.

## Stage 1.13c — temporary-IP expected delta and source-bound connectivity (source only)

Added read-only during-lease inventory comparison: exact original adapter identity/settings/status, DHCP/DNS/address states/routes and metrics; allow only one expected temporary alias on chosen index plus bounded on-link subnet, host and broadcast route additions. Missing/duplicate/unexpected rows refuse; no claim of Windows native normalization correctness. After-lease comparison reports pass/fail/unknown and candidate absence without deleting or repairing anything. Added isolated cancellable source-bound single TCP connection primitive (exact private target/port, 2 s deadline, no payload or retry; connection refused not success). It is not invoked by CLI/UI/watchdog and does not establish native egress route, SSH identity or service health. Watchdog rejects observations timestamped before start. Synthetic comparison and result fixtures authored, NOT run; no probes, builds, CI, tests or network changes. New helper direct Tokio/Tokio-util workspace dependencies require lock review. Native source-route evidence, independently timed observation producer, protected persistent lease identity, UAC/authenticated channel, actual crash/expiry/rollback verification and UI integration remain blockers. No automatic cleanup based on user-controlled baseline. Carry outstanding gates into acceptance before real Apply.

## Stage 1.14a — Pktmon owned session lifecycle (source only)

Added isolated helper session model over existing validated capture plan. Unique helper-generated UUID/filter/ETL basename, strict preflight (exclusive lock, verified idle/empty filters/component/private output, watchdog and durable intent), separate add-filter/readback/start/readback/stop/readback/remove-filter/readback stages. Immutable duration includes setup, each in-flight action bounded by 6 s; client loss, deadline or clock regression never authorizes blind global stop or filter removal. Foreign/unknown evidence or late/uncertain reply transitions to recovery required; no automatic replay. Pure model, not native Pktmon invocation, no durable capture journal or native session identity proof yet. Pktmon's global session may outlive a killed helper; no guarantee of independent stop after crash. Actual Windows CLI/version/locale and exact ownership evidence, protected output directory/ACL, independent watchdog, journal and VM acceptance remain blockers; live ETW streaming separate from ETL MVP. Synthetic lifecycle/refusal/deadline fixtures authored, NOT run. No builds, CI, tests or live capture.
