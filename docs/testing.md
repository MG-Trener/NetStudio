# Testing and evidence

Initial audit: main contains only README.md and NetStudio_CODEX_SPEC.md. No baseline application or tests existed.
Authoring environment: Linux container, Node 22.16.0 and global tsc available; cargo/rustc and pnpm unavailable on PATH; GitHub DNS lookup failed (git ls-remote). GitHub connector provides repository reads/writes.

Added source-level Rust tests for IPv4/IPv6 boundaries, invalid inputs, scan scope, localhost listener, cancellation and SQLite fresh migration/recovery. Added Vitest input bounds tests. No dependency-backed tests or builds have run in the authoring environment. Do not report them as passed.

Local checks (2026-12-02, source commit a031c7c):
- PASS: standalone validation.ts (Git blob a554d60635d57b47bf6b9fdc4f9b72fc03a774c5 matched local copy), compiled with global TypeScript 5.8.3 via tsc --strict --target ES2022 --module commonjs, then 11 Node assertions on ranges, limits and deduplication. This is not the full React/Vitest suite.
- PASS: migration SQL copied from 0001.sql in Python sqlite3 3.46.1, checking default workspace, interrupted-job recovery UPDATE and foreign key rejection. This is not the Rust storage adapter test.
- GitHub Actions Foundation CI run 46800836097 was in progress at observation; no successful native build yet.

Outstanding: cargo fmt (source not yet rustfmt-verified), clippy/test/build, pnpm lint/typecheck/test/build, lockfiles, license/security scans, runtime smoke on Windows 11 and Debian 13, offline install/egress, running cancellation and controlled refused/timeout acceptance. CI runners do not substitute for clean target VM tests.

Foundation CI run 46800836097 completed on windows-2022 and ubuntu-24.04: frontend lint/typecheck/unit/build, Rust tests/Clippy, native binary build all succeeded; rustfmt check failed on both. Applied the exact reported format diffs to six Rust files (commit bc035b1), pending rerun. UI-01 adds six layout unit tests; new UI checks pending. Native execution on Windows 11/Debian 13 is still unverified.

UI-01 run 46804457486: Ubuntu 24.04 all checks passed; Windows Rust tests, lint, fmt and frontend lint/unit tests passed. Windows typecheck/build/native build failed with TS6231 (path in pnpm store). Added explicit TypeScript project invocation and package-import-method=copy (provisional fix, CI pending). Ping parser/limit/stats tests added; native loopback smoke explicitly run by CI, pending results. Runtime visual checks on actual Windows 11 and Debian 13 still pending.

At next observation of run 46808301259, Windows frontend checks, Rust tests, Clippy and native ICMP loopback smoke passed; rustfmt failed, native build pending, Ubuntu still running. Diagnostics source and parser/UI tests added; new native inventory smoke requires OS utilities, no network probes or config changes. No actual Windows 11/Debian 13 runtime acceptance yet.

At this observation, diagnostics Windows frontend checks passed; Rust format check failed; remaining diagnostics checks not complete. Added CIDR edge/invariant tests and DNS input/reverse/parser tests; new CI pending. No public DNS requests used for tests. Windows native DNS query and Linux dig integration remain unverified.

Run 46809953618 finished: both Windows Server 2022 and Ubuntu 24.04 passed frontend checks, Rust tests, Clippy, native ICMP loopback, native read-only inventory and native build. Only rustfmt failed. Applied all reported formatting changes in 85e4bab. RDAP tests authored (target classification, bootstrap matching, HTTPS URL rules, summary minimization, v1→v2 cache migration/reopen). New tests not yet verified, no live registry requests in tests. Target OS runtime/visual acceptance remains outstanding.

RDAP run 46811660340: both runners passed frontend, Rust tests, Clippy, ICMP/inventory smoke, native build; only rustfmt failed. Applied reported corrections in 61a8c05. Prior formatted run 46811377440 passed both platforms. Trace parser, pre-cancel and native loopback smoke added; latest checks pending. Native builds are not yet runtime/visual acceptance on target systems.

