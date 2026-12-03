# NetStudio

Local network engineering desktop toolkit (Windows-first, Windows 11 x64). **Development preview, not a release.**

Source of truth: [technical specification](NetStudio_CODEX_SPEC.md), with current [Windows-only desktop scope](docs/decisions/0008-windows-first.md). Linux desktop is deferred; remote Debian SSH/SFTP remains planned. [Roadmap](docs/roadmap.md) · [Requirements](docs/requirements.md) · [Platform matrix](docs/platform-matrix.md) · [Testing](docs/testing.md).

## Current slice
Rust/Tauri 2 + React/TypeScript, SQLite migration, a local workspace, RU/EN and theme settings, IPv4/IPv6 calculation, authorized bounded TCP connect probes, cancellation, recent scan history, multi-panel workspace and native ICMP Ping, diagnostics, DNS, RDAP and traceroute. Other modules are explicitly planned. No Npcap or cloud services are intentionally added. CI binary compilation and local native tool smoke tests are documented separately from actual target desktop acceptance. Lockfiles and offline installers remain pending.

## Development
Prerequisites: Rust stable (rustup), Node 22 (at least 22.12), pnpm 10.15.1, Git.
Windows: Visual Studio C++ build tools and WebView2.
Initial dependency provisioning requires Internet. An offline NSIS preview configuration is prepared, but no installer has been built or accepted yet. See [offline preview](docs/offline-preview.md).

```sh
pnpm install --no-frozen-lockfile
pnpm dev
```

From the repository root:
```sh
cargo test -p netstudio-core -p netstudio-application -p netstudio-storage -p netstudio-platform
pnpm lint
pnpm typecheck
pnpm test
pnpm build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
pnpm build:native
```

Native build is currently a binary only (bundling disabled). No background external requests or privileged network changes are implemented. Only scan owned/authorized devices. Use loopback for initial tests.

Ping uses Windows PowerShell/.NET ICMP or Linux iputils-ping. Literal IPs only, finite count or continuous until Stop; last 300 samples in memory, not persisted. Use authorized targets. Native loopback smoke: `cargo test -p netstudio-platform native_loopback -- --ignored`.

System Diagnostics (new source, CI pending): on-demand local interface, TCP/UDP, route and neighbor snapshots. Windows NetTCPIP / PowerShell; Linux iproute2 (ip/ss). PID visibility depends on permissions. No firewall changes or remote inventory. Native smoke: `cargo test -p netstudio-platform native_inventory -- --ignored`.

Extended IP Calculator: compare networks, check membership and split CIDR (exact total, first 256 subnets). DNS Lookup: explicit server IP, A/AAAA/PTR, Linux dig (dnsutils) or Windows Resolve-DnsName. No default resolver or automated external queries; authorization is required. New functionality pending CI.

WHOIS/RDAP (new source): local-only by default; optional one-shot HTTPS lookup via IANA bootstrap and selected registration service, cached summary in SQLite for 24 h (stale marked). Classic TCP/43 WHOIS and manual import are now present in source, pending verification. No automatic refresh; no external queries for classified private/special targets.

Traceroute: Windows tracert (ICMP), Linux traceroute (UDP), authorized literal IP, max 20 hops, 75 s process deadline, Stop supported. Results shown on completion. CI uploads an unsigned Windows x64 development executable only after successful checks. Windows requires WebView2. Existing Linux adapters are retained but not actively validated. Not an installer or a release.

## Test the development preview

See [preview download and acceptance checklist](docs/preview-acceptance.md). Successful Windows CI jobs publish unsigned binaries, SHA-256 manifests and the checked-out source commit; no preview is published for failed jobs.

Windows UI-02: maximized startup, fixed left task/history context, active tool occupies right half, styled scrollbars and no visible console for fixed native adapters. RDAP .kz has an official KazNIC HTTPS fallback when the IANA bootstrap has no eligible service. User retest pending.

Current owner scope: full tool-only workspace; no history/dashboard UI. Builds paused until owner requests combined Windows build. The workflow is manual-only; dispatch via an authorized environment after workflow availability on the default branch is established.

LAN Speed Test (source only): one-shot TCP client/server with a standalone [Debian Python peer](docs/speed-peer.md). Use only an authorized test LAN; no build or native acceptance yet.

Internal diagnostic report remains enabled in all test previews, including the offline installer, by owner request. Export JSONL manually after exercising the tools; no automatic upload. See the offline preview instructions for report scope and retirement gate.
