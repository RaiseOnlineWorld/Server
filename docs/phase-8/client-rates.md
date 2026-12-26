# What the official client sends (Phase 8 Task 4)

The base of the network limits. Measured on 2026-12-22 from our own recordings of the official client (the packet captures of the prototype repository, 2026-12-04 to 2026-12-12), with `tshark` and a sliding window over the client's packets. Only times, sizes and ports were read: no address, name or content.

## UDP, one zone connection, client to server

29 zone connections, 6,400 s together; some were recorded through our local proxy. Joins, walking, fighting, the anvil.

| Window | Most datagrams | Most bytes | When |
|---|---:|---:|---|
| 0.1 s | 15 | 3,870 | joins through the local proxy; 7 datagrams otherwise |
| 1 s | 68 | 12,865 | 68 in a join, 61 in fights; the bytes in an anvil session |
| 10 s | 557 | 102,965 | a fight; an anvil session |

- The average of a connection is 2 to 42 datagrams a second, most of them acknowledgements of 13 bytes. The largest datagram is 1,005 bytes.
- 61 in a second is one datagram in each frame at 60 frames a second. A client that draws faster may send more, but only when it has something to acknowledge; not measured.
- The client's own ceiling is the rate it asks for in NMT_Netspeed: 100,000 bytes a second (fact `udp.net_driver.max_client_rate`).
- The longest pauses inside a connection are up to 59 s (loading a level, a window without focus).

**The memory a join needs** (`a_real_join_stays_under_the_receive_budget`): the client's 21 bunches of one captured join carry 2,141 bytes.

## Zone TCP, client to server

16 connections: at most 15 frames and 1,871 bytes in one second, 87 frames and 4,391 bytes in ten; the largest frame is 1,267 bytes. The limits of `[net]` (50 frames and 16 KiB a second, 100 at once) leave three times that and stay as they are.

## Connections of one client

| Listener | Open at once, against the official server | Open at once, through our proxy |
|---|---:|---:|
| zone TCP | 1 | 1 |
| chat and auction (8443 or 8444) | 2 | 4 |
| clan (2096 or 2097) | 1 | 2 |

The client uses the port that s2c 0x35 announces, so one of the two chat ports and one of the two clan ports. It opens chat and clan anew after each zone change. The subevent, clan HTTP and game events ports were not opened in these recordings.

## Not measured

- A client at more than 60 frames a second, and a client in a crowd of several hundred players.
- A carrier's network with real stalls; the tests use the busiest second above and stalls of 3 and 10 s.