Trace run 46814765366: both platforms passed frontend, Rust tests, Clippy, ICMP, inventory and trace loopback smoke; Rust formatting failed. Linux native build passed; Windows native build was in progress at observation. Applied exact formatting corrections in 487c1ad. New closed-loopback-port and active cancellation tests authored; pending CI. Preview checksum/commit manifests and target OS acceptance checklist added; no preview artifact confirmed yet. Earlier run 46814588907 showed intermittent Windows ICMP smoke failure, while the subsequent trace run passed; root cause not confirmed.

Run 46815638155 completed: Ubuntu all checks and preview publication passed. Windows frontend, rustfmt, Clippy, ICMP/inventory/trace smoke and native binary build passed. Rust tests failed only at loopback_closed_port_refused: expected Refused, observed Timeout with a 1 s deadline (job 143236445782). Preview publication was correctly skipped. Use 3 s (the existing supported maximum) in the strict closed-port integration test, and separately test error-kind classification. Runtime scanner deadlines and Timeout/Refused semantics remain unchanged. Rerun pending; if the failure recurs, investigate OS refusal timing and fixture behavior without relabeling timeout as refusal.

Owner scope decision 2026-12-02: Windows desktop only for the current milestone. CI matrix reduced to Windows Server 2022; all Windows quality gates retained. Historical Linux results remain documented. Debian remote targets are unaffected. Windows 11 runtime acceptance still pending. See ADR 0008.

Windows-only CI run 46818963189 succeeded and published artifact 15574997241. Owner screenshots from first Windows desktop launch show actual app startup, completed TCP scan (4/4, individual statuses not visible), numeric trace output with corrupted legacy-codepage text, RDAP .com success from Verisign and unsupported RDAP lookup for .kz. UI-02 and hidden-window process adapters now authored; Traceroute displays extracted numeric/asterisk timing tokens rather than raw localized prose, adds a legacy-codepage fixture. RDAP missing service now returns an explicit localized no-service state, not a generic error. No classic WHOIS fallback yet. New CI/native visual retest pending.

KazNIC's official RDAP announcement confirms the fixed .kz HTTPS endpoint. Added fallback selection test and domain event/nameserver extraction and old-cache compatibility tests; no live KazNIC response verified. User observed live .com response in initial preview. Windows CI pending for new code.

Windows UI-02 + KazNIC run 46824853208 (job 143267299923) completed: all frontend, Rust tests, Clippy, native ICMP/inventory/trace smoke and native executable build passed. Only rustfmt failed in rdap.rs:111; preview publication skipped. Applied the exact format diff, no functional changes. New CI pending; updated UI, console visibility and live KazNIC still require user retest.

Owner requested no builds during further development; automatic PR CI removed; manual workflow retained. UI-03 and subsequent source changes not built or tested; no new acceptance claims.

E2 source authored while builds paused: ssh2 0.9.6, explicit authorized literal IP, SHA256 verified before password auth, read-only SFTP listing and bounded preview, tests for pin mismatch and path validation. Tests and dependency build not run. No live Debian VM test. No passwords intentionally persisted; frontend/IPC string copies not guaranteed zeroized. No changed-key persistence between sessions yet. No PTY or mutation/transfer.

E2 profile slice: SQLite v2→v3 migration and metadata CRUD tests authored, credential identity isolation test authored. No compile/test/build invocation. Need real Windows vault save/reopen/remove, deleted/changed pin and password recovery, credential manager failure and SQLite partial-failure tests on dedicated VM. No actual secrets or remote hosts used.

PTY source slice: terminal size bounds test authored; xterm.js and libssh2 APIs reviewed, not compiled or tested. Dedicated Debian VM checks required for PTY, ANSI, split UTF-8, Ctrl+C, resize, output backpressure, busy/cancel/disconnect, app exit and SFTP coexistence; inspect CSP/WebView rendering and dependency licenses. No CI/build dispatched.

E2 transfer source: bounded local Windows listing and single-file upload/download with explicit confirmation, pinned connection ID, exclusive temp file, size checks, cancellation and progress. No overwrite, no recursive copies, no resume. Tests authored for local paths/device names, byte limits and source size changes; not run. Hard-link publication requires compatible local filesystem. Real Debian VM, race, cleanup, disconnect, 100 MiB transfer and hash verification acceptance pending.

