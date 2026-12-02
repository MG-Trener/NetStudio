# Testing and evidence

Initial audit: main contains only README.md and NetStudio_CODEX_SPEC.md. No baseline application or tests existed. Authoring environment: Linux container, Node 22.16.0 available; cargo/rustc and pnpm not available on PATH; GitHub DNS lookup failed. GitHub connector provides repository reads/writes.

Planned checks: cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; pnpm lint; pnpm typecheck; pnpm test; pnpm build; native Tauri build on Windows and Linux. Tests use only synthetic data and localhost. A GitHub Actions job that has not succeeded does not count as verification.

Record command, platform, commit and actual outcome for each check.
