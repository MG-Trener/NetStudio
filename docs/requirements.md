# Requirements traceability

Statuses: planned / in_progress / implemented / verified / blocked. Partial implementation does not imply completion.

| ID | Requirement | Status | Evidence / gap |
|---|---|---|---|
| R01 | Terminal / ping | in_progress | ICMP Ping source added; continuous mode, cancellation, stats; terminal and native verification pending |
| R02 | Debian file manager | in_progress | Read-only SFTP listing and bounded text preview source added; dual-pane/edit/search/transfer pending |
| R03 | Network adaptation | planned | — |
| R04 | File transfer | in_progress | Single-file upload/download source added, bounded streaming, cancel/progress, no-overwrite; native acceptance, resume and queue pending |
| R05 | Port scan / firewall | in_progress | TCP connect source and tests added; firewall planned |
| R06 | SSH | in_progress | SHA256 pin and password authentication source added; PTY, key/agent, saved profiles and acceptance pending |
| R07 | SFTP | in_progress | Directory and file preview source added; operations/transfer pending |
| R08 | IP calculator | in_progress | IPv4/IPv6 calculation plus split/contains/overlap source and bounded invariant tests; new checks pending |
| R09 | WHOIS/RDAP | in_progress | RDAP, local cache, TTL and opt-in source added; live integration, manual import and classic WHOIS pending |
| R10 | Speed test | planned | — |
| R11 | Netstat | in_progress | Read-only native TCP/UDP inventory, PID/process when available, filter and paging; CI pending |
| R12 | Native capture | planned | — |
| R13 | Stack | in_progress | Rust/Tauri/React/Tokio/SQLite code added; dependency locks and native verification pending |
| R14 | Offline / Windows / Linux | in_progress | Windows-only active delivery; Linux desktop deferred (ADR 0008); offline package and Windows 11 runtime pending |
| R15 | Workspace / eight modules | in_progress | Eight navigation entries, default workspace, settings, job history; CRUD and full modules pending |

UI-01 (R15, in_progress): four-panel workspace, session tabs, quick launch, local layout persistence and planned module states; full docking and workspace CRUD pending. Original E0/E1 CI compilation and unit tests passed on Windows/Ubuntu; formatting and visual verification remain gates.

ND-01 trace first slice: source added, pending native smoke; no automatic DNS or escalation. Target observed is not proof of full path or application availability.

UI-02 supersedes four-pane docking: persistent context left, one full-height selected tool right, sidebar launcher, retained visited tool state, theme scrollbars, maximized startup. Source committed; Windows user retest pending.

R09: added official KazNIC .kz HTTPS fallback when IANA has no suitable service; domain-specific registration/expiry/change dates and nameservers when supplied; pending CI and actual .kz request. Classic WHOIS/manual import still pending.

UI-03: tool-only full workspace; no history or workspace-status panels. Internal job persistence retained for recovery. Owner has deferred builds; unverified subsequent work must be labeled accordingly.

R06/R15: named SSH connection profiles in settings and sidebar; Windows-native password vault, pin binding, explicit connect, profile CRUD (identity immutable), SQLite v3. Source added; no runtime verification.

R01/R06: remote interactive PTY source added; xterm.js, keyboard/UTF-8 bytes, resize, Ctrl+C, bounded scrollback; single session only. Native verification, local ConPTY and multi-session support pending.

R02/R04: dual-pane local/remote browser and transfer UI added. File selection and destination confirmation, progress, speed/ETA and cancel. No queue/resume, overwrite, editor or recursive operations; source only.

RM-03: text editor backend source added, UTF-8 512 KiB, version/conflict checks, backup, verified temporary content, replacement and Save As. No ACL/xattr preservation, server-side lock or guaranteed atomic rename; unbuilt.

RM-03 UI: line-numbered plain editor, literal find/replace, changed-block preview, explicit Save As and replacement, unsaved guard on reload/disconnect. Syntax highlighting, exit warning and recursive search/tail remain pending; unbuilt.

RM-03: recursive search and incremental log backend added. Name/content, literal/regex, depth/time/entry/file/byte/hit limits and cancellation. Log cursor and best-effort rotation detection, bounded filter. Native acceptance pending.

RM-03 UI search and log following integrated into Remote Manager and file pane. Bounded logs, explicit start, hidden/busy pause, filter, rotation heuristic and cancellation for search; no persistent payload. Native tests pending.

RM-03: remote mkdir, rename/move and nonrecursive deletion source added. No root/link mutation, recursive delete or overwrite. Exact selected path and metadata preconditions; native acceptance pending.