Dual-pane UI source added, with explicit path review and transfer state polling. New source not compiled/tested per owner pause. Test selected source/destination with Unicode and spaces, stale view, duplicate destination, cancel at various sizes, actual SHA256 comparison in VM, transfer/PTY contention, and cleanup warnings.

Editor source tests authored for UTF-8/BOM/line-ending roundtrip, binary/mixed rejection, size cap and SHA256 version sensitivity. No compile or tests run. VM acceptance must check server rename support, permissions, backup integrity, conflicts, uncertain publish, symlink/TOCTOU, and permissions/ACL/xattr restrictions.

Editor UI and pure helper tests authored (changed block, literal replacement, wrap search). No build/test run. Need native test for draft lifecycle, exact bytes after Save As/replace, permission/rename failure and conflict handling; no actual remote edits performed. Syntax highlighting and app-exit dirty confirmation remain pending.

Search/tail backend source: matcher/path/hash tests authored, unrun. Require VM tests for directory EOF, UTF-8 paths, unreadable entries, symlinks/races, all caps and cancellation, append/truncate/replace/rotation including same-anchor caveat and partial UTF-8 reads. No build per owner.

Search/log UI source and bounded log buffer tests authored, not run. Test pause/resume while a poll is in flight, hidden tabs, UTF-8 chunk boundaries, regex errors, rotation, caps, session contention and reconnect. No build or live server interaction.

Remote mutation validation tests authored for path/depth rules, typed delete confirmation, source metadata and move into own descendant. Not run. VM acceptance: mkdir/move/delete, nonempty directory, duplicate destination, permission denied, symlinks, stale metadata and uncertain remote response; no real files changed.

File actions and queue helper tests authored, not run. Need Windows/Debian VM tests for queue stop at handoff, failed/uncertain operations, refresh, stale metadata, exact delete confirmation and no-overwrite behavior; no build/test dispatched.

Static source follow-up: preserve polling of an already-started next queue item when cancellation IPC fails at handoff; cancel by current job ID. Not tested. Queue remains in-memory, manual retry only.

Windows no-replace MoveFileExW fixture test authored (synthetic temp files only), not run. Remote copy SHA256 read-back and existing transfer limits; test same-server SFTP copy, no-overwrite rename, cancellation during verification, stale source, private mode, network interruption and partial cleanup in dedicated VM. No builds or tests invoked.

UI helper fixtures authored for local mutation path construction and remote-copy queue identity; not run. Need Windows/Debian VM acceptance including local no-replace move, directory not empty, remote copy SHA256, queue copy direction and cancellation during verify. No build/test dispatch.

E3 plan tests authored for private subnet bounds, reserved/observed exclusions, route overlap, DHCP/default route and truncated inventory. No builds/tests or actual network change. Native adapter inventory, route/DHCP state, stale neighbor behavior and planner must be validated in Windows VM. No active probe or apply.

E3 UI wired to inventory/plan IPC. Source inspection only; test on Windows VM with Ethernet/Wi-Fi/VPN/virtual adapters, no-link interface, no DHCP, overlapping routes and stale neighbors. No build or tests run; no network settings touched.

Discovery scope and route fixtures authored, unrun. Windows SendARP source and MAC byte ordering, cached results, no-response codes, adapter changes during scan, cancel during native call and proxy ARP require VM tests. No actual probes or builds invoked.

Discovery UI IPC integration inspected in source only; verify changing source/interface while scan active, cancellation, partial time limit, cached/proxy ARP, and no off-link traffic in Windows VM. No builds/test dispatch or actual network probes.

E3 preparation tests authored for v3→v4 migration, reopen, compare-and-delete, candidate validity, changed config and expiry. Not executed. No OS mutation, UAC or independent watchdog; do not claim recovery. Native GUID and full snapshot completeness need VM verification.

Preparation UI source added. Need native test for restart, stale plans, concurrent preparation, expired state, SQLite migration and protected helper integration. No build or test invoked.

