# Roadmap

Current delivery: Windows 11 x64 desktop only ([ADR 0008](decisions/0008-windows-first.md)). Linux desktop delivery deferred; Debian remote-server functionality remains planned. Historical dual-platform CI evidence remains valid for the commits tested.

| Stage | Scope | Status |
|---|---|---|
| E0 | Foundation, desktop, persistence, jobs, capabilities, CI | in_progress |
| E1 | IP calculator and TCP connect first slice; Ping, local diagnostics, DNS, RDAP and trace source added | in_progress |
| E2 | SSH/SFTP and remote files | in_progress (unbuilt) |
| E3 | Discovery, network adaptation, firewall and rollback | planned |
| E4 | Native capture and import | planned |
| E5 | Advanced tools, monitoring, basic API/protocols | planned |
| E6 | Protocol/API Pro | planned |
| E7 | Database and offline release | planned |

Gate: no E2 before verified E0/E1 first slice. Source: ../NetStudio_CODEX_SPEC.md §14–15. Source code committed; no native acceptance yet. Pending: lockfiles, formatting, CI, native smoke, workspace CRUD, richer job events/capabilities, IP split/overlap, broader E1.

UI-01: reference-inspired multi-panel workspace shell added in E0/E1; layout navigation/persistence tests authored, native visual acceptance pending. See ui-shell.md.

E1 Ping: single authorized IP, finite or continuous, bounded samples, native adapter and statistics; CI/native smoke pending. No new interface or firewall functionality.

SD-01 slice: local interface, TCP/UDP connection, main route and neighbor inventory, on-demand refresh, search, TCP listener filter and paging. Native smoke and parser tests added; verification pending. DHCP, per-interface Linux DNS, firewall, remote diagnostics and export/diff remain pending.

ND-01/ND-02 slice: explicit DNS A/AAAA/PTR and CIDR comparison/membership/split source added. WHOIS/RDAP and traceroute remain planned. New checks pending; E0/E1 gate still open.

ND-06 RDAP first slice: local special-use classification, offline cache and explicit HTTPS query via IANA bootstrap, minimized summary and 24 h TTL. Manual import and classic port-43 WHOIS are not implemented. CI and live registry acceptance pending. Traceroute remains planned.

Traceroute first slice: authorized unicast IP, native numeric output, 1–20 hops, cancellation, bounded child process. CI development binaries uploaded only on successful jobs. E0/E1 acceptance remains open.

First-slice preview acceptance: see preview-acceptance.md. No E2 work started. Closed-port and active-cancellation tests added; artifact integrity manifests added; target OS acceptance remains open.

Owner Windows preview feedback: UI-02 single right tool, maximized window, hidden system utility consoles, numeric trace rendering, clearer unsupported RDAP. Retest before E2; classic WHOIS fallback remains planned.

Owner UI-03 and build pause: full tool-only workspace; history/status dashboard removed. Manual CI only until owner requests combined build. Continue E2+ source development with all verification debt explicit; no stage declared accepted.

E2 first source slice: direct SSH handshake and independent SHA256 pin, password-only authentication, one in-memory session and read-only SFTP browse/preview/filter. No PTY, saved profiles, local pane, editing or transfer yet. No build/CI run per owner.

E2 profiles: settings manager and sidebar list, create/rename/delete, optional Windows Credential Manager password, update/remove password, independent SHA256 pin before auth. SQLite v3 metadata only. No automatic connection. Endpoint identity immutable; create new profile to change host/port/user/pin. Unbuilt per owner.

E2 interactive SSH PTY source: xterm.js 5.5.0, fit addon 0.10.0, one shell per authenticated session, byte-oriented input/output, resize, Ctrl+C and close, bounded input and scrollback, shared SFTP session serialized. No local terminal, multi-session tabs, transfer/editor yet. Build paused.

E2 transfer backend: Windows drive-path browser, no reparse traversal (best effort), authorized single-file streaming, no overwrite, progress/cancel. Source only, no build.

E2 transfer UI: dual Windows/Debian file panes, directory navigation, name filters, selected file, explicit source/destination review, single upload/download, progress/speed/ETA/cancel and cleanup warning. Separate remote preview and terminal tabs retained. No build.

E2 editor backend: bounded UTF-8, LF/CRLF/BOM preservation, content+metadata version SHA256, optimistic conflict check, exclusive private backup and temporary file with read-back, preserve basic mode/owner/group or refuse, explicit replacement or no-overwrite Save As. Server rename semantics and metadata limitations require VM acceptance; unbuilt.

