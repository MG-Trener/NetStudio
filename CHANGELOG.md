# NetStudio changelog

## [0.2.0] — Unreleased

- Corrected nullable per-CPU progress value typing found by preview CI 47101286062.

- Corrected Npcap DHCP help text syntax found by preview CI 47099096824.

- SSH monitor: per-logical CPU utilization, topology, process CPU/RSS tables, compact filesystem capacity table and optional Docker overlay mounts; service context menu with guarded actions.

- Compact SSH-client layout with per-tab disconnect, reduced mode navigation, flexible terminal viewport and internal SFTP drag-copy.

- Added isolated SQLite replacement recovery checkpoints and read-only restart inspection; native restoration still disabled.

- Added MOXAWIK-inspired replacement transaction model: original/per-attempt snapshots, exact readback, rollback intent and uncertainty block; native changes still disabled.

- Personal Npcap integration with passive ARP and DHCPv4 OFFER/ACK evidence, mask and router display, without automatic capture or changes to network settings.
- Hide standalone Pktmon, DNS Lookup and IP calculator; retain offline packet analysis and subnet arithmetic.
- UI audit improvements for navigation, validation, task status, network tools and diagnostic reporting.
- Owner-approved compact engineering UI with grouped sidebar navigation; visual acceptance ongoing. MOXAWIK IP adaptation reuse requested; original source access pending.
- Synchronize application version across manifests, window header, installer config and diagnostic report. Retain internal diagnostics.
- No installer, CI or tests executed for this version yet. Do not distribute a personal Npcap package.

## [0.1.0] — Previous test preview

- Windows x64 preview, internal diagnostics, remote manager, network tools and offline installer configuration.
- Control run 47062379209 passed; installer workflow 47067464781 used commit 141caa7. Owner supplied diagnostics from that installed build.
- Native privileged changes and full offline/runtime acceptance remain incomplete.

## Version policy

Numeric SemVer: minor for feature groups, patch for corrections after handoff, major for stable incompatible changes. Unreleased versions can accumulate changes. Never reuse a handed-over version for changed sources. Record full source commit, CI run or local packaging provenance, artifact hashes and actual validation in the handoff record. Run check:version before packaging. Version does not replace commit SHA. No automatic build or release.

## MOXAWIK 0.12.3 static reference recovered

Owner supplied MOXAWIK-0.12.3-Setup-PersonalOffline-x64.exe, SHA-256 dc35bec1767737cdebe3d4091e0b2787b3b1e54224dcedec84ad1949dbb49267. Static LZMA2 decoding of Inno Setup 7.1.1 recovered managed assembly resources including original NetworkConfig.ps1. No executable or script ran. Findings and integration constraints in docs/moxawik-network-reference.md. Original logic uses ActiveStore replacement with original/per-attempt snapshots, GUID binding, DAD checks, per-adapter mutex and restore. Preserve useful transaction semantics, do not copy destructive whole-interface clearing into NetStudio's additional-IP path. Source reference only; actual native implementation and verification remain pending. No build, CI, live network change or binary upload.