Pure future-helper transaction protocol and fixtures authored: arm-before-apply, 60–120s monotonic deadline, verified DAD/route/target/critical SSH, separate user confirmation and watchdog commit acknowledgment, timeout/UI-loss/failure rollback and explicit verified/failed recovery. Tests not run. No process, OS changes or rollback implemented.

Helper supervisor mock fixtures authored: fixed deadline, idempotent stop, identity mismatch and private scope. Simulation executable has fixed fixture and stdin EOF/stop behavior; no execution. Optional native-lab feature not compiled; verify Windows bindings, finite lifetime, DAD, permissions, interface/route/DHCP invariants and process-kill expiry in dedicated VM before wiring. No CI/build/test dispatched.

Separate helper process integration tests authored for EOF cleanup (10 s test deadline) and refusal of live apply arguments. Future manually triggered CI adds cargo check -p netstudio-net-helper --features native-lab (type check only). Workflow remains workflow_dispatch only; no run dispatched. No privileged actions in test fixtures.

Firewall planner scope/refusal tests authored, not run. Verify ActiveStore inventory permissions, InstanceID associations, localized values, policy source, missing/truncated filters and 20s/4MiB limits on Windows VM. No firewall modification, build or test invoked.

Firewall UI source integrated; test filter numeric/range/Any/unknown, profile states, policy source, stale proposal and partial inventory on Windows VM. No compilation/test invocation or policy changes.

Preview diagnostics: fixed IPC command/state/error allowlists, rotating two 2 MiB JSONL files, build ID and OS/architecture, startup/close/panic and frontend error category. No request/response content; no automatic upload. Export JSONL or attach files. Default enabled per session; ZIP and self-test suite deferred. Source only until CI.

2026-12-02 preview run 46855918740 failed: TS2322 in profile-panel.tsx disabled expression (nullable editing ID), rustfmt differences in 24 files, Clippy manual_is_multiple_of in remote/search.rs. Frontend lint/unit tests, Rust workspace tests, native loopback/read-only inventory/trace smokes and experimental helper type-check passed. Native build stopped at frontend type-check, executable artifact skipped. Applied exact rustfmt hunks from CI against verified original context (retained synthetic redaction fixture), explicit boolean conversion and Clippy fix; repeat CI pending. No functional/network policy change.

User preview report: initial two ssh_fingerprint calls failed TCP; two later succeeded; no ssh_connect/ssh_connect_saved or profile creation recorded. Simplified login to IP, port, username, password, Connect then explicit host-key confirmation (no retyping); saved endpoint pin reused, changed pin blocks password. Optional save after successful login, vault password opt-in; settings can save after key confirmation without testing password. Translated SSH errors and allowlisted authentication/TCP refusal/timeout diagnostics. Source helper tests for endpoint-bound key, custom port, known-key conflicts. Real SSH/SFTP acceptance requires user retest. Separate adapt_inventory error recorded, not addressed in this SSH fix.

Owner preview report: SSH login/profile create, PTY open, SFTP list/preview/editor open/transfer completed; terminal exchange returned busy during SFTP. Screenshots show ANSI colors and monospace cell geometry missing in htop/MC. xterm dynamic style CSP exception scoped to style directives only, explicit ANSI palette, visible resize/font refit, F1–F10/Esc buttons, compact file listings/full-width list before preview. No new build or native test. Verify htop color/fullscreen, mc panels/arrows/F1–F10, editor, terminal resize and no CSP style violations in packaged WebView2.

Multi-SSH backend: up to 8 explicit independent connections, per-connection mutex, transfer/search state and UUID routing, connection-scoped terminal and read-only SFTP operations. Disconnect refuses active per-connection jobs. Source not compiled; test two Debian VMs, wrong/stale IDs, close one while other active, per-session jobs and cancellation, no cross-server path routing. Same-connection SFTP and PTY remain serialized.

Multi-SSH UI: independent mounted tabs, per-tab profile/form, session label, explicit disconnect and close disconnected tab, visible new connection and settings controls even while connected. All SFTP listing/preview, terminal open/exchange/close and transfer/search polling/cancel commands carry exact connection ID. No automatic connection after selecting saved profile. Verify concurrent sessions/MC, switch to settings then return, close one session, stale IDs and independent drafts/jobs. No build/test.

