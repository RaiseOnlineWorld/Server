# Phase-9 clan socket keys/events from client kismet (2026-12-24)

Offline BP-bytecode (kismet) pass over the clan Blueprints (`cue4parse-export kismet "Clan"`, build-17
PAKs, 25k statements). Confirms the clan Socket.IO event names and the JSON payload keys the **client**
emits/reads — moving P9-038 / P9-040 from "guessed / recording-only" to client-confirmed. No player data.

## P9-038 (P6-R2) — clan socket events the client uses [client-confirmed]
The clan BPs reference these Socket.IO event names as string literals (occurrence count in the kismet):
`get-clan` (22), `building-upgrade` (20), `get-clans` (8), `get-requests` (6), `update-clan` (4),
`get-members` (4), `clan-bank` (4). ⇒ the client's clan window talks to the clan socket via
**`get-clan` / `get-clans` / `get-requests` / `get-members` / `update-clan` / `clan-bank` /
`building-upgrade`** — these are the real event names (superseding the older guessed `Server_*` names). The
old guesses `clan-logs` / `invite` do **not** appear as literals in the clan BPs (clan-log rows ride the
`clan-bank`/`update` payloads; invites go through the TCP-0x27 party/clan-invite path, not a socket event).

## P9-040 (P6-R4) — clan-object payload keys the client reads [client-confirmed]
The clan BPs read these JSON keys off the socket payloads (literal counts; TitleCase and lower_case
variants both occur because the client reads some via the raw key and some via a helper):
`Status`/`status` (298/18), `Nation`/`nation` (210/2), `grade`/`Grade` (58/6), `Points`/`points` (44/2),
`Total_price`/`total_price` (42/12), `Notice` (42), `CapeInitCapeList` (42), `requirements` (10),
`Members`/`members` (8/4), `ranking` (6), `RequestID`/`request_id` (6/2), `premium` (4), `clan_id` (4),
`leader`/`Leader` (2/2), `clan_name` (2), `is_free` (2), `alliance` (2).
⇒ of P6-R4's asked keys, **`status`, `ranking`, `points`, `requirements`, `total_price`, `is_free`** are
**confirmed read by the client** (no longer guessed); plus `members`, `clan_id`, `clan_name`, `leader`,
`nation`, `premium`, `alliance`, `grade`, `request_id`, `Notice`, `CapeInitCapeList`. The still-unseen
asked keys `member_slot`, `attack`, `shield`, `last_login_str` are **not read by the clan window BP** — they
belong to the clan-WAR/economy payloads (the `building-upgrade` / war widget) or are server-only, so they
stay recording-domain (the client here doesn't consume them).

## Ticks against existing committed RE (already answered)
- **P9-042 (P6-R6)** — `ClinetGetGuildMemberInfo` Points / ClanPointFund / Flag: already answered in
  `docs/phase-4/re-p6-clan-structs-rights.md` — `Points`=clan points (ClansDataStruct @0x3C),
  `ClanPointFund`=clan point fund @0x40 (separate pool), `Flag`=clan grade `EClanTypeFlag`
  (None0/Training1/Promoted2/Accredited5..1=3..7/Royal5..1=8..12). ✓ answered.
- **P9-043 (P6-R7)** — assistant rights: already answered there — `ECLANYETKI` {Leader 0, Assistant 1,
  Member 2, NONE 3}; the three `ViceChief_1/2/3` ids are the assistants; the window enables assistant
  actions for rank ≤ 1. ✓ answered.

## Still open (not client-static)
- **P9-039 (P6-R3)** — after a join/leave/found, does the client need a new `handshake_login` or does TCP
  0x27/0x17 refresh the window? = wire behaviour → a live test on our server (game currently closed) or a
  capture.
- **P9-041 (P6-R5)** — `Server_ClanNameChangeRequest` item consumed + result codes, and
  `Client_UpdateClanNoticeError.errCode`: `errCode` is a plain int set server-side (no reflected
  `EClanNoticeError` enum), so the code meanings are server/recording-domain; the consumed item is a live
  read (game closed). → pending live/recording.

---
Rows ticked: P9-038 (client events+keys confirmed), P9-040 (asked keys confirmed client-read), P9-042/043
(cite `re-p6-clan-structs-rights.md`). P9-039/P9-041 pending live/recording. Evidence: kismet of the clan
BPs (build-17 PAKs). Socket event/key names are game data; no network addresses, no player data, no keys.