RM-03/R04: remote mutation UI, explicit confirmation, and bounded sequential transfer queue (32). Queue only within current session, stop on failure/cancel, no resume or persistence. Local mutations and same-side copy pending.

RM-03/R04: Windows local mutation backend and same-server SFTP file copy added; explicit confirmation, local metadata checks, no overwrite or recursion, SHA256 copy read-back. Cross-volume local move, local copy, recursive copy and resume pending. Source only.

RM-03/R04 UI: mkdir/move/delete in either pane, same-server file copy directly or queued. Remote bytes traverse client memory, no local disk staging. No recursive operations, resume or local file copy. Unbuilt.

ND-04/05/R03: Windows inventory and passive neighbor evidence, manual private IPv4 /8–/30 planning, excludes local IPs, observed neighbors, gateways/DNS and target, flags route/DHCP hazards. Candidates not verified free, no active discovery or apply yet. Source only.

R03 ND-04/05 UI: selected physical adapter, cache observations, manual private IPv4 prefix, current/candidate diff and blockers. Explicit no-apply state. Active discovery, conflict probe and rollback pending.

ND-04/05: bounded on-link IPv4 neighbor discovery and individual candidate evidence via Windows SendARP. No off-subnet probes, no full DAD, no guaranteed vacancy, no persistent device history. Source only.

ND-04/05 UI: on-link discovery and single-IP evidence integrated, separate consent and negative-result warning. Full ARP conflict/DAD for a not-yet-configured subnet, persistent observations and rollback pending.

ND-05: persisted network preparation and stale-plan review IPC implemented; no mutation, no elevated helper, no independent rollback. Snapshot is inventory evidence, not a complete restorable configuration.

ND-05 UI: explicit snapshot/proposal storage and recheck/discard; no executable restore or actual address assignment.

ND-05: transaction protocol modeled in core; actual independent watchdog, UAC, DAD and network apply not implemented. Tests authored, not run.

ND-05 helper: isolated simulation process and optional experimental native lease primitive source. No real apply/confirm IPC, no permanent address change, no live watchdog guarantee. Production gating remains.

SD-02/R05: local Windows Firewall read-only inventory and narrow rule plan IPC added. Unknown filter joins explicitly marked; no effective access guarantee. Mutation/rollback/remote management pending.

SD-02 UI: Windows Firewall profiles/rules and explicit narrow allow proposal. Unknown filters retained in port search, special tokens not fully interpreted. No apply, emergency mode or Debian diagnostics yet.

RM-01: up to eight separate SSH connections and mounted session tabs in Remote Manager, per-connection terminal/SFTP/job state, visible connection settings. Native acceptance pending. Compact file browser and ANSI/PTY rendering fix source added.

RM-01 terminal follow-up: xterm raw binary mouse reports are forwarded separately from UTF-8 text; explicit clipboard copy/paste and Ctrl+Shift+C/V preserve remote Ctrl+C/V; xterm paste honors remote bracketed-paste mode, input queue remains bounded. Polling uses 25 ms after activity/queued input, 100 ms visible idle, 250 ms hidden idle or blocked. Clipboard permission and MC behavior require native verification. No automatic right-click paste, no saved terminal preferences. Source only.

RM-01/RM-03: dedicated SSH PTY transport and independent mutex per logical SSH/SFTP connection; terminal open, exchange and close no longer contend with file transfers/search/editor. Up to eight logical sessions (16 TCP/SSH transports); second authentication required, same verified fingerprint, atomic registry publication. No retained reconnect password. File jobs remain mutually exclusive and no auto reconnect. Source only.

RM-01 key authentication: explicit password or private-key selection for manual and saved endpoints; existing password/vault workflow preserved. User-selected local OpenSSH/PEM key (max 64 KiB) and optional passphrase (max 1024 UTF-8 bytes); exactly one method, same host-key pin on both transports. No key file path, private key, passphrase or preferred authentication method persistence. RSA/Ed25519/ECDSA compatibility needs native verification; no PPK/agent/key generation. Source only.

RM-03/R04 recursive transfer first slice: explicitly selected Windows↔Debian directories or same-server Debian copy, preflight manifest up to 1000 descendants, 1 GiB total, 16 relative levels, 600 s shared deadline (plus bounded in-flight I/O). Reject links/unsupported types, unsafe paths and Windows case-fold collisions; destination root must not exist. Preserve empty directories and relative names, no merge/overwrite; file progress aggregated and completed file count shown. No recursive cleanup or automatic resume; partial folder retained on failure. Existing per-file publish/integrity policy retained. Source only.

