# Security review, part B (P9-517)

K277 makes Phase 9 the review phase. P9-517 asks for a security-only review over every surface of all phases. This part
covers the game sockets: zone TCP and UDP (the transport, decode paths, session binding, packet ordering and replay,
rate limits), the gameplay handlers behind them, the social sockets (chat, clan, `clan_http`, `subevent`,
`game_events`, the auction list, item recovery, tickets, companions) and the market with its stalls, hired merchants
and the direct trade (anti-dupe, purchase and listing races, money arithmetic). Part A (login API, web shop, panel,
GM paths, Lua host) is `docs/phase-9/security-review-a.md`.

Read on `phase-9-ahead` at 3c857d303 (2026-12-28), graph first, then each path end to end from the socket to the apply
phase and the database. Four readers took one area each (transport, social, market, zone handlers); every finding
below was checked again against the code. None was tested against a running server.

**Result: one high-severity finding that a decision already accepts (P9-592), one high-severity finding that an older
row already holds (P9-521), three medium, ten low.** No fix was made in this round: neither high finding has a small,
clear fix (one waits for the user, the other for RE8-9 or a user decision on an interim bound), and the rule of this
review is to fix only such findings. Each finding is a row of `docs/phase-9/open-list.md`, section "Security review
(P9-517)", with its attack and its fix.

## Findings

| Row | Severity | Surface | Finding | Where |
|---|---|---|---|---|
| P9-592 | high (accepted, K128, K305 (4)) | chat | A socket from the same public address, with no login, binds as the only matching character by `ClientRegistration` and replaces that player's chat socket: it speaks under the player's name and GM flag and reads the player's whispers and group lines | `crates/ro-social/src/chat/binding.rs:245`; `chat/registrations.rs:236` |
| P9-521 (note) | high (registered gap G-P8-12) | zone movement | Height is never checked and off-mesh moves are only counted: hovering above monsters, passing walls and gates, dropping under maps | `crates/ro-game/src/movement/speed.rs:202`; `zone/tcp_session/movement.rs:241` |
| P9-593 | medium | zone UDP | One spoofed datagram (malformed, or a bad ack history with one of 8 client ids) closes a player's live link before the session, client id and sequence window are checked, and puts a violation on the victim's ladder | `crates/ro-net-ue/src/conn.rs:447-471`; `crates/ro-game/src/instance/tick/players.rs:415-430` |
| P9-594 | medium | auction socket | The `pazarItems` lookup has no per-address budget and no K309 (6) address rule; each request re-reads the character from the database | `crates/ro-social/src/auction/mod.rs:196-198,241-243` |
| P9-595 | medium | clan socket | Item-recovery and ticket events bypass every limiter and hit the database on each request | `crates/ro-social/src/clan/mod.rs:211-228` |
| P9-596 | low | zone UDP | Handshake datagrams from an address without a link have no per-source limit; a RestartResponse scans all links for its cookie | `crates/ro-game/src/zone/endpoint_udp.rs:340-356`; `endpoint_udp/handshake.rs:118-133` |
| P9-597 | low | zone UDP | The global RestartHandshake budget can be used up by many spoofed sources, so real NAT rebinds time out | `crates/ro-net-ue/src/handshake.rs:222-225,300-302` |
| P9-598 | low | zone UDP | A restart moves a live link to any address showing the clear-text cookie (on-path attacker; parity with the fixed-key TCP cipher) | `crates/ro-game/src/zone/endpoint_udp/handshake.rs:118-150` |
| P9-599 | low | zone points | `AllSkillPointPreset` skips the death match and snow war refusal of the single-point path | `crates/ro-game/src/instance/points.rs:243-248` |
| P9-600 | low (protocol limit) | captcha | `Server_ResponseCpt` carries no answer: the captcha is passed by the client's claim | `crates/ro-game/src/instance/policy/captcha.rs:133-156` |
| P9-601 | low (latent) | appearance | The cape bonus kind (king, skin) is stored unchecked; nothing reads it yet | `crates/ro-game/src/appearance.rs:272-275` |
| P9-602 | low | chat | Control characters and line separators pass the chat text check (fake system lines, client-dependent) | `crates/ro-social/src/chat/limit.rs:105-115` |
| P9-603 | low | clan socket | The socket's character is never checked again for recovery, tickets, friends and the board after a voluntary logout | `crates/ro-social/src/clan/mod.rs:218,226` |
| P9-604 | low (defence in depth) | market DB | A sale's INSERT does not check the stored item's flag, expiry or test-shop mark (the buy-order path does) | `crates/ro-db/src/repo/market/commit.rs:191-200` |
| P9-605 | low (defence in depth) | item DB | `pour` joins stacks by item id only (flag, expiry, test-shop mark not compared); the target is always the server's choice | `crates/ro-db/src/repo/pieces.rs:180-196` |

