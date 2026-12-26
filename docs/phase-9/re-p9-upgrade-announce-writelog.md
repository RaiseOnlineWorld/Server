# Batch 1f — upgrade announces are Socket.IO (NOT zone TCP 0x27) + the write_log carrier (2026-12-25)

**Correction (user, 2026-12-25):** the item-upgrade announcements (K310 "+9", K328 "Epic/Unique +7",
P9-177 rare result) ride the **Socket.IO socket, like chat messages — NOT the zone TCP**. They are
therefore **not decodable from a raw pcap**; 1f is dropped from the pcap pass and will be caught by the
Socket.IO proxy-record session. This supersedes the "ride TCP s2c 0x27 write_log" line in
re-official-1701-session-decode-all.md (7b93261c0) — that was wrong for upgrade announces.

## What the zone-TCP 0x27 write_log actually is (incidental finding)
While checking, walk-tcp did decode a zone-TCP broadcast-log carrier that is NOT the upgrade announce:
- **s2c 0x27/0x15 `write_log_from_server`** = `{ message_type: enum (ErrorMsg, PartyDecline, …),
  log_text: Utf8String (server-formatted, shown as a char-count only), system_message_type: u8,
  reset_pvp: bool, log_window_type_group: u8 (1 main, 2 system, 3 party) }`.
  In session-1 these were error messages (`ErrorMsg`, windows 1/2) and one `PartyDecline` (window 3) —
  i.e. the error/party notice path, not item-upgrade announces.
- Sibling 0x27 sub-opcodes: 0x06 `party_membership_set`, 0x30 `party_seeking_set`.

So the zone TCP write_log carries error/party notices; the item-upgrade global announces are Socket.IO.

## Status
1f (upgrade announces): moved to the Socket.IO proxy-record pass (TLS, not in the pcap). The write_log
carrier above is documented for the record and the earlier TCP-0x27 assumption is corrected.