RM-03/R04 resumable-download first slice: explicitly selected single-file Debian→Windows download can keep a local `.netstudio-resume-<binding>-<uuid>.part` in the selected destination directory. Manual resume requires the prior name and exactly the same pinned host, port, username, paths, remote size/mtime. Re-read and byte-compare retained prefix against remote, copy it to fresh exclusive staging, continue the remaining bytes, recheck source metadata, publish without replacement. Prior partial is read-only and retained even on success; interrupted new staging is retained for manual inspection/resume. Filename-based recovery across restart; no SQLite journal, automatic discovery, reconnect, retry, upload/folder resume or queue resume. 1 GiB/600 s limits retained. Source only.

RM-02 editor UI source: local CodeMirror 6 syntax editor replaces textarea; automatic extension/content detection with manual override (plain text, PostgreSQL SQL, JSON, XML, YAML, shell, INI/properties/systemd and basic HL7 v2 highlighting), virtualized line numbers, active line, cursor position, go-to-line, undo/redo via editor setup, literal find/replace and existing bounded changed-block comparison. Reset editor instance/history on successful file load/save and explicit draft discard. Existing confirmation, backup and concurrency controls retained. Rust accepts uniform CR-only UTF-8 line endings in addition to LF/CRLF, round trips original delimiters and BOM; rejects mixed line endings, MLLP control frames and other binary/control content. HL7 mode assumes default separators, is not a parser or validation engine. 512 KiB original save/open limit retained. Source only.

RM-01 terminal preference source: shared persisted global settings via dedicated typed IPC and existing SQLite settings key terminal.v1, explicit save/defaults/cancel and local preview. Four ANSI palettes, three font choices, size 10–24, cursor shape/blink, scrollback 500–10000, scroll-on-input, function-key toolbar visibility, optional right-click selection copy preserving remote mouse tracking by default. In-window maximize/restore, no native fullscreen and no Esc interception. Apply settings live without SSH reconnect; fit local geometry to backend PTY limits. Source only.

RM-05 Debian monitor source slice: per-connected-session Monitor tab; explicit manual refresh or opt-in refresh 10 seconds after each completed attempt, disabled when tab/tool hidden. Fixed read-only SSH exec script, CPU delta over two valid samples, RAM from MemAvailable, Swap, load average, OS/kernel/uptime, bounded local filesystems with usage indicators, interface addresses, TCP listeners/UDP bound sockets and top 20 processes by lifetime-average CPU (PID/CPU%/MEM%/comm only). No agent, sudo, persistent history, network scan or arbitrary monitor command. File-transport lock shared with SFTP/search/editor; dedicated PTY remains independent. Empty optional output may mean no data or command unavailable. Source only.

RM-05 systemd service manager source: explicit list loaded/installed services, merged searchable/filterable inventory, exact selected-unit status and boot state, last 100 journal entries. Start/stop/restart only for canonical loaded .service names, with exact typed action+unit confirmation and state recheck; queue submission is not transition completion. No sudo, enable/disable, arbitrary command, auto retry, or persistent journal. Uses existing file transport lock; independent PTY retained.

Owner UX follow-up (2026-12-03): one Network and Port Scanner entry with TCP and private IPv4 ICMP discovery tabs; open TCP ports shown by default, all outcomes optional; limit 8192 endpoint combinations, 32 concurrent TCP connections and 100 rows/page. ICMP private /24–/30 only, up to 254 usable addresses, 8 concurrent checks, cancellable; no reply means occupancy unknown, never free. Remove extra authorization checkboxes for explicitly started routine checks and non-overwriting file operations; backend validation retained. SFTP opens local home and remote root on first visible visit; clickable breadcrumbs, parent row, whole-row double click, inline mkdir in current directory, no extra confirmation for mkdir/transfer/queue/move, retain typed deletion. Read-only selectable file preview, Ctrl+C and local context copy, terminal selection Ctrl+C with remote interrupt retained without selection. Saved SSH profiles only within Remote Manager; auth method metadata persisted (password/key, no key secrets). Netstat inside Diagnostics, explanations for ARP/Traceroute/IP calculator and major navigation controls; firewall terms localized and rule proposal moved above policy tables. Firewall apply still unavailable. Source only.

Scanner follow-up 2026-12-03: supersedes 8192 endpoint limit. Up to 65535 IP × TCP port combinations per explicit run, including full range 1–65535 for one IP, maximum 256 explicit hosts and 32 concurrent connections. Common-port and all-port presets only change input; Start is required. Backend returns global counts, completed count and up to 100 matching rows per page, default open-only. Cancellation and existing local lifecycle persistence retained.

