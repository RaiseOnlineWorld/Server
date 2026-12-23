# Documentation addresses

Public IPv4 addresses observed while reverse engineering (the official servers, the developer's own
public address) are never written into the repository. Code, tests, catalog facts and documents use the
RFC 5737 documentation ranges instead, with one fixed mapping so that the same server keeps the same
stand-in everywhere:

| Observed | Written as |
|----------|------------|
| official game servers, `/24` | `198.51.100.0/24`, the last octet kept (`.41`, `.42`, `.169`, `.171`, `.173`, `.198`) |
| the development LAN's public address | `203.0.113.6` |

- Loopback, `0.0.0.0`, private LAN addresses (`192.168.x.x`, `10.x.x.x`) and RFC 5737 addresses stay as
  they are.
- File names in the peer repository that embed an official address (for example
  `logs/decoded/official-<address>-<port>-c2s.jsonl`) are written with the stand-in. A test that reads
  such a file finds it by its port, never by its address.
- Capture-derived fixtures carry no observed public address: `ro-pcap` replaces every address with a
  synthetic one of the same shape (`sanitize`, kind `ip_address`).
- Before every push, the privacy scan kept outside the repository is run over the tree to be pushed.
