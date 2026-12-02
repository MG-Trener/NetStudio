# Testing and evidence

Initial audit: main contains only README.md and NetStudio_CODEX_SPEC.md. No baseline application or tests existed.
Authoring environment: Linux container, Node 22.16.0 and global tsc available; cargo/rustc and pnpm unavailable on PATH; GitHub DNS lookup failed (git ls-remote). GitHub connector provides repository reads/writes.

Added source-level Rust tests for IPv4/IPv6 boundaries, invalid inputs, scan scope, localhost listener, cancellation and SQLite fresh migration/recovery. Added Vitest input bounds tests. No dependency-backed tests or builds have run in the authoring environment. Do not report them as passed.

Outstanding: cargo fmt (source not yet rustfmt-verified), clippy/test/build, pnpm lint/typecheck/test/build, lockfiles, license/security scans, runtime smoke on Windows 11 and Debian 13, offline install/egress, running cancellation and controlled refused/timeout acceptance. CI runners do not substitute for clean target VM tests.