Local discovery follow-up: existing on-link ARP job checks local addresses, known gateways/DNS and neighbor cache; unresolved SendARP results additionally receive one ICMP probe with 1000 ms timeout using OS routing. Display independent MAC/ARP code and Ping status/RTT, observed address count, candidate count, insufficient evidence count and numeric IP sorting. Candidate means unresolved MAC plus ICMP timeout/no reply, never verified vacancy; individual recheck requires explicit Start. Suggested CIDR is derived from chosen preferred private IPv4 prefix, narrowed to /24 if wider; manual override still validated against current on-link routes and source. Link from subnet Ping to adaptation tool; no implicit probing or assignment.

Temporary IPv4 preparation follow-up: review returns eligibility for the existing /24–/30 trial prototype (fresh proposal, matching baseline, no plan blockers), separate from apply availability. Compare all adapters' recorded identities, IP addresses/prefixes, routes/metrics, DHCP/DNS and absence of the candidate. Incomplete inventory gives unknown. No network mutation, no independent watchdog connected. Saving a proposal uses explicit button without redundant checkbox; replacement consent retained.

Firewall follow-up: the one-port proposal now reports potentially applicable enabled inbound allow/block rules for requested profile, TCP/UDP protocol and local port, retaining unknown/dynamic filters. Show counts and up to 100 related rules (block/unknown prioritized). Address/application/service/interface/IPsec and policy precedence not evaluated; not proof of effective access. Helper pure lifecycle model covers create/enable/disable/delete desired state for owned rules, refuses conflicts, missing ownership and uncertain previous operations; not exposed to OS or IPC.

PA-01/R12 E4 first source slice: Packet Analyzer and Pktmon shortcut resolve to one read-only panel. Explicit inventory button uses fixed System32 pktmon.exe help/status/filter list/list --json/counters --json. Show executable presence, per-command state and original output, never infer idle/empty from failed query. No capture start/stop, filter edits, reset, conversion, live packet view or elevation. No Npcap or new dependencies.

PA-01/R12 E4 offline analyzer source: explicit browser-native local file selection and Open capture action; PCAP 2.4 LE/BE micro/nanosecond and PCAPNG section/interface/enhanced/simple packet blocks, section byte order and interface timestamp resolution/offset. Bounded 8 MiB, first 2000 packet records, 20000 PCAPNG blocks, 128 interfaces per section, first 256 bytes per packet; clear limit notice. Ethernet (up to two VLAN tags), raw IPv4/IPv6, basic ARP/TCP/UDP/ICMP/ICMPv6 header decode, addresses/ports/TCP flags, Unix UTC timestamp, capture/original length, 100 rows/page, literal metadata search and protocol filter, HEX/ASCII. Unsupported link types/IP fragments/IPv6 extension chains marked, no checksum verification or reassembly. PCAPNG obsolete packet blocks skipped; unknown metadata/options not fully interpreted. Capture start/stop and ETL conversion not implemented.

PA-01/R12 E4 capture preparation source: explicit Pktmon component ID from displayed inventory (not yet verified/mapped to adapter), exact authorized unicast IPv4/IPv6, optional TCP/UDP port, TCP/UDP/ICMP/ICMPv6/any IP, 5–120 s requested duration, 1–64 MB circular ETL, 128/256/512/1024/1514 captured bytes per packet. Rust validates typed request, returns preview-only argv with placeholder owned names and explicit blockers; no start/stop/filter mutation IPC. IP and port match either direction. Duration is a future helper deadline, not a Pktmon CLI flag.

PA-01/R12 E4 offline ETL conversion source: explicitly selected local .etl bytes via existing file picker, regular packets or dropped-only mode, optional positive component ID; fixed System32 pktmon.exe etl2pcap input.etl --out output.pcapng with typed optional flags. Input/output accepted up to 8 MiB each, 30 s process deadline plus bounded termination wait, one concurrent import/conversion. Convert into unique application-data staging and immediately parse PCAPNG into existing table; original file unchanged, no standalone PCAPNG export. No live capture, no elevation.