E2 editor UI: plain text source with line numbers, literal search and replace, bounded changed-block comparison, explicit Save As or replace with backup, unsaved draft guard on disconnect and reload, uncertain-save lock. Integrated from remote file pane and preview. Syntax highlighting, app-exit draft warning, recursive search and tail pending. Source only.

E2 read-only tools backend: bounded recursive name/content search, literal/regex, cancellation/progress, UTF-8 content, explicit root; incremental SFTP log reads with offset/content-anchor rotation detection and bounded Rust regex filtering. No shell execution; source only.

E2 search/log UI: explicit scoped name/content search, plain/regex/case, progress/cancel/partial results, content hits open editor. Log viewer with manual start/restart/pause/resume, bounded UTF-8 streaming decode and display, Rust text/regex filter, auto-scroll and visible rotation/skip counters; pause reads when hidden/busy. File pane launches log viewer. Terminal polling pauses during other remote jobs. Source only.

E2 remote file mutations: explicit mkdir (0700), no-overwrite rename/move, permanent single-file or empty-directory deletion with exact path typed confirmation, expected source type/size/mtime and parent checks. Source only.

E2 mutation UI and sequential transfer queue: remote file/directory create, move/rename/delete review, exact delete path, refresh after response; up to 32 confirmed upload/download plans in memory, sequential execution, stop on failure/cancel/cleanup warning, no automatic retry. Local mutation and same-server copy still pending. No build.

E2 local Windows file operations (mkdir, no-overwrite move, single regular file/empty directory delete) and Debian-to-Debian regular file copy via bounded SFTP streaming through client memory, no local disk staging, SHA256 temporary read-back, cancellation. No build.

E2 UI local Windows actions and same-server SFTP copy integrated into dual-pane manager and 32-item transfer queue. Local mutation uses listing metadata and explicit confirmation; remote copy shows source/destination and SHA256 verification notice. No build.

E3 first source slice: read-only physical/virtual adapter inventory, IPv4/IPv6 addresses, DHCP, DNS, routes and cached neighbors; manual private IPv4 target/prefix and bounded unobserved candidate planning, protects DHCP/default routes/other interface overlaps. No probe or network mutation. Apply/rollback deferred. No build.

E3 UI: Network Auto-Adapt sidebar tool with manual read, physical adapter selection, addresses/DHCP/DNS/routes/neighbor cache, filter/paging, explicit device IP/prefix and fresh read-only plan with candidate list and warnings. No active scan or Apply. No build.

E3 discovery backend: authorized canonical private IPv4 /24–/30 within selected existing on-link source subnet, fresh preflight, ambiguous route rejection, known addresses/cache evidence, sequential native SendARP with 250ms pacing, progress/cancel/partial time budget. No address changes; not a free-IP guarantee.

E3 active discovery UI: configured IPv4 source, explicit CIDR/one-candidate mode, scope consent, polling/progress/cancel, MAC/cache/known/negative evidence and OS code, choose observed IP as planner target. No active off-subnet probing or IP apply. No build.

E3 preparation: SQLite v4 stores one explicitly reviewed, unexecuted network proposal with fresh inventory, stable Windows adapter GUID, exact candidate, SHA256 stable configuration fingerprint and 5-minute review expiry. Recheck candidate, identity, DHCP/routes and config before next step. Apply remains unavailable; not a recovery journal or watchdog.

E3 preparation UI: choose exact extra IP, consent to storing baseline, replace/discard proposal explicitly, restore saved proposal after app restart and recheck current configuration, show old addresses/DHCP/DNS/routes and GUID. No apply/watchdog.

E3 transaction model: pure state machine for future helper, no apply IPC. Requires watchdog arm before apply, successful verification, separate confirmation/commit acknowledgment, rollback on deadline/UI loss and explicit recovery failure. Independent runtime remains pending.

E3 separate helper prototype: netstudio-net-helper workspace crate, simulation-only executable, fixed 90-second lease supervisor with monotonic expiry and stdin disconnect/stop cleanup. Optional native-lab Windows primitive uses finite nonpersistent IP Helper address lifetime, DAD polling and identity-checked removal; not wired to executable/UI. Trusted distribution, UAC, independent live rollback and preflight remain gates.

Manual CI now includes experimental native-lab feature type-check and default simulation process tests via workspace cargo test. No execution until owner requests build.

