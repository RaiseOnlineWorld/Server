# B19 corrections to the R1-R6 client-expected shapes (recordings win) + P11-034 clan-bank

**2026-12-31.** BATCH19-H (docs/phase-11/b19-client-expected-shapes.md, branch phase-11/b19-shapes)
compared sweep-r1-r8-client-expected-shapes.md (19aeb93a8) with the recordings. Per R-PROTO-10 the
**recordings outrank the BP read**. The BP read listed the keys a handler reads but **not which JSON
object each key lives on** — that is where it diverged. Corrections:

## R1 market (pazarMessage) — corrected
- The envelope is `data[] of {PlayerID, ZoneID, UnixTime, MerchantInfo}`; **`PlayerID`/`ZoneID`/
  `UnixTime` sit OUTSIDE `MerchantInfo`** (the BP read wrongly nested them inside). `MerchantInfo` is a
  JSON-object-as-text holding `fPlayerName, ownerPlayerId, spawnLocation, pazarItemler[]{price, items}`
  (+ recorded-but-unread `spawnLocation.rotation/scale3D`, inner `unixTime`).
- **`itemNum` is a JSON number**, not a numeric string (every recorded entry; the client's GetNumberField
  takes both, so nothing breaks).
- **`ClientRefreshAuctionHouse` DOES exist** — it's in the 2026-12-23 class net cache of
  `ModularPlayerCharacter_C` (catalog/builds/2026-12-23/udp/rpcs.toml) and was recorded after an official
  purchase (proxy 2026-12-06, frame 43330). My "no native ClientRefreshAuctionHouse" was wrong. The list
  itself is still the `pazarMessage` GetAllItems reply.
- **`item_ids[]` is NOT part of the pazar list.** It is the `buy-market-blacklist` answer's key on the
  clan socket (`message {event:"buy-market-blacklist", item_ids:[{item_id}]}`), which AuctionHouse_C also
  reads.

## R2 party board (party-seek) — addition
Every list entry also carries **`seek_open`** (the entry's own `party_seek_state`: 1 = leading a party
seeking members, 2 = seeking a party). `jobs` goes as text (client's number read also takes it).

## R4 death/buffs — corrected (my BP read was from another build's numbering)
- **0x11 IS the buff-end on the recordings** (31 official buff ends, each recorded cancel answered within
  0.03 s — catalog/tcp/facts.toml). My "0x11 = stat-pair update" is KO-lineage numbering and is WRONG for
  this build/these recordings. Recordings win.
- **Saved magic on login rides 0x31**, but the recorded 0x31 layout holds only the **two item arrays** —
  **no buff-slot array**. Saved buffs are replayed by **s2c 0x23** after the login burst (6 of 6 official
  logins). (So my "0x31 holds the 15-slot buff array" was wrong.)

## R6 item-link — unchanged conclusion, pinned to the recording
`chat_item_link` = s2c **0x27 sub-op 0x29**; the item fields are at fixed payload offsets (handler
disassembly), one link recorded 2026-12-26. The link is markup inside the 0x27 `body`. (R5 shop/box/
costume and R2 trade stay native TCP/RPC — no JSON to shape — as before.)

## P11-034 clan bank — the still-open specifics (from WBP_ClanBankLog kismet, with objects)
Window `WBP_ClanBankLog` (+ `WBP_ClanBankLogRow`), Socket.IO event **`clan-bank`**:
- **Request** (`CBL_Emit`): `clan-bank {action, filter}`. The **`filter` values are `put` / `take`**
  (CBL_SetFilter compares the filter to "put" and "take" — the deposit/withdraw log filter; absent/other
  = unfiltered). `action` is the page the window asks for.
- **Reply envelope** (`CBL_OnData`, read off the top-level reply object): `type` (== "error" → shows
  `message`), **`action`** (compared to **`logs`** and **`get`**), `message`.
- **Row array key = `results`** (`CBL_FillLogs` → `GetObjectArrayField("results")`); each element (read
  off the row object) has **`item_name`, `character_name`, `text`, `created_at`** (strings). The
  additional row fields the earlier read named (`amount`, `gold`, `kind`, `type`, `is_premium`) are read
  in `WBP_ClanBankLogRow`; a row's **`type`/filter category is the put/take pair** (deposit vs withdraw),
  matching the request filter. So:
  - request `clan-bank {action:("logs"|"get"), filter:("put"|"take"|<unset=all>)}`
  - reply `{type, action:("logs"|"get"), message, results:[{item_name, character_name, text, created_at,
    (+ amount, gold, kind, type=put/take, is_premium in the row widget)}]}`.
  The bank's actual item/gold MOVES answer over the zone (P11-034 wire), not this log socket.

**Supersedes the contradicted parts of 19aeb93a8** (sweep-r1-r8-client-expected-shapes.md), which is
bannered to point here.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