## Fixed in the second round (158548305, 2026-12-28)

Built test-first after the review, on the controller's order; compile-checked through the queue, the tests run in
the next batch on `phase-9-ahead`.

| Row | Fix |
|---|---|
| P9-593 | A live UDP link drops a datagram that does not parse, or whose ack history passes its ack, as a bad packet and counts it; nothing closes before the session id, client id and sequence window are checked; only bad packets faster than a quota in several periods close the link (`ro_net_ue::fault`, the engine's model from RE ed0761d03, guessed values registered), and that close is no violation of the player. A malformed bunch inside a packet that passed the window still closes (its state is half applied) |
| P9-594 | The auction binding has the clan socket's per-address lookup budget and the K309 (6) address rule; each request asks the session alone (`ActorDirectory::session_plays`), with no database read |
| P9-595 | Item recovery and tickets are paced like the clan requests |
| P9-596 (half) | Handshake datagrams of an address without a link have a per-source share; the cookie index for RestartResponse stays open |
| P9-599 | The skill preset is refused in a death match or a snow war |
| P9-602 | Chat text with a control character or a line separator is refused and recorded |
| P9-603 | Item recovery, tickets, friends and the board check the session again at each request |
| P9-604 | A market sale lists only the stored item the game judged: its flag, unexpired, not of the test shop |
| P9-605 | Stacks join only as the same whole item (flag, test shop mark, end, runes); no path that merged unlike stacks was found, the game's planner already uses `stacks_with` |

Still open: P9-592 (user, G8-SEC-Q1), P9-521's interim bound (user, G8-SEC-Q2), P9-597 (the global restart budget,
a K107 value), P9-598 (on-path restart), P9-600 (protocol limit), P9-601 (latent until the cape bonus is wired).

## Checked and sound

**Zone TCP** (`ro-net-tcp`, `zone/tcp_session.rs`, the endpoint):
- The frame codec checks the length against `max_payload_len` (4096) before it reserves; a bad STX, ETX or type closes.
- The handshake needs 0x79 in a type-0 frame and the rate limiter covers handshake frames; plain frames other than the
  zlib envelope are refused (the cipher cannot be skipped), an envelope inside a cipher frame is refused, a second login
  is dropped, the outbound queue is bounded and a full one closes the slow reader.
- The compression envelope: the announced length is at least the threshold, at most 4096 and within the expansion
  ratio; the output is allocated at the announced size; trailing bytes and nesting are refused. No decompression bomb.
- Per-address new-connection rate (/64 for IPv6) and places before the handshake; a handshake and login timeout; the
  identity is checked against the credential; a ticket for another character or endpoint is refused without using it.
- Key, nonce, cipher, `SessionKey` and GuidHash redact their `Debug` and `Display`; no payload is logged; the wire dump
  is refused in production.

**Zone UDP** (`ro-net-ue`, `ro-bitstream`, `zone/endpoint_udp*`, `zone/udp_login.rs`):
- Every bit read is bounds-checked; `read_bytes` checks before it allocates; packed ints are strict; an FString is
  capped (2048) before allocation.
- Handshake cookies are HMAC-SHA1 over time and address with two rotating secrets, compared in constant time; NaN
  timestamps refused; no reply is larger than its request (no amplification).
- Acks are checked against the sent records; the sequence window is enforced; the channel index is bounded; client
  exports and client-opened actor channels are refused; the reliable queue is capped; partial bunches must be
  byte-aligned and are capped; a per-connection receive budget (4 MiB, 16 KiB in the login); 512 control messages per
  bunch; nothing is sent before the client's first packet.
- Replication and RPC headers: the field index is bounded, payload bits are checked against what remains, ObjectRef
  depth is capped, calls per datagram are admitted with a limit (`FloodRate` over it).