E3 Firewall first source slice: read ActiveStore profiles/rules and port/address filter evidence, bounded to 1500 rules and existing process limits; typed inbound TCP/UDP allow proposal for one explicit port/profile and LocalSubnet or private IPv4 /24–/32. No apply, no rule deletion/profile toggles. Unbuilt.

E3 Firewall UI: separate sidebar tool, profile settings, active rule list, search/port/direction/action/enabled filters, pagination and rule conditions detail, one-port inbound allow proposal with restrictions and warnings. No actual mutation. No build.

Owner preview feedback addressed in source: terminal ANSI color/CSP and fit, MC F-key toolbar, compact SFTP rows/full-width browsing, independent SSH tabs with connection-scoped IPC and jobs, always-visible connection settings. CI manual only, no build.

Owner SSH terminal follow-up: raw binary mouse input, explicit clipboard controls/shortcuts with session guard, and adaptive polling added. Same-session SFTP serialization, authentication by SSH key, persistent terminal settings and native acceptance remain open. No build/CI.

E2 transport concurrency follow-up: per-logical-tab dedicated authenticated SSH transport for PTY, separate lock from SFTP; terminal tab accessible while file job runs, no frontend pause for file jobs. Atomic connection publication after two independently pinned auths, disconnect both, no retained reconnect credential. Native verification remains pending; no build. File operations remain serialized on their own SFTP transport.

E2 SSH private-key authentication first slice: manual or saved endpoint login via explicit user-selected local OpenSSH/PEM key and optional passphrase, two independently pinned transports, no persistence or fallback, fixed errors and authored tests. Key algorithm/format compatibility unverified. PPK, SSH agent, key creation and persistent key settings deferred. No build/CI.

E2 recursive directory transfer source: all three existing transfer directions, bounded read-only manifest, new destination tree only, empty directories, aggregate progress and file count, explicit recursive queue plans, partial folder retained on failure/cancel, stop on uncertain cleanup. No merge, resume, original metadata preservation or recursive deletion. Native acceptance pending; no build/CI.

E2 manual download resume first source slice: opt-in local partial retention and name-based recovery across restart; exact identity/metadata binding and byte-for-byte verification, fresh staging, no overwrite, explicit resume only. Single-file Debian→Windows, no queue resume. Upload/directory resume, persistent job index/automatic discovery and efficient remote checksum optimization deferred. No build/CI.

E2 editor source follow-up: CodeMirror-based local syntax editor, auto/manual language selection including PostgreSQL and basic HL7 v2, line navigation, cursor status, active line and undo/redo; existing literal replace, bounded diff and safe-save workflow retained. Uniform CR-only file round trip added for HL7, mixed and binary/MLLP rejected. Dependency resolution and native acceptance pending. No build/CI.

E2 terminal settings source follow-up: global local SQLite preferences, four palettes, three fonts and size limits, cursor, scrollback, scroll-on-input, F-key toolbar, safe optional selection copy, maximize/restore and bounded live refit. No arbitrary key remapping, per-profile settings or automatic paste. Native acceptance pending; no build/CI.

E2 monitoring source follow-up: read-only Debian resource snapshot on existing SFTP transport via fixed bounded exec; per-session visible Monitor tab, explicit optional refresh, CPU deltas/RAM/Swap/load/uptime/OS/kernel, disk usage, interfaces, ports, top processes. Lists bounded/best-effort, no process argument retrieval, no persistence or agent. Next administration slice: systemd service inventory and separately confirmed lifecycle actions; native acceptance remains pending. No build/CI.

E2 systemd service management source: searchable loaded/installed inventory, read-only status/boot state and last 100 journal entries; explicitly confirmed start/stop/restart, canonical service and state validation, bounded nonblocking job submission with uncertain outcome. No enable/disable, sudo or arbitrary commands. Owner explicitly requests Windows preview build on 2026-12-02 after implementation; native acceptance pending.

2026-12-03 owner feedback source slice: simplify routine operation consent, unify scanning and diagnostics navigation, add private subnet ping discovery and larger bounded TCP scan, improve SFTP browsing/inline mkdir/clipboard, move profile management into Remote Manager and persist authentication choice, Russian firewall proposal-first layout, tool descriptions, partial inventory resilience. No native firewall mutation, network auto-configuration, verified free-IP guarantee or full 65535-port single-run scan. Await owner authorization before any build; native acceptance pending.

