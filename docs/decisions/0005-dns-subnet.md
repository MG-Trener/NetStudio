# ADR 0005: DNS and extended CIDR tools

Status: source committed, CI and native acceptance pending.

DNS uses explicit unicast resolver IP and explicit per-query approval. No automatic/default public resolver, no shell interpolation, no LLMNR fallback, no user .digrc. Windows Resolve-DnsName (DnsOnly, NoHostsFile, absolute name); Linux dig with bounded retry/time. Fixed args or environment variables, 20 s adapter timeout, 4 MiB stdout cap, maximum 256 rows, one active lookup. DNS-only is not an Internet egress sandbox: selected resolver can forward queries externally, disclosed in UI. Standard DNS is not encrypted/authenticated by this tool. Linux nonzero dig exit returns an adapter error; Windows unexpected errors remain QUERY_FAILED. No caching, DNSSEC validation, IDNA conversion, system resolver autodetection or custom port. Source docs: https://learn.microsoft.com/en-us/powershell/module/dnsclient/resolve-dnsname and BIND dig manual. Actual local DNS-server smoke tests pending.

IP subnet operations reuse core calculation, use integer arithmetic including IPv6 /0, compare networks by family, and split into at most 256 displayed subnets with exact decimal total. No networking. Rust tests cover edges and subdivision invariants. No export or paging past first 256 yet.
