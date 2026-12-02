# UI-01 — reference desktop workspace

Reference: user-provided NetStudio mockup, 2026-12-02. Dense engineering IDE with dark default visual language, blue selection accents, module-specific icon colors, top workspace toolbar and session tabs, left modules / quick tools / connections, central multi-panel dock, bottom quick tools and honest status. No sample device, packet, SSH or diagnostic data copied into application.

First implementation:
- Four default panels: Network Discovery/TCP probe, Packet Analyzer, Remote Manager, System Diagnostics. Additional tools open as tabs and can be brought into the four-panel viewport.
- Independent close/reopen, reorder by arrow buttons, maximize/restore. Selection stays visible. Keyboard-accessible native controls. On narrow windows panels stack vertically.
- IP calculator, TCP scan, stop, history and settings retain existing Rust IPC; closing panels does not restart a task. Global Stop remains available for running jobs.
- Only panel IDs, order, selection and maximize state are persisted in versioned local WebView storage. No target IPs, credentials, captures or task parameters. Layout recovery never starts networking. Storage failure is shown.
- Fixed local workspace, connection profiles and actual SSH/SFTP, captures, diagnostics, ping etc explicitly planned. No fake connections or readiness claims. RU/EN and theme use existing settings.
- Chosen dependency-free CSS grid + pure typed state rather than adding FlexLayout immediately. Full drag/drop docking, resizable splitters, multiple workspaces, separate simultaneous same-tool sessions, DB-backed per-workspace layout and visual/runtime acceptance remain pending. No new network functionality added.

## UI-02 — owner feedback after first Windows launch

Replace the four interchangeable panes with two stable left context zones (real task status and recent TCP history) plus one full-height right tool, approximately 50/50 of the workspace excluding sidebar. At narrow widths the right tool takes priority. Sidebar is the primary launcher; remove duplicate top tabs and footer tool buttons. Lazy-mount visited tool sessions and hide inactive ones to retain forms/results while switching; no automatic network requests. Migrate v1 local layout to v2 single selected ID. Theme-aware thin scrollbars. Start maximized (normal title bar/taskbar retained), not exclusive fullscreen. No drag/drop in this iteration. Native visual acceptance pending.

## UI-03 — owner correction

No dashboard, history screen, or workspace status panel. Startup is empty; select a tool via left sidebar to fill the entire remaining workspace. Closing returns to empty workspace. Inactive previously visited tools stay mounted but hidden during the current session. No automatic probe launch; global stop for active jobs retained. History is not exposed in the UI; internal SQLite recovery records retained. No build run at owner's request.