2026-12-03 scanner follow-up: full single-IP TCP range and aggregate 65535 endpoint cap, 32 concurrent TCP connections, global state counters, server-side pagination (100 rows) and presets. Full results are still bounded in Rust memory and persisted internally; no unlimited multi-host full scan, UDP scan or verified free-IP detection. Native acceptance pending. No build/CI.

Local discovery source follow-up: extend existing on-link ARP discovery with ICMP fallback, evidence counts/filters, automatic suggested CIDR, individual candidate recheck and link from Ping subnet scanner. No claim of free address or live adapter mutation; serial 120 s soft budget and preflight limitations remain. Native verification pending. Next: validate independent rollback and privileged helper integration before any network mutation.

Temporary IP readiness slice: read-only baseline comparison, trial prerequisites and UI status, typed uncertain native create outcomes and finite lifetime readback checks. Apply remains unavailable; independent trusted helper, elevated IPC, source-bound connectivity verification and crash/expiry acceptance are outstanding. No build/CI.

Firewall follow-up: port-specific related policy evidence and UI, pure owned-rule lifecycle guard with synthetic fixtures. Real create/enable/disable/delete, trusted elevated helper and ownership receipts remain outstanding; no global profile disabling. Apply unavailable. No build/CI. Next independent source slice may start read-only Pktmon capability/inventory.

E4 initial Pktmon inventory source connected: explicit read-only check of executable/help/status/filters/components/counters with bounded time/output and partial failure handling; shared Packet Analyzer/Pktmon panel. Capture and ETL→PCAPNG disabled. Next independent slice: offline bounded PCAP/PCAPNG parser with synthetic fixtures, then capture configuration/ownership/elevated lifecycle in isolated VM. No build/CI.

E4 offline analyzer first source slice: bounded PCAP/PCAPNG read, basic Ethernet/raw IP/transport/ARP headers, table, literal filter, hex/ASCII preview. No full payload inspector, checksums, reassembly or live capture. Next: expand capture configuration/ownership safety model and ETL conversion plan; verify parser and Windows integration in next authorized build. PCAPNG reference: https://datatracker.ietf.org/doc/html/draft-ietf-opsawg-pcapng-06. No build/CI.

E4 capture preparation source: typed parameters and preview-only CLI plan plus pure fail-closed ownership/deadline lifecycle. Actual start/stop disabled until native trusted helper, global ownership proof, independent watchdog and owned filter/file receipts. Next independent slice: offline ETL→PCAPNG conversion in private staging with fixed command, explicit input, bounded output/time and no overwrite; then native lifecycle in isolated VM. No build/CI.

E4 offline ETL conversion source connected to Packet Analyzer: fixed native command, explicit file, optional drop/component selection, bounded staged input/output/time, auto-open parsed PCAPNG and cleanup warning. Standalone export, large-file streaming and native verification deferred. Actual capture start/stop remains blocked by independent trusted helper/ownership/watchdog. Next independent source slice: TCP flow grouping and bounded reconstruction with sequence gaps and retransmission handling, then HL7/ASTM framing. No build/CI.

E4 TCP stream reconstruction source: bounded best-effort direction-specific byte ranges with sequence gaps/conflicts, duplicate evidence, tuple/interface grouping, fresh SYN epoch split and packet-to-stream UI. Native capture lifecycle still blocked; next independent slice: HL7 MLLP/ASTM framing over contiguous observed ranges only, then larger-file/paged backend, trusted helper and native capture acceptance. No build/CI.

E4 specialized offline lab framing source connected: selected-stream HL7 MLLP segment/field inspection, ASTM frame checksum/preview and control candidates, opposite-direction HL7 ACK ID candidates, strict range/budget limits. Next independent slice: ASTM multi-frame record assembly and sequencing diagnostics with explicit uncertainty, richer HL7 message summaries and optional encoding; larger capture paging and trusted native capture lifecycle remain outstanding. No build/CI.

2026-12-03 owner requested standalone FTP Client. First source slice implemented with independent sidebar tool, plain passive FTP login/browsing/limited download and unique-name upload, cancellation and separate session. Remote Manager remains SSH/SFTP. Pending native verification, FTPS, convenient local browser, larger streaming transfers and optional saved profiles; original file name upload requires a verified server-side no-replace approach. No build/CI.

FTP owner follow-up: standalone sidebar tool now has local Site Manager and optional Windows vault password, list/create/update/delete and explicit saved connection. Native verification, FTPS, DNS hostname support, larger streaming, local file browser, default remote/local directories and verified original-name no-overwrite upload remain pending. No build/CI.