PA-01/R12 E4 offline TCP stream source: group parsed TCP packets by PCAPNG section/interface and canonical bidirectional IP/port tuple; best-effort epoch split on fresh SYN, observed SYN/FIN/RST and ambiguity indicators. Extract actual captured TCP payload before discarding internal segment buffers, reconstruct direction separately using signed wrapping sequence offsets, SYN consumes one sequence number. Reorder observed segments, count matching duplicate bytes, expose gaps (including declared but uncaptured payload) and conflicting bytes as distinct ranges with no fabricated payload. Limits: 128 streams, 32 KiB sequence span per direction, 256 KiB aggregate span, 128 ranges/direction. Packet-to-stream ID, direction/range selector, 256-byte pages, HEX or printable ASCII with explicit HL7/ASTM control markers. Applies to PCAP/PCAPNG and ETL-converted captures. No cross-interface merging, definitive connection identity, cross-direction chronological reconstruction, checksum validation, TLS decryption, IP fragment/IPv6 extension reassembly or HL7/ASTM message parsing.

PA-01/R12 offline laboratory analyzer source: explicit selected TCP stream analysis via typed local IPC, both directions separately. Detect candidate HL7 MLLP VT..FS CR, parse CR-separated segments and MSH-defined field separator, correct MSH-1 numbering, MSH-9/10 and MSA-1/2 summaries, field table including PID/OBR/OBX/ERR when present. Detect ASTM STX/frame digit 0–7/ETX or ETB/two hex checksum digits/CR LF, modulo-256 sum from frame digit through ETX/ETB, candidate ENQ/ACK/NAK/EOT, bounded escaped frame payload preview. Correlate complete candidate HL7 messages across directions by MSA-2/MSH-10; report zero/one/multiple candidates, no chronological or delivery assertion. No assembly across missing/conflicting ranges, no ASTM multi-frame records, semantic result validation, codepage conversion or active protocol sending.

2026-12-03 owner scope: FTP Client is a separate sidebar tool (not inside Remote Manager); one selected workspace tool, FTP session separate from SSH/SFTP. First FTP source slice: explicit authorized IP/port (default 21), username/password with cleartext consent, passive EPSV/PASV pinned to control peer, PWD/CWD, MLSD listing with raw LIST fallback, RETR download via exclusive local staging and no-replace publish, STOU upload with server-assigned unique name, cancel/disconnect. 8 MiB/file, 1000 structured entries, 256 KiB listing, 16 KiB control reply, 60 s operation budget. No STOR overwrite, deletion/rename, FTP profiles, FTPS, recursive transfers, hostname resolution, active mode, or transfer resume yet.

Owner follow-up 2026-12-03: independent FTP Client includes FileZilla-style Site Manager with named saved sites, IP/port/login, optional password, list/select/connect, rename, replace/remove saved password, confirmed profile deletion. Endpoints are immutable within an existing profile; changing IP/port/user creates a new site. Save before connecting, no automatic login or network operation during profile save. Up to 256 profiles, local SQLite migration 0006; Windows Credential Manager only for opt-in password. Each saved login still requires explicit authorization/cleartext consent.

FTP dual-pane source: standalone FTP Client now has Windows and remote file panes, independent navigation and filename filters, explicit local home/open/up/refresh, selected regular-file upload and download, safe Windows destination-name suggestion, editable absolute destination, internal drag-to-select across panes followed by explicit Transfer button. Reuse local_list and local_home; no frontend file byte copy for selected-local upload. Validate size/modification metadata before and after bounded read; retain 8 MiB and STOU server-generated filename/no overwrite. Remote listing refresh remains manual; no queue, streaming progress, folder transfer or external OS file drop.

FTP streaming/queue source slice: direct selected-local uploads and downloads now stream using 64 KiB buffers, max 1 GiB per file, 600 s per transfer; bounded progress snapshot with operation UUID, bytes, optional SIZE total, elapsed, terminal state, staging cleanup warning. UI polls and shows percentage if known, average speed, estimated time remaining, and confirmation/publication wait. Queue up to 32 entries, bound to current server session and verified PWD; explicit sequential start, no duplicate local destinations, stop on cancel/error, remove unexecuted plans with summary; no automatic retry or resume. Old byte-upload IPC remains capped at 8 MiB and is not used by UI.

Owner follow-up: all main and quick tool navigation buttons expose meaningful localized RU/EN hover descriptions (native title; planned functionality identified). Home, close tool and diagnostic report buttons also have hints. FTP/FTPS source: selectable FTP, Explicit TLS (default port 21), Implicit TLS (990); IP or fully qualified ASCII DNS hostname; profile persists protocol via migration 0007. Explicit FTPS AUTH TLS before credentials, PBSZ 0/PROT P required before file commands; implicit TLS before greeting, protected data from start. No automatic plaintext downgrade. Certificate validation against bundled public roots and exact host/IP, data certificate must match control certificate; no user bypass, custom CA, or client certificate in first slice.
