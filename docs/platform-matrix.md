# Platform matrix

| Capability | Windows 11 x64 | Debian 13 x64 |
|---|---|---|
| Desktop runtime | planned / not verified | planned / not verified |
| IP calculator | planned | planned |
| TCP connect | planned | planned |
| SQLite + cancellation | planned | planned |
| SSH/SFTP | planned | planned |
| Network changes/firewall | planned | planned |
| Capture | Pktmon file-only planned; live unproven | AF_PACKET planned |
| Offline installer | not verified | not verified |

Windows 10, Debian 12 and Ubuntu 24.04 remain secondary targets. Debian 11 is a remote target, not a guaranteed desktop host. Npcap/WinPcap independence is a release acceptance gate: inspect dependency tree and run clean VM tests.