FTP standalone dual-pane source implemented: Windows/FTP directory browser and filters, selected-file transfer, internal drag-to-select and explicit transfer buttons, safe local destination proposal, local source size/time checks. Next: transfer queue and progress with bounded streaming, then FTPS and hostname support; file-size cap 8 MiB and server-generated STOU names remain for now. Native verification outstanding; no build/CI.

FTP streaming and volatile transfer queue source implemented: 1 GiB/file selected-path streaming, 64 KiB chunks, explicit sequential queue, progress/average speed/ETA and cancellation. Remaining: native verification, FTPS, hostname support, safe named upload and resume, recursive directories, richer file operations. No build/CI.

FTP/FTPS and navigation hint source slice completed: explicit/implicit modes, verified TLS for control/data, ASCII FQDN support, profile mode migration, descriptive RU/EN native hover hints across workspace tools. Native acceptance/dependency resolution pending. Next: safe remote file operations, initial local/remote directories per profile, then verified resume and recursive transfers. Custom CA trust and FTPS session-resumption compatibility require further design/verification. No build/CI.

FTP remote file operations and initial directories source added: guarded MKD, RNFR/RNTO, DELE and empty RMD, optional per-site initial folders. Native acceptance pending. Next independent slice: manual verified download resume, then recursive folder transfers. FTP rename no-replace race and server-specific behavior remain explicit limitations. No build/CI.

Audit stabilization slice 1 implemented: finite status polling for TCP/Ping/Trace/subnet, bounded internal scan retention, editable SSH auth preference and search. Code only, verification pending. Next stabilization slices: scanner global incremental counts and resource budgets, file manager race/error recovery, ARP bounded parallelism with source validation, capture paging/streaming, dependency lock reconciliation and authorized Windows acceptance. Do not enable privileged writes until isolated native rollback acceptance.

Audit stabilization slice 2 source: TCP mode/timeout/launch pacing, incremental counters and open-port indexing, throughput/ETA, four-worker bounded local discovery and recurring scope validation with partial coverage. No measured performance claim or native verification. Next stabilization focus: SFTP/FTP transfer and file-manager consistency/recovery; capture memory/paging afterwards. No build/CI.

Audit stabilization slice 3 source: transfer queue collision prevention, SFTP idle polling and first-start cancellation fix, post-transfer listing refresh, exact-job retained partial shortcut and explicit verification phases, preserve staging on uncertain upload rename; FTP stop on missing/unclean progress and refresh after success. Full bandwidth-efficient resume and filesystem I/O executor optimization remain open, as does native acceptance. Next: capture paging/streaming and memory controls. No build/CI.

Audit stabilization slice 4 source: server-side capture cache, metadata-only 100-row pages, debounced filtering, on-demand packet preview and selected TCP stream, explicit cache clearing, blocking-worker semaphore ownership. Existing 8 MiB/2000 packet limit retained; incremental bounded reader/chunk import and larger-file memory/index budgets remain outstanding. No measured improvement or native verification. Next: streaming parser, then common interface/error handling and lockfile/build acceptance.

Audit stabilization slice 4b source: incremental PCAP/PCAPNG import up to 256 MiB/50k packets/200k records, chunk/session validation, bounded TCP reconstruction prefix, progress and cancellation between chunks, no new runtime dependencies. Metadata remains bounded in memory; true disk-backed index, whole-capture TCP/HL7/ASTM search, arbitrary large blocks, finalization cancellation and ETL limit expansion remain open. Next: common errors/UI and reproducible build preparation. Native acceptance pending; no CI.

Audit stabilization slice 5 source: shared error formatter, result tables, sort, copy/context copy, pager and task progress integrated across nine UI components. Not universal replacement of all specialized file/FTP/firewall tables; global sorting, resize columns and full translations remain outstanding. Next: memory/lifecycle and build reproducibility checks; no automatic CI or release.

Audit stabilization slice 6 source: active-only terminal/search polling, hidden polling backoff, explicit shell cleanup, SSH/FTP shutdown guards, first-display local directory lookup and independent local/remote listing errors, abandoned capture import timeout and exit cleanup. Existing session scrollback and queue limits unchanged; no claim of measured CPU/RAM gain or fully graceful remote shutdown. Next: reproduce dependencies and prepare verification gate; specialized UI and transfer/large capture follow-ups remain.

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
