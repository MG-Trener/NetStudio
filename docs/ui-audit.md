# NetStudio UI audit — 1.19a

## Evidence
The supplied diagnostic report contains multiple builds. Current installer 141caa7 has 151 recorded events across two sessions: 3 validation errors (speed_start), 5 cancelled statuses, successful startup/IPC, successful saved SSH connection, FTP operations, port scan completion, Pktmon inventory and firewall inventory. Maximum diagnostics_read 4390 ms. Report metadata from current process has no dropped events, omitted records or read/write errors; not proof of complete history. No screenshots or field values. Earlier adapt_inventory failures and terminal contention belong to older builds and require separate reproduction. No claim that latest Speed Test measured successful throughput.

## Design direction
Preserve the current single selected tool, maximized startup, left navigation, empty workspace and independent remote tabs. No dashboard, duplicate navigation or mandatory internet. Compact professional desktop layout; local system fonts and assets. Meaningful status text with color only secondary, visible keyboard focus, predictable tool order, RU/EN labels and theme contrast. Don't hide safety warnings, silently repeat operations or represent plan-only functions as working.

## Acceptance (not run)
| Area | Criteria |
|---|---|
| Shell | 800×560, 1366×768, 1920×1080; 100/125/150% Windows scaling; no clipped primary controls; current navigation and focus readable |
| Themes | light/dark/system; semantic warning/error and selected navigation readable; keyboard-only navigation; high-contrast mode |
| Network tools | distinguish idle, running, cancelling, finished, empty, unavailable; clear target/port validation, no extra probes; sort/filter retained |
| Speed Test | server then client, explicit allowed peer, valid UUID, field-specific refusal, no IPC for malformed inputs, cancellation and honest result |
| Diagnostics | pending state while reading, retain previous snapshot visibly, errors do not imply empty data |
| Remote Manager | terminal/MC cell geometry, function keys, resize, copy/paste, independent sessions, file lists and long paths, context menus, transfer progress |
| Internal report | manual export remains enabled; progress, ready state, copy/download; explicit confirmed clear; no automatic upload |
| Partial functions | clearly distinguish preparation/read-only/unsupported, no firewall mutation, adaptation or live capture implied |

First implementation slice is source-only; do not call the entire UI audit complete. Visual review and Windows practical testing are required. Future UI work: unify tool headers, local status labels, collapsible advanced parameters, keyboard accessibility of result grids, file-manager width allocation, and consistent unsupported notices.

## UI audit 1.19b — network tools (source only)

TCP scan shows count of distinct input address tokens and union of port ranges before start, bounded interval calculation without 65k expansion per keystroke; Rust still validates actual IPs and authoritative endpoint counts. Private IPv4 subnet /24–/30 preview shows normalized network, first/last hosts and total without sending packets; results distinguish unprobed addresses. Shared task notice distinguishes requested start/stop, running, cancellation, reconciliation and terminal status; no claim that completion proves reachability. TCP/subnet failed state refresh blocks new start pending authoritative reconciliation, cancel remains explicit. Ping and trace stop display pending state; finite ping progress and DNS sortable/copyable rows added. DNS consent resets after each attempt and no default resolver introduced. No changes to Rust networking, probe limits, authorization or remote sessions. Two synthetic preview fixtures authored, not run. Design rules retained; full visual/keyboard and CI acceptance still pending. No new build/CI or main merge.

## Owner scope change — personal Npcap integration (source only)

Hide standalone Pktmon, DNS Lookup, IP calculator navigation. Preserve legacy source, subnet math and offline packet analysis. Added opt-in native Npcap ARP observation on explicitly selected active physical GUID, bounded non-promiscuous read, sender evidence only, no network mutations, no payload logging. Added private local signed-installer packaging script with original graphical installation, no CI upload, no silent free-edition install. Npcap binary itself not committed or executed. No build or native tests; driver ABI, permissions, local packaging and actual capture still unverified. DHCP-based mask evidence and candidate subnet confidence remain pending. Internal diagnostics retained. See docs/npcap-personal.md.

## Approved visual reference — 2026-12-03

Owner approved the earlier concept shown in the conversation. Treat it as a visual direction, not as a pixel-exact specification or evidence of functioning features. Compact dark engineering workspace, left tool navigation with recognizable icons, restrained blue active accents, thin dividers, information-dense tables, readable monospace addresses and terminal, consistent toolbar and bottom status line. Preserve light/system themes, keyboard focus, scalable controls and contrast. No decorative large cards or duplicated navigation; one active global tool, independent SSH tabs within Remote Manager. Remove standalone DNS, calculator and Pktmon from the visible scope. Prioritize Npcap discovery and subnet adaptation. Use real status/result data only. Visual implementation and Windows scaling acceptance remain pending.

## 0.2.0 — grouped engineering navigation and MOXAWIK reuse decision

Approved reference reflected in one compact sidebar with four groups: Network, Remote access, Integration, System. One button per visible canonical tool; planned and partial statuses remain explicit; internal diagnostic report stays in the header, version remains visible at narrow widths, dark/light/system preserved. Existing remote sessions and tool implementations unchanged. Added synthetic navigation uniqueness/retired-tool fixture; not run. Owner requests reusing MOXAWIK IP adaptation. Accessible GitHub repository MG-Trener/moxawik-releases main f6296b55c5f065d887bbcf1270070d4bcc6c9256 contains only updates.json; MG-Trener/MOXAWIK returns 404. Original implementation not retrieved, no claim of reuse or working IP mutation. Review original source (adapter identity, privilege handling, DHCP/static configuration, additional IP and restoration behavior) before integrating into existing NetStudio transaction/watchdog; preserve baseline network settings and explicit confirmation. No build, CI, test or native network changes.

## 0.2.0 — owner SSH-client feedback, compact workspace and SFTP drag copy

Owner screenshots of 0.1.0 show redundant connected identity/fingerprint, disconnect button, explanatory paragraphs/function-key row above MC, and overlong filesystem cards. Renamed Remote Manager to SSH-client; connected header removed while first-login host-key validation stays unchanged. Close button per session selects the tab and requests guarded disconnect, closes only on acknowledged success, refuses during active operations/dirty editor. Five persistent mode buttons (SFTP, preview, terminal, monitor, services); editor/log functionality remains accessible from files and dirty draft has return affordance; search shortcut removed. Terminal fills remaining flex viewport with existing xterm resize, optional function-key toggle and compact help tooltip. Internal SFTP drag from file/folder row to opposite pane copies into currently opened directory via existing transfer backend, no move, no overwrite, same session only, external drops ignored, symlinks excluded. Existing explicit transfer/queue/resume retained. Native drag/drop, disconnect races, resize, MC, narrow/scaled windows and transfer acceptance not tested. No build or CI, no remote operations. Monitor and services improvements follow separately.