Follow-up source review: corrected editor save UUID routing, reject overlapping transfer/search jobs on same session, block regular/terminal operations while registered file job active, worker acquires per-session mutex without racing poll. Added synthetic registry test of exact ID, independent mutexes, stale ID; unrun. Long file jobs still pause same-session terminal, separate SSH sessions remain independent. Compact filename ellipsis retains title tooltip. No build/test.

SSH terminal follow-up source review (2026-12-02): test MC navigation, mouse click/wheel and drag where supported, Shift-selection, raw legacy mouse bytes >=128 without UTF-8 expansion, F1–F10/Esc, Ctrl+C/V remote behavior, Ctrl+Shift+C/V and toolbar clipboard, Cyrillic and bracketed paste, 64 KiB queue rejection, clipboard denied, clipboard prompt pending during session switch/close, resize, idle/active/hidden polling, and two independent SSH tabs. Same-session SFTP still serializes PTY access. No compilation, tests, CI, or live remote actions invoked.

Independent PTY/SFTP transport source: synthetic registry test extended to call actual terminal-operation routing while same-slot SFTP mutex is held, reject same-slot PTY contention and stale IDs, allow other-slot PTY. Frontend error fixture for second transport failure. Tests authored, NOT run. On Windows 11 against authorized Debian VM verify both password and saved-vault login; second handshake host-key mismatch before its auth; second TCP/auth failure leaves no registered connection; terminal open/input/resize/close during long upload/download, search and editor save; cancel file job without dropping MC; repeated disconnect and 8 tabs/16 transports; remote network loss, idle terminal, server connection limits, no persisted credentials. SFTP search/editor/transfer remain mutually exclusive. No build, CI, native login or file operations invoked.

SSH key source tests authored: exclusive password/key method selection, missing method, synthetic OpenSSH envelope, public-key/PPK/truncated/oversized refusal, embedded-NUL passphrase refusal and fixed error translations. Envelope validation is not a cryptographic parser. Tests not run. Native Windows 11 -> Debian acceptance: RSA/Ed25519/ECDSA in supported OpenSSH/PEM encodings, encrypted and unencrypted keys, correct/wrong/empty passphrase, mismatched key and host pin, both transports authenticated, failure on second transport without registered slot, normal password and saved vault login unchanged, saved profile with manual key mode, cancellation and tab switch while reading file, selection clearing, diagnostics redaction. Verify actual ssh2/libssh2/OpenSSL encoding/algorithm support; no key material in fixtures. No CI/build/test/native login invoked.

Recursive SFTP source tests authored for bounded manifest count/depth/bytes, invalid names and scanned size guard, explicit recursive queue plan/duplicates. NOT run. Native VM acceptance: Windows→Debian, Debian→Windows and same-server copies; empty folders/files, nested Cyrillic names, case conflict/invalid Windows component, symlink/junction/special file, missing/changed source, destination root exists and same-server descendant refusal, per-file no-overwrite race, >1 GiB/1000 entries/16 levels, cancellation during scan and transfer, deadline/network loss/uncertain mkdir/cleanup, partial-root warning and queue stop, aggregate bytes/file count and independent PTY. No build/CI/tests or live file operations invoked.

Manual resumable single-file download source tests authored: prefix equality/mismatch/short input, partial name refusal, binding stability across connection UUID changes and differences for source size/mtime/endpoint/pin/path, queue rejection. Tests NOT run. Native VM acceptance: opt-in download, cancel/network loss/process kill, reconnect or restart and manually resume exact paths/name, unchanged source, changed size/mtime or mismatched prefix, wrong server/user/pin/path/name, missing/oversized/symlink partial, zero-byte file and complete prefix, existing final destination, local disk full, timeout during verification, old partial unchanged and retained, repeated resume, no overwrite/hard-link unavailable, default non-resumable behavior, independent PTY. Verify full byte equality with independent fixture hash; no guaranteed bandwidth savings since prefix is re-read; extra disk space required. No CI/build/test/live network/file operation invoked.
