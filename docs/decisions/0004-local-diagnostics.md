# ADR 0004: local read-only inventory

Status: proposed, source committed; CI pending.

Windows uses fixed PowerShell NetTCPIP scripts, Linux fixed absolute iproute2 executables, JSON for ip/PowerShell and bounded numeric ss columns. No arbitrary commands, remote queries, elevation or configuration writes. One in-flight request, 20 s timeout per child, 4 MiB output cap per child, 5000 returned rows and 100-row pages. Unknown owner/MAC and unavailable values remain null/empty. Linux DNS per-interface and DHCP are not implemented; main route tables only. Windows UDP endpoint inventory does not show remote UDP peers. Local snapshots are not persisted or exported; refresh explicitly requested. Actual target OS smoke, richer error categorization, structured Linux socket ownership, diff/export and policy routes remain pending.
