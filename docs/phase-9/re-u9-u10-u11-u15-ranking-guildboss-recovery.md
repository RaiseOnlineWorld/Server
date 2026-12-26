# U9 / U10 / U11 / U15 — clan-ranking, guild-boss, item-recovery-pool socket.io (2026-12-25)

LIVE-UNSERVED U9/U10/U11/U15, recovered **statically** from client Blueprint Kismet bytecode (cue4parse
`kismet`, build-17): `ClanRankings_C`, `Dungeon_C`, `Item-recovery_C`/`Item-RecoveryInfo_C`. Emit =
`SocketIOClient.Emit(<eventName>, <json>)`; replies parse the generic `message` event. No player data (literals
only).

## U9 — `get-clans` (clan ranking list)
Event **`get-clans`** (plural — distinct from the singular `get-clan` of U8). Emit site
`ClanRankings_C:FuncRankEmit`. **Per-emit verification (Phase 6 cross-check):** the request builds **only
`type` = `"ranking"`** (1 SetField, 0 GetField) — it does **NOT send `grade`**. `grade` is a **reply/display**
field (the clan's tier in the ranking row), not a request key. s2c reply carries **`results`**: an array of
clans, each `{ id, name, grade, ranking, total_bp, total_member, max_member, min_level }`. ⇒ `get-clans
{type:"ranking"}` → `message {results:[{id,name,grade,ranking,total_bp,total_member,max_member,min_level}]}`.

## U10 / U11 — `guild-boss` + `guild-boss-control` (from `Dungeon_C`)
The guild-boss events are emitted from the **Dungeon** widget (not ClanSubSystem):
- **`guild-boss`** (U10) — open / query the guild-boss. Keys: **`action`**, **`self`**, **`type`**, **`open`**,
  and the status field **`guild_status`** (open/closed). ⇒ `guild-boss {action, self, type, open}` → status +
  the guild-boss state on the `message` reply.
- **`guild-boss-control`** (U11) — control the fight. Key **`controltype`**, observed value **`"START"`**
  (begins the encounter; `StartTimer` drives the countdown). `guild_status` reflects open/`Closed`, shown per
  **grade** ("CLOSED (Grade {n})" / "START (Grade {n})"). ⇒ `guild-boss-control {controltype:"START", …}` starts
  the guild boss; the reply updates `guild_status`.

## U15 — `item-failed-pool` (distinct event, from `WBP_GiftofReclamation`)
**Correction (peer wire log 2026-12-25):** `item-failed-pool` **is** a distinct client emit, separate from
`item-recovery`. Its emit site is **`WBP_GiftofReclamation`** ("Gift of Reclamation" = the window that reclaims
items lost to failed operations) — not the Item-recovery widget, which is why the ClanSubSystem/Item-recovery
exports missed it. Event **`item-failed-pool`**, keys: **`action`** (observed **`"list"`**), **`character_name`**,
**`item_id`**. s2c reply carries **`results`** (the failed/recoverable pool: one entry per lost item). ⇒ c2s
`item-failed-pool {action:"list", character_name}` → `message {results:[…]}` lists the pool; a reclaim sends
`item-failed-pool {action:…, item_id, character_name}`. Distinct from U14 `item-recovery` (which handles the
already-recoverable `is_claimed` items); `item-failed-pool` is the *failed-operation* pool.

---
Rows: U9 get-clans {type:"ranking"} (only `type` sent; `grade` is a reply field, NOT a request key — Phase 6
verified, emit ClanRankings_C:FuncRankEmit) → results[{id,name,grade,ranking,total_bp,total_member,max_member,
min_level}]. U10 guild-boss {action,self,type,open,guild_status}. U11 guild-boss-control {controltype:"START"}
(grade-based, guild_status). U15 = distinct event `item-failed-pool
{action:"list", character_name, item_id}` → results[] (the failed-operation reclaim pool), emitted from
`WBP_GiftofReclamation`. Evidence: ClanRankings_C / Dungeon_C / Item-recovery_C / WBP_GiftofReclamation kismet
bytecode (build-17 cue4parse) + peer dev-server wire log 2026-12-25. Game data only; no player data, no network addresses, no keys.

**U8-U16 socket.io set now complete:** U8 get-clan family + U12 party-seek + U14 item-recovery (5e4fa8b1f);
U13 teleport-event + U16 pazarMessage (83ad8e50f); U9/U10/U11/U15 (this doc). U3 engine-stock (no ack). Remaining
LIVE-UNSERVED non-socket rows (U4-U7) + the Ghidra rows (P9-185-native, 0x31) are separate.
