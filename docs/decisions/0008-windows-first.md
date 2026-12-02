# ADR 0008 — Windows-first desktop scope

Status: accepted by project owner, 2026-12-02.

The owner's instruction is to develop the application for launch under Windows only for now. Windows 11 x64 is the active desktop target; CI uses Windows Server 2022 x64. Linux desktop CI, distribution and acceptance are deferred, not removed permanently. Existing Linux-specific Rust adapters and source are retained; no guarantee is made that future changes will compile or run on Linux until its CI is restored.

This scope applies to the **host running NetStudio**, not to systems it manages. SSH/SFTP, Debian remote file manager, remote diagnostics and authorized remote administration remain in scope for later stages, including Debian 11–13 remote hosts. Future Linux-specific local capture and local network configuration are deferred with the Linux desktop.

Windows-only first-slice gate: actual Windows 11 runtime/visual smoke, existing functional/security checks, and documented offline packaging gap. Do not bypass failing tests or begin E2 before first-slice acceptance. Original specification remains the long-term baseline; this ADR and the owner-approved scope note in AGENTS.md override its dual-desktop delivery requirement for the current milestone.

No change to stack, local-first design, Npcap independence or security requirements. Re-enable Linux CI and revalidate before claiming Linux desktop support.
