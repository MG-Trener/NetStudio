# NetStudio engineering instructions

Source of truth: [NetStudio_CODEX_SPEC.md](NetStudio_CODEX_SPEC.md), especially §0, §13, §14 and §14.1.
- Work in small reviewable vertical slices; preserve existing files. Update docs/requirements.md, docs/platform-matrix.md and docs/testing.md with actual evidence.
- Use Rust, Tauri 2, React/strict TypeScript, Tokio and SQLite. Local assets only. No Npcap/WinPcap, hidden telemetry, cloud services or mandatory Internet.
- Only explicitly authorized network targets. Never add stealth, credential guessing, arbitrary privileged IPC, or implicit network changes.
- Main process unprivileged. Validate IPC in Rust; typed errors, bounded work, cancellation. Never log/store secrets.
- Use synthetic fixtures, loopback and dedicated VMs. Do not modify developer-machine network/firewall.
- Distinguish implementation, unit-test evidence, native verification, and release readiness. Do not claim unrun checks.
- Run available format, lint, type, unit and native build checks. Document exact commands and outcomes. No E2 until E0/E1 gate.
