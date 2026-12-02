# E0/E1 development preview acceptance

Status: open. Active desktop target: Windows 11 x64 only. Windows Server 2022 CI is not actual Windows 11 acceptance. Linux desktop acceptance is deferred per ADR 0008; Debian remote-server support remains planned. Owner permits E2+ source development before combined build; acceptance gates remain open.

## Obtain the preview

1. Open https://github.com/MG-Trener/NetStudio/actions and select Foundation CI (Windows) for the desired commit in development/e0-foundation.
2. Wait for a successful Windows job. Under Artifacts download netstudio-windows-x64-dev. GitHub may require sign-in. No artifact is promised for failed or still-running jobs.
3. Extract ZIP. Check BUILD.txt for source commit (PR merge checkout may differ from PR head). Compare SHA-256 with SHA256SUMS.txt. A matching hash verifies integrity, not publisher signature.
4. Windows requires WebView2 runtime; binary is unsigned, not an installer. Run as ordinary user. Do not disable OS security settings. Use a disposable VM or authorized lab host.

Windows PowerShell:
```powershell
Get-FileHash .\netstudio-desktop.exe -Algorithm SHA256
.\netstudio-desktop.exe
```

## First-slice checklist

Record each item as PASS / FAIL / BLOCKED / NOT RUN, OS/version, artifact commit and evidence. Redact addresses, credentials and patient information from screenshots/logs. Do not test on production clinical systems.

| ID | Check | Expected result | Windows 11 |
|---|---|---|---|
| P01 | Start, resize, restart as standard user | Starts maximized, UI visible; no flashing console windows during launch or tools; no privilege prompt or Npcap requirement | NOT RUN |
| P02 | Switch tools from sidebar, RU/EN, themes | Empty on startup; selected tool fills all workspace, no dashboard/history, styled scrollbars, settings survive restart; planned panels labeled | NOT RUN |
| P03 | IP calculator 192.168.50.106/24, /31, ::/0; split /26 | Correct network, boundaries, exact counts; bounded output | NOT RUN |
| P04 | Local controlled TCP listener; then stop listener | Open then Refused where OS reports refusal; use 3000 ms for closed-port check, preserve Timeout if deadline expires | NOT RUN |
| P05 | Stop an active bounded authorized scan | Stops scheduling; UI responsive; terminal job state saved internally | NOT RUN |
| P06 | ICMP 127.0.0.1, continuous Stop and close pane | Replies/statistics; explicit stop, no automatic restart | NOT RUN |
| P07 | Refresh interfaces, Netstat, routes, neighbors | Real local data; unknown PID/MAC remains unknown | NOT RUN |
| P08 | DNS A/AAAA/PTR against a controlled DNS fixture | Expected answers and error states; no default public server | NOT RUN |
| P09 | RDAP private IP, uncached offline query | No external request; local classification or no data | NOT RUN |
| P10 | Optional authorized public RDAP, then offline | Correct registry source, cached summary with TTL | NOT RUN |
| P11 | Trace 127.0.0.1, stop authorized test | Numeric hops and RTT / missing measurements; no garbled console text; cancellation; no automatic reverse DNS | NOT RUN |
| P12 | Restart without external Internet, monitor egress | Local tools work with preinstalled runtime; no spontaneous external network traffic | NOT RUN |
| P13 | SQLite v1 to v2 upgrade and interrupted job | Data retained, interrupted scan never restarts | NOT RUN |
| P14 | Clean OS offline installation without Npcap | Requires future offline package; currently blocked | BLOCKED |

This preview does not establish AT-01 offline installation (AT-02 Linux desktop deferred) or AT-15 packaging compliance. Remaining gates: pinned lockfiles, dependency/license review, controlled timeout, source-interface binding, workspace CRUD, partial DHCP/DNS visibility, visual and runtime smoke on Windows 11. Do not claim full E0/E1 completion until open items are dispositioned and first-slice evidence is reviewed.
