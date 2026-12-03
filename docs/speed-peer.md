# Debian one-shot Speed Test (NST1)

Status: source added, not yet executed or verified on Debian 11/12/13 or Windows 11. Python 3.9+ standard library only. Python must already be installed; no package install, root, daemon, systemd service, SSH automation, or changes to firewall/routing are required by the script.

## Manual use in an authorized lab

Copy only `tools/speed-peer/speed_peer.py` to a disposable test Debian host, for example through NetStudio SFTP after the build is validated. Use real **private IPv4 addresses** of the server and Windows client. The addresses below are examples, not confirmed hosts.

```bash
python3 speed_peer.py --bind 192.168.50.3 --peer 192.168.50.106 --port 55201 --authorize
```

Run as an ordinary user. The server prints its endpoint and fresh one-time UUID. Within the 60-second total lifetime, enter the server IP, port and printed code in NetStudio → Speed Test → Client. Select Upload (Windows → Debian) or Download (Debian → Windows), and 8, 32 or 128 MiB. Optionally select the actual Windows source IP. Start once. For another direction or size, start a new peer and use its new code. Ctrl+C stops the peer; EOF, timeout, unexpected source IP, invalid code or protocol also terminate the attempt. An unreachable or blocked port is not permission to modify a production firewall. The script makes no network configuration changes. Do not run this load test on a production LIS or analyzer network without explicit approval and a suitable maintenance window.

## Wire contract v1

All integers unsigned, network byte order. TCP only, single stream. Client sends 29 bytes: ASCII NST1 (4), UUID raw bytes (16), direction (1: 0 upload / 1 download relative to Windows client), requested bytes (8). Server validates allowed peer IP, exact UUID, direction and exact volume in {8,32,128} MiB. Server replies ASCII OK (2), then the designated sender writes exactly the requested volume of synthetic data. Receiver returns 16-byte receipt: received count (8) and monotonic receiver elapsed microseconds (8), positive and at most 60 million. Sender reports throughput based on receiver receipt; Mbps = bytes × 8 / microseconds. Receipt is peer-reported, not independently authenticated. No TLS: code is visible on the wire and is not strong identity authentication. Only trusted authorized lab segments. One attempt consumes the listener even if rejected; no automatic restart. Total absolute deadline 60 s on Debian, header/ACK at most 5 s after accept, client total 30 s. Individual I/O calls use remaining deadline. No file payloads, no saved results, 64 KiB chunks, no external endpoints or UDP. Bind defaults to loopback; loopback measures local software throughput, not physical LAN.

Fixture UUID 00112233-4455-6677-8899-aabbccddeeff, download, 8 MiB:
```text
4e53543100112233445566778899aabbccddeeff010000000000800000
```

## Future authorized verification

From repo root: `python3 -m unittest discover -s tools/speed-peer -p 'test_*.py'`. Tests cover fixed header, invalid scope/volume, deadlines, receipt and local socket pair in both directions; source written only. Then on isolated Windows/Debian VMs compare measurements both directions, interrupt mid-test, expire idle server, reject wrong IP/code/volume, verify no listener after termination and no egress beyond selected peer. Record versions and evidence. This is not an iperf3-compatible server or a full line-rate/UDP benchmark.

For a paced Debian download, add `--rate-mbps 50`, `100` (default), `250`, `500`, or `0` (unlimited, explicit lab use). This controls local sends only; client upload is controlled in NetStudio. Pacing is approximate application-level throttling, not a firewall or physical link cap. Older NST1 clients remain wire-compatible. A low cap and large volume can exceed the existing deadline.
