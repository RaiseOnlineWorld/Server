# U8 / U12 / U14 — clan + party-seek + item-recovery socket.io events (2026-12-25)

LIVE-UNSERVED U8/U12/U14. Recovered **statically** from the client Blueprint **`ClanSubSystem_C`** Kismet
bytecode (cue4parse `kismet` export, build-17). The emit pattern is `SocketIOClient_Clan.Emit(<eventName>,
<jsonStruct>)` — each event is an `EX_StringConst` first arg to the SocketIOClient `Emit`. Reply parsing rides
the generic `message` event (see the handshake shape in re-u13-u16). No player data (code literals only).

## The clan socket event family (event-name literals, all via `SocketIOClient_Clan`)
`ClanSubSystem_C` emits a full clan CRUD over socket.io:
- **`get-clan`** (U8) — read a clan's data. (The wire-log "self=dungeon" is one request variant; the subsystem
  also drives the clan panel.)
- **`get-clan-balances`** — clan funds/points.
- **`get-members`** — member list (also seen c2s in the capture).
- **`get-requests`** — pending join requests.
- **`get-warehouse`** — clan storage.
- **`join-clan`** / **`quit-clan`** — join / leave.
- **`update-clan`** / **`update-member`** — edit clan settings / a member's role.
- **`nation-change`** — clan nation change.
- **`party-seek`** (U12) — party finder (below).
- **`item-recovery`** (U14) — item recovery (below).

### Request JSON key vocabulary (the EX_StringConst keys the structs build)
Clan settings/create: **`application_type`**, **`description`**, **`requirements`**, **`min_level`**,
**`max_level`**, **`min_point`**, **`role`**. List/paging: **`page`**, **`limit`**, **`list`**, **`my_list`**,
**`next`**, **`current`**. Identity/op: **`id`**, **`character_id`**, **`hash`**, **`action`**, **`kingdom`**.
Warehouse: **`deposit`**, **`price`**, **`quantity`**. Member ops (as `action` values): **`invite`**,
**`kick`**, **`join`**, **`joined`**, **`participants`**. Clan building (as `action` values): **`building`**,
**`building-upgrade`**, **`jobs`**, **`active`**.

**Per-emit verification (Phase 6 cross-check, 2026-12-25)** — traced the SetField chain feeding each emit, not
the pooled vocabulary above:
- **`update-clan`** (emit site `ClanSubSystem_C:NewFunction`) builds exactly **`application_type`,
  `description`, `requirements`, `min_level`, `min_point`** (6 SetField nodes, 0 GetField). It does **NOT send
  `max_level`** — that confirms Phase 6 `re-clan.md`; `max_level` / `max_member` / `grade` appear in the file
  only as **reply/display** fields (the clan's shown level range & tier), not request keys. `role` belongs to
  **`update-member`**, not `update-clan`.
- `list` events → `page`/`limit`; warehouse → `deposit`/`price`/`quantity`/`hash`.

## U12 — `party-seek` (party finder)
Event **`party-seek`** on the clan socket. The UI label is "Adam Aranıyor" (TR "Looking for members"). Keys seen
in the family: `list` / `my_list` / `new` (the wire-log "party-seek new" = create a seek), `active`,
`participants`, `role`, `page`. ⇒ c2s `party-seek {action: new|list|my_list|…, …}`; the reply rides the generic
`message` event with the seek list.

## U14 — `item-recovery`
Event **`item-recovery`** (also the `Item-recovery_C` widget, driven from `ClanSubSystem`/MainMenu). The widget
funcs `RecoveryClearItems` / `RecoveryShowLoadingCircular` gate the UI; the emit carries the recovery request
(the recoverable-item pool request). Keys: the identity/paging set above. Reply = the recoverable items, parsed
on the generic `message` handler.

## Still open (separate BPs — next tick)
- **U9 get-clans (type=ranking)** — not in ClanSubSystem (which emits singular `get-clan`); the ranking list is
  the **`ClanRankings_C`** widget → export its kismet.
- **U10/U11 guild-boss / guild-boss-control** — not in ClanSubSystem; a separate guild-boss widget/subsystem.
- **U15 item-failed-pool** — not seen here; likely the Item-recovery failed-pool sub-request → check
  `Item-RecoveryInfo_C`.

---
Rows: U8 get-clan (+ full clan family: get-clan-balances/get-members/get-requests/get-warehouse/join-clan/
quit-clan/update-clan/update-member/nation-change) via `SocketIOClient_Clan.Emit`; key vocab = application_type/
description/requirements/min_level/min_point (update-clan; max_level/grade are reply fields, NOT sent — Phase 6
verified)/role(update-member)/page/limit/id/character_id/hash/action/deposit/price/
quantity. U12 party-seek (action new|list|my_list…). U14 item-recovery. U9/U10/U11/U15 need ClanRankings_C /
guild-boss / Item-RecoveryInfo_C kismet (next tick). Evidence: `ClanSubSystem_C` kismet bytecode (build-17
cue4parse). Game data only; no player data, no network addresses, no keys.
