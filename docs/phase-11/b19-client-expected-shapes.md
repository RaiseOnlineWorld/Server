# Phase 11 BATCH19-H: our replies against the client-expected record shapes

Branch `phase-11/b19-shapes` (2026-12-31). The RE peer read the client's inbound handlers of the build of 2026-12-23
(`docs/phase-11/sweep-r1-r8-client-expected-shapes.md` on phase-4-item, "the BP read" below) and the request shapes of
the clan socket (P11-091, RE `ed81c7d1b`, `docs/phase-11/re-p11-tranche-091-093-104-105-111.md`). This file compares
each shape with what the server sends and records what changed and what stays open.

**How far the BP read goes.** It lists the keys a handler reads (the first text argument of each `Get*Field` call) but
not the JSON object each read is made on. Where an earlier read with object levels (`docs/phase-6/re-market.md`,
`re-party.md`, `re-clan.md`) or an official recording places a key, that placement stands. An official recording
outranks both.

## R1 market (`pazarMessage`)

No change. The official auction socket logs (2026-12-06 and 2026-12-10, four files with entries) have exactly our
shape: `data[]` of `{PlayerID, ZoneID, UnixTime, MerchantInfo}` with `MerchantInfo` a JSON object as text holding
`fPlayerName`, `ownerPlayerId`, `spawnLocation`, `pazarItemler[]{price, items}` (the BP read puts `PlayerID`, `ZoneID`
and `UnixTime` inside `MerchantInfo`; the recording has them outside). The recording also has `spawnLocation.rotation`,
`spawnLocation.scale3D` and an inner `unixTime`, which no handler reads; we leave them out.

Corrections of the BP read:

- **`itemNum` is a JSON number**, not a numeric text: every recorded entry has a number. The client's own
  `GetNumberField` takes both, so nothing breaks either way; the test `the_json_types_are_the_official_servers`
  (`ro_social::auction::wire`) pins the recorded types of every value.
- **`ClientRefreshAuctionHouse` exists.** It is in the class net cache of `ModularPlayerCharacter_C` of the build of
  2026-12-23 (`catalog/builds/2026-12-23/udp/rpcs.toml`) and was recorded after an official purchase (proxy recording
  of 2026-12-06, frame 43330, `docs/phase-11/sweep-market-p11-029.md`; sweep A). Our purchase keeps sending it. The
  list itself is the `pazarMessage` `GetAllItems` reply, as before.
- **`item_ids[]` is not part of the list.** No recorded `pazarMessage` has it. It is the key of the
  `buy-market-blacklist` answer on the clan socket (`message {event: "buy-market-blacklist", item_ids: [{item_id}]}`),
  which `AuctionHouse_C` reads too; that answer is built since Phase 6.

## R2 party board (`party-seek`)

Changed: every entry of a page (`party-message {action: "list"}`) now carries **`seek_open`**, the entry's own state as
`party_seek_state` tells the own one (1 it leads a party and looks for members, 2 it looks for a party). The read of
2026-12-04 did not list it; the read of 2026-12-23 does. Which object the read is made on and what the window does
with it are not read, so the value is `guessed` (`guessed-values-batch19-shapes.md`). The other 16 keys and their types
already matched; `jobs` goes as text, which the client's number read also takes.

The board stays in memory (`ro_game::social::finder`, K171): it needs no table.

Trade and the party frame are native (TCP 0x25, 0x81, RPCs): no JSON record, nothing to compare here.

## R3 clan bank and treasury

- **`get-clan-balances`**: matches (`total_cash`, `total_price`, `total_bp`, `total_action_point` as texts).
- **`get-warehouse`** (the BP read files it under `store`): matches (`id` number, `resource_id` number, which the
  client's number read takes, `resource_quantity` text, `type` `item`; `warehouse_slot` stays top level as
  `re-clan.md` placed it).
- **`deposit`**: matches (`action_type`).
- **`store {action: "history"}`, still unanswered.** The BP read gives the row keys of the donation log (`created_at`,
  `value`, `field`, `character_name`, all texts), but neither the envelope (the key of the row array, the `event` and
  `action` of the answer) nor the texts of `field` (R9). R-PROTO-1: not coded.
- **`clan-bank`** (the Clan Bank log window `WBP_ClanBankLog`), **built** after RE `e4d362403`
  (`docs/phase-11/re-p11-b19-shapes-corrections.md` on phase-4-item): `clan-bank {action, filter}` with `action`
  `logs` or `get` and `filter` `put`, `take` or none. `logs` is answered with `message {event: "clan-bank", type:
  "success", action: "logs", message: "", results}`, one row per move of the bank read from the clan's diary
  (`ItemDeposited`, `ItemWithdrawn`, `CoinsDeposited`, `CoinsWithdrawn`), the newest 100 within the newest 1,000
  diary entries: `character_name`, `item_name` (empty for coins), `created_at`, `amount` (an item's pieces), `gold`
  (the coins, as text), `type` (`put` or `take`). Left out, their meaning or values are not read: a row's `text`,
  `kind` and `is_premium`. `get` is answered with the header `gold` (the bank's coins) and `is_premium` (the Clan
  Premium runs) at the top level, `guessed` (`guessed-values-batch19-shapes.md`). Code: `ro_social::clan::bank_log`,
  `ro_server::clans::ClanDesk::read_bank_log`. The bank's moves still answer over the zone.

## P11-091 clan events

Built earlier and unchanged: `get-clan {self: "dungeon"}`, `guild-boss {action: "open" | "join"}`,
`guild-boss-control` (`ro_social::clan::boss`), `item-recovery` list and buy, `item-failed-pool {action: "list"}`
(`ro_social::recovery`), `party-seek` (above). Still open: the key of the player's recovery points in the
`item-recovery` answer (the RE names the value, not its key).

## Corrections for the record (no code)

- **TCP 0x11.** The BP read calls it a stat-pair update, not a buff end. Our s2c 0x11 buff end stands on 31 official
  buff ends and each recorded cancel answered by it within 0.03 s (`catalog/tcp/facts.toml`, Phase 3 Task 28), so
  nothing changes; the RE description of the handler and the recorded frames disagree, and the recordings win.
- **Saved magic on login rides 0x31.** Our 0x31 layout is decoded byte-exactly with exact consumption from three
  recorded frames and holds the two item arrays only; it has no buff-slot array. Saved buffs stay replayed by s2c 0x23
  after the login burst (6 of 6 official logins), and the client's saved-magic set stays G-P3-110.
- **The item link is markup inside the 0x27 body.** Our `chat_item_link` (s2c 0x27 sub-op 0x29) reads the item's
  fields at their own payload offsets, from the disassembly of the same handler, and one `chat_item_link` was
  recorded on 2026-12-26. P11-069 stays on the recording.
- **Whisper `MessageType`.** The self-labelled recording's 6 against the emulator's 1 is the RE's open point; the
  server follows the recording.
