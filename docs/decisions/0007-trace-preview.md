# ADR 0007: traceroute and development preview

Status: source committed; CI pending.

Windows tracert with numeric mode and Linux traceroute with numeric mode, one UDP probe per hop. Fixed absolute executable and typed literal IP, maximum 20 hops, 75 s deadline, 64 KiB stdout cap, one active job, cancellation on Stop/exit. No automatic reverse DNS, elevation or remote configuration. Parse numeric hop indices and literal IPs only, preserve observation text (Windows localized output may be lossy), no English-text success inference. Target address observed is not proof of all hops or application availability. No live streaming or persistent trace history yet. CI uploads development binaries after successful checks; unsigned and not offline installers. No E2 before E0/E1 acceptance.
