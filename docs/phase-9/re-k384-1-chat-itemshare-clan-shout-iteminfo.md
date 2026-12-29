# K384.1 — chat item-share + clan shout-iteminfo (Socket.IO records, 2026-12-27)

Both are socket-side (Socket.IO), decoded from the plaintext proxy records in `logs/pcap/` (never the TLS
pcapng / session keys). Player names, chat text, and the chat `address` field (sender's real IP on
production) are PII and are not reproduced; only the wire shape and item/enum fields are given.

## Chat item share — NOT in the proxy records → recording
**Correction (2026-12-27):** `IRP`/`RMP` are NOT item references. Per the catalog's live-verified
`chat_message` (`catalog/socketio/events.toml`), **`IRP` is the list of recipient character ids** (Say=1 /
Yell=2, sender included, length 1–2) and **`RMP` (MessageType 6) is the whisper target's character id** —
ro-social routes delivery on them (verdict 2026-12-11). My earlier reading of IRP/RMP as item serials was
wrong; the 1–2 entries on types 1/2 and the single RMP on type 6 fit the recipient meaning exactly.

`chatMessage` arg0 keys: `Message` (text), `MessageType` (1 Say, 2 Yell, 6 whisper, …), `PlayerId`,
`PlayerName`, `PlayerNation`, `channelId`, `isGM`, `address` (sender's real IP — never log),
`IRP` (recipient character ids), `RMP` (whisper target id).

**Where the item link rides — FOUND (via K385, 2026-12-27): the zone-TCP record `tcp:0x27:chat_item_link`.**
It is not on the Socket.IO chat at all. The `chatMessage` `Message` text carries no item id (zero 5+ digit
runs across every record) and no item-link markup (only decorative `<>`/`<<<>` in trade-ad Yells), and
IRP/RMP are recipients. The item share is a **separate zone-TCP message, opcode 0x27, record
`chat_item_link`** (already in the catalog, phase 4, **implemented**; ~135 B) — K385's capture inventory saw
it once in the 12-26 official session (02:29:55). So a player who shares an item "with a message" sends the
chat line on the chat socket AND the item reference as a `tcp:0x27:chat_item_link` zone-TCP record; the
client correlates them. Phase 9 already has `chat_item_link` (phase 4); this row is resolved — read that
record's fields for the item payload.

## Clan `shout-iteminfo` (s2c) — rare station-action announcement
`shout-iteminfo` broadcasts a notable station action to the clan/global shout channel (30 records across the
5 clan proxy files). args[0] keys and values:
- **`base_zoneid`** — the shouter's base zone group (observed `7000` = Dorion) for all.
- **`item_num`** — the item type/catalog id involved (observed range ~110,000,000 – 811,000,000).
- **`player_name`** — the acting player's display name (PII; not quoted).
- **`proc_idx`** — announcement proc index — **`1`** for all 30.
- **`room_type`** — shout room/channel type — **`5`** for all 30.
- **`shout_type`** — action sub-category — observed **`2` (20×), `4` (6×), `5` (4×)**.
- **`target_name`** — the station/NPC: **`BlackSmith`** (upgrade/enchant), **`Exchange`** (item exchange),
  **`Crafting`**.
- **`zone_id`** / **`zone_name`** — the exact channel where it happened (e.g. 7006 "Dorion 7").

Correlation: `shout_type 4 → BlackSmith`, `shout_type 5 → BlackSmith`, `shout_type 2 → Exchange or Crafting`.
So `target_name` is the station and `shout_type` the announcement sub-category (BlackSmith uses 4 and 5;
Exchange/Crafting use 2); `room_type` 5 and `proc_idx` 1 are constant for this shout. It fires when a player
completes a notable blacksmith/exchange/craft result, announcing (who, which item, where).

For G10 (`shout_type`/`room_type`/`proc_idx`): from shout-iteminfo, `shout_type ∈ {2,4,5}`, `room_type = 5`,
`proc_idx = 1`. The distinct `shout-item`/`shout-monster` events (if separate) are a separate G10 pass.