- The release profile unwinds and the datagram handling, the login and the instance tick run under `catch_unwind`; no
  client-reachable panic was found.
- GuidHash is a 128-bit random FGuid, single-use, checked against the endpoint and the live TCP admission.

**Gameplay handlers** (`instance/inbound.rs` and the handlers it reaches):
- Every UDP `Server_Gm*` batch checks `is_full_gm(authority)` at each call; the other GM paths check again.
- Item transactions are judged again in the apply phase (owner, locks, inventory, gold with its reserve, one bank-gold
  change at a time, weight); swings and casts check interval, cooldown, MP and the open cast again at apply.
- NPC shop: list membership, count 1 to 9999, exact price with its cap, the server picks the slot; a sale's slot must
  hold the named item, a slot named twice is refused; NPC range through `npc_interaction::gate`.
- Loot: reach on open and take, `claim()` refuses a second take, the slot index is bounded.
- Anvil, rune socket, quests (a pending turn-in blocks a second one), points, daily sign-in (the database refuses a
  second claim), web-shop delivery (HMAC over the order, constant-time), duel (stakes refused), party (leader only),
  gates and channel change: each checked as above. Combat targets come from the server's view with 3D reach.
- No indexing with client values and no plain `+` or `*` on gold, experience or counts was found.

**Social sockets** (`ro-social`, its wiring):
- The listener: per-address connection share and new-connection rate, TLS and header timeouts, write timeout, bounded
  read-ahead; Socket.IO: 16 KiB messages, binary attachments off, WebSocket only, a decode that never panics, query keys
  in std `HashMap` (SipHash, R-SEC-4), payloads logged by shape only.
- Clan handshake: the key is resolved by World, the claimed character id only compared, a per-address lookup budget and
  the K309 (6) address rule; clan actions name only their target, never the actor; ranks judged by the clan owner;
  donations refuse `amount <= 0` and use checked arithmetic; clan shop prices use `checked_mul`.
- Spin board: a waiting request blocks a second one; the database refuses spins past the daily limit.
- Chat routing: sender id, name, nation and GM flag come from World; say lines go only to listed and observed hearers;
  group lines are checked against the speaker's group at each line; per-character, registration and intake limits;
  mutes applied by the server.
- Tickets (ownership in the store), recovery (a buy checked against the server's own list), companions (rate-limited),
  subevent (budget and address rule); `game_events` and the clan HTTP API are stubs with nothing to act on.
- The end of a session closes the verified clan, auction and subevent rooms and the bound chat socket.

**Market, stalls, hired merchants, direct trade**:
- Goods are judged on a bag snapshot and, when the payment arrives, must be identical in the bag (`exactly()`); the
  slots stay locked from the payment to the commit; the bag and gold change only after the commit (R-ARCH-7).
- The last piece, a cancel during a buy and a sweep during a buy are serialised by the market desk per character and
  in the database by `lock_listing` (`FOR UPDATE`), `Locked::check` and conditional `amount_left` updates; the lock
  order has no cycle.
- Proceeds come only from `pay_out` inside the buy or fill transaction; collecting deletes the entry with `RETURNING`.
- An unknown outcome freezes the keys and reads them again; it is never retried.
- Prices are the server's: the client's price must equal the published line and the stored row; the buyer's gold
  change must equal minus price times amount (`MarketRecord::fits`); `checked_mul` and `checked_add` throughout,
  totals capped at `total_max`, tax rounded up and limited to the total, the database refuses a negative balance or one
  above the carry cap.
- Cancel and collect need ownership; buying one's own listing is refused in three places; hired-merchant lines cannot
  be bought from afar.
- One market request per player at a time; the stall waiting list is capped at 16; every send uses `try_send`.
- Direct trade: an offer after one's own confirmation is refused, any change resets both confirmations, both sides are
  planned, locked, committed together and applied after the commit.
- The market and trade passes run in the apply phase; database commits run in spawned tasks or the persistence writer.

**Secrets in logs**: no tracing field in these crates carries a session key, token, GuidHash, cookie or ticket text; the
key types redact themselves (`ro-util::credential`, `ro-social::actor::SessionKey`).

## Not covered

- The TCP XOR cipher's lack of integrity and replay protection is the client's protocol and cannot be fixed on the
  server; P9-598 notes what it means for an on-path attacker.
- Nothing was run against a live server; the medium findings' fixes are to be built test-first.
