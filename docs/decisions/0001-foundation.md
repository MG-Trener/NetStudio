# ADR 0001 — Initial foundation

Status: proposed / in implementation.

- Keep the existing spec filename rather than duplicate or rename it.
- Use a small Cargo workspace and add feature crates as needed.
- Keep changes in a dedicated branch and draft PR until native tests are evidenced.
- No helper, capture, privileged operations or cloud backend in this slice.
- Dependency choices are provisional until lockfiles and cross-platform CI/license review are available.
- Open decisions: offline WebView2/Linux packaging; privileged helper rollback; Pktmon live support; OUI and DB driver licensing; product naming. See specification §16.
