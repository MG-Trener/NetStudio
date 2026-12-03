# Offline Windows development preview — 1.16a

Source-only preparation. No installer artifact exists from this stage. Windows 11 x64 only; standard-user application; no elevated helper shipped. Owner has paused all builds and CI.

## Build boundary

Use the manual `locked-offline-preview` mode **only after explicit owner authorization**, reviewed committed Cargo.lock and pnpm-lock.yaml, pinned Rust/Node and existing static/native checks. Base Tauri config remains bundle.active=false. Overlay `apps/desktop/src-tauri/tauri.offline-preview.conf.json` chooses NSIS currentUser, x64 target and Evergreen WebView2 offlineInstaller. `pnpm build:offline-preview` is the packaging command, not a substitute for the locked gates. Packaging host may require Internet for the Tauri-managed NSIS/WebView2 installer and dependency acquisition. This is not a fully offline reproducible build environment. Verify the actual embedded WebView2 installer version, Microsoft signature, hash, redistribution and architecture during authorized build review. No minimum-version update/download fallback configured. Runtime can receive normal Microsoft updates when online; no promise to disable system services.

The CI artifact is a development preview, not a signed or accepted release. It includes setup exe, SHA256SUMS.txt, BUILD.txt and this document; signature status is recorded, not a claim of trust. Verify against trusted CI artifact before execution. Do not bypass endpoint security. No helper elevation or native network mutations. Current-user installation does not protect elevated executables from replacement; never ship a privileged helper from this path.

## Target acceptance (all NOT RUN)

- Clean disposable Windows 11 x64 VM; standard user; disconnected network, no Npcap/WinPcap. Verify SHA256 and inspect signature; record OS, installer and WebView2 versions. Test with existing WebView2 and a separately prepared VM lacking the runtime if feasible without damaging Windows. Install, launch, close, relaunch; verify local assets, settings, SQLite, no required external connection or unexpected elevation. Document any runtime prerequisite or installation failure rather than bypassing it.
- Verify offline WHOIS/RDAP cache, local calculator, read-only diagnostics and explicitly authorized isolated LAN/loopback tools. Internet-dependent tools remain opt-in. Test install over earlier preview and uninstall; document user-data retention. Do not remove diagnostic files or customer data silently.
- Review installed files, app manifest, dependency/licenses, Windows runtime requirements and no privileged helper. Validate offline behavior with network disabled; separately inspect outbound traffic in authorized lab when connected. A SHA256 manifest is not code signing.

## Internal diagnostics — retain during testing

Owner decision 2026-12-03: keep the **Diagnostic report** button and logger in every test preview (binary and installer). It is separate from ordinary System Diagnostics / Netstat. Logger is enabled at startup; user can disable per session. After exercising the program, open Diagnostic report → Generate report → Download JSONL. Review locally and manually attach NetStudio-diagnostics.jsonl for analysis. If export fails, review raw files locally before any sharing; raw files are not sanitized exports. No background upload.

Report metadata schema 2 includes source commit, build channel, process session, logging enabled, disk write failure and contention-drop count. Events contain bounded allowlisted command, phase, category, elapsed time, UTC time, build, OS/arch and random session. Rotation retains up to two nominal 2 MiB logs. No IPC args/replies, hostnames/IPs, credentials, paths, raw packets, file content or patient data are intentionally recorded. Polls coalesce by command, asynchronous delivery may fail, lock contention may skip events, rotation discards older data, and abrupt crashes can lose buffered events. A successful IPC response is not native acceptance. Report metadata is for current process; older events may be from previous builds. Review before sharing.

Keep logger until owner expressly requests removal. Future release gate: remove internal diagnostics UI, logger invocation wrapper/events, IPC and startup/panic/exit hooks together; decide whether existing files should be retained or explicitly deleted, and verify no collection/export remains. Do not remove System Diagnostics. No removal implemented now.

References: https://v2.tauri.app/distribute/windows-installer/ ; https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution .

Stage 1.17a: export reconstructs allowlisted events, counts omitted records and marks read failures; review report metadata and do not share raw files without inspection. No test execution.
