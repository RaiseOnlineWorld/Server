# P11-069 (K384.1) — `tcp:0x27:chat_item_link` (item sharing in chat)

Row: item sharing in chat (`tcp:0x27:chat_item_link`, seen once 2026-12-26), in Say and in Clan
chat — decode the link record the client builds/parses.

## It is NOT on the chat socket — it is a zone-TCP record
Per K384.1 (`docs/phase-9/re-k384-1-chat-itemshare-clan-shout-iteminfo.md`): the Socket.IO
`chatMessage` carries only text (no item id, no link markup); `IRP`/`RMP` are recipient ids, not item
refs. The shared item rides a **separate zone-TCP message, opcode 0x27 sub-opcode 0x29, record
`chat_item_link`** (catalog phase 4, implemented). A player who "shares an item with a message" sends
the chat line on the chat socket **and** the item reference as `tcp:0x27:0x29`; the client correlates
them by the sender.

## c2s side — the builder (`Server_UserItemShowWithRegion`)
`Server_UserItemShowWithRegion_Implementation` @ `0x1456D6580` (image-relative). Facts (catalog
`tcp/facts.toml`, all `verified` from client disasm unless noted):
- `iType` constant **17** (guessed: server echoes it back unchanged).
- channel → `iChatType`: **Say 16, Yell 17, Party 18, Clan/Guild 19, Alliance 9** (switch over
  `EChatChannel`).
- `longest_text` = **100** (a `Message` over 100 chars is rejected immediately).
- `interval_s` = **20** (per-player cooldown; world-time at player+0xA90 must reach 20.0s, float at
  `0x14BEEB574`).
- too-soon text: `"You tried to item share system within 20 sec. Wait for {0} sec."`
  (`Server_UserItemShowWithRegion_Log01`).

## s2c side — the record the client parses (`chat_item_link`, 0x27/0x29)
Handler `0x1456432C0` (image-relative; 18 reads, 18 `FUTF8ToTCHAR`). Record layout
(catalog `tcp/opcodes/other.toml`; status `guessed` = never captured, but every field cites client
disassembly at the handler, payload offsets given):

| field | type | payload off | meaning |
|-------|------|------|---------|
| `sender_actor_id_discarded` | u64 | — | sender actor id; read then dropped (client ignores) |
| `sender_name` | string (u16-len prefix, UTF-8) | +0x10 | sender character name |
| `my_player_id` | i32 | +0x34 | sender player id |
| `item_id` | i32 | +0x38 | linked item ItemNum |
| `item_count` | i32 | +0x3C | count |
| `item_duration` | i32 | +0x40 | durability |
| `item_rental_time` | i32 | +0x44 | rental |
| `item_expiration_time` | i32 | +0x48 | expiry |
| `item_flag` | u8 | +0x4C | item bFlag |
| `item_type` | u8 | +0x90 | iType |
| `chat_type` | u8 | +0x30 | iChatType (channel it was posted in: Say 16 … Clan 19) |
| `rune_slot1..4` | 4 × `RuinSlotDetails` (13 B each) | +0x50.. | the item's 4 rune sockets |

Each `RuinSlotDetails` (13 bytes, unpacked into `ItemRuinSlot`): `is_slot_empty` (bool8),
`is_slot_open` (bool8), `slot_type` (u8), `slot_value` (i32), `limited_slot` (u8), `ruin_flag` (u8),
`ruin_expiration_time` (i32). The handler reads 4 × 13 bytes in a loop.

So the client receives the full item snapshot (id/count/durability/rental/expiry/flag/type + all 4 rune
slots) plus the sender name/id and the channel, and renders a hoverable item link in that chat channel.

## Say vs Clan
Same record for both; only `chat_type` differs (Say = 16, Clan/Guild = 19). The channel also gates
delivery server-side (Say = in-range, Clan = clan members), but the client's parse is identical.

## Verdict — **settled** (static field map complete)
The record the client builds (c2s `Server_UserItemShowWithRegion`) and parses (s2c 0x27/0x29) is fully
decoded field-by-field from client disassembly, including the 4 rune slots, the channel map, the 100-char
cap and the 20 s cooldown. Catalog status is `guessed` only because no byte-exact capture exists; a
recording would confirm the literal byte values but adds nothing to the layout the client reads.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
