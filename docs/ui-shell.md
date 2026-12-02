# UI-01 — reference desktop workspace

Reference: user-provided NetStudio mockup, 2026-12-02. Dense engineering IDE with dark default visual language, blue selection accents, module-specific icon colors, top workspace toolbar and session tabs, left modules / quick tools / connections, central multi-panel dock, bottom quick tools and honest status. No sample device, packet, SSH or diagnostic data copied into application.

First implementation:
- Four default panels: Network Discovery/TCP probe, Packet Analyzer, Remote Manager, System Diagnostics. Additional tools open as tabs and can be brought into the four-panel viewport.
- Independent close/reopen, reorder by arrow buttons, maximize/restore. Selection stays visible. Keyboard-accessible native controls. On narrow windows panels stack vertically.
- IP calculator, TCP scan, stop, history and settings retain existing Rust IPC; closing panels does not restart a task. Global Stop remains available for running jobs.
- Only panel IDs, order, selection and maximize state are persisted in versioned local WebView storage. No target IPs, credentials, captures or task parameters. Layout recovery never starts networking. Storage failure is shown.
- Fixed local workspace, connection profiles and actual SSH/SFTP, captures, diagnostics, ping etc explicitly planned. No fake connections or readiness claims. RU/EN and theme use existing settings.
- Chosen dependency-free CSS grid + pure typed state rather than adding FlexLayout immediately. Full drag/drop docking, resizable splitters, multiple workspaces, separate simultaneous same-tool sessions, DB-backed per-workspace layout and visual/runtime acceptance remain pending. No new network functionality added.
