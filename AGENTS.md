# NetStudio engineering instructions

Source of truth: [NetStudio_CODEX_SPEC.md](NetStudio_CODEX_SPEC.md), especially §0, §13, §14 and §14.1. Active scope override: [ADR 0008 — Windows-first](docs/decisions/0008-windows-first.md).
- Owner decision 2026-12-02: Windows 11 x64 is the only current desktop delivery target. Windows-only CI and acceptance; defer Linux desktop builds without deleting existing adapters. Keep Debian 11–13 remote SSH/SFTP and administration in scope.
- Work in small reviewable vertical slices; preserve existing files. Update docs/requirements.md, docs/platform-matrix.md and docs/testing.md with actual evidence.
- Use Rust, Tauri 2, React/strict TypeScript, Tokio and SQLite. Local assets only. No WinPcap fallback, hidden telemetry, cloud services or mandatory Internet. Owner override 2026-12-03: Npcap is now allowed for private Windows use; use the installed driver through its API, no third-party redistribution or silent free-edition install.
- Only explicitly authorized network targets. Never add stealth, credential guessing, arbitrary privileged IPC, or implicit network changes.
- Main process unprivileged. Validate IPC in Rust; typed errors, bounded work, cancellation. Never log/store secrets.
- Use synthetic fixtures, loopback and dedicated VMs. Do not modify developer-machine network/firewall.
- Distinguish implementation, unit-test evidence, native verification, and release readiness. Do not claim unrun checks.
- Run available format, lint, type, unit and native build checks. Document exact commands and outcomes. No E2 until E0/E1 gate.

- Owner decision 2026-12-02 (UI-03): only one selected tool in the whole workspace; no history/dashboard UI. Keep internal job lifecycle storage for recovery, not a user-facing history. Start with empty workspace.
- Owner decision 2026-12-02: pause automatic CI and all build invocations until the owner requests a build after tool implementation. Manual workflow only. Continue source implementation of subsequent stages without claiming acceptance; E0/E1 runtime acceptance remains outstanding, final release gates unchanged. This supersedes the earlier prohibition on authoring E2 before the next build, not the verification requirements.

- Owner 2026-12-02: WinSCP-like saved SSH profiles and optional saved passwords are explicitly approved; no plaintext secrets in DB, logs, frontend persistence or repository. Use Windows native credential vault only, not custom reversible encoding.

- Owner 2026-12-02 explicitly authorizes Windows preview build with diagnostic report and CI fixes. No live network/firewall mutation or merge to main.

- Owner 2026-12-02: pause all builds and automatic CI again. Continue source changes only until explicit new build request. Multiple independent SSH connections/tabs within the Remote Manager are now approved; global workspace remains one selected tool, no history/dashboard.

- Owner feedback 2026-12-03: pause all builds and CI again. Remove repetitive confirmations for explicitly started routine read-only checks and non-overwriting file operations; the Start/Create/Transfer button confirms the selected operation. Preserve target validation, no implicit probing, SSH host-key verification, and destructive/privileged operation safeguards. Place saved profiles entirely inside Remote Manager; unify network/port scanner and diagnostics/Netstat navigation. No network configuration changes during development.

- Owner decision 2026-12-03: retain the internal Diagnostic report tool and local JSONL export in all upcoming test/preview builds, including the offline installer. The owner will manually provide reports for analysis. No automatic upload or collection of secrets, medical data, file contents or network targets. Remove internal diagnostics only after an explicit later owner decision; keep ordinary System Diagnostics separate. Build/CI pause remains in force.

- Owner decision 2026-12-03: continue source audit and authorize one control build for practical installation/testing. Preserve internal diagnostic export. No merge to main, persistent automatic CI, real network/firewall changes or privileged helper activation. Dependency review and acceptance gates remain; a one-shot candidate validation branch may resolve and test locks without treating an unreviewed candidate as an installable release.

- Owner scope override: hide standalone IP Calculator, DNS Lookup and Pktmon from navigation, preserve internal subnet arithmetic and offline packet analyzer. Prioritize unknown-subnet discovery using Npcap on an explicitly selected physical interface. Personal local installer may incorporate the owner's original signed driver installer only for their own licensed use; never commit/upload the Npcap binary or publish such packages. No automatic capture, packet injection, IP/DHCP/route/firewall change or silent driver installation. Keep internal diagnostic report. Source-only until owner requests next build.
