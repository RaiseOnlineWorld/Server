# Phase-9 static batch 1 (2026-12-24): Watcher item, clan speed-ups, CharacterAnimals

Offline static reads (decrypted item tables + build-17 SDK header) — no game needed. No player/character
data; item ids/names are game data.

## P9-037 — "Watcher" scroll item number (G-P8-71)
`ITEMEXT_22`: **item 508220001 = "Watcher"**, `Kind 100, Slot 17`, strDesc "Inspects the items of a
player." ⇒ the shop product 548 "Watcher" is item number **508220001**. `/playerinfo` (and any Watcher
handling) now has the id. (Not to be confused with 385074000 "Soulstone of Nightwatcher", a Sevenfold
soulstone — unrelated.)

## P9-045 — clan building Speed-Up items 607020000–607090000 (how much each removes)
`ITEMEXT_22`, all `Kind 191` (clan-building material), each "Reduces remaining building time by …":
| Item | Name | Reduces build time by |
|---|---|---|
| 607020000 | 5m Speed-Up | 5 minutes |
| 607030000 | 10m Speed-Up | 10 minutes |
| 607040000 | 30m Speed-Up | 30 minutes |
| 607050000 | 1h Speed-Up | 1 hour |
| 607060000 | 2h Speed-Up | 2 hours |
| 607070000 | 4h Speed-Up | 4 hours |
| 607080000 | 8h Speed-Up | 8 hours |
| 607090000 | 1d Speed-Up | 1 day |
⇒ P9-045 answered: each item subtracts the named amount from a clan building's remaining upgrade timer
(the "limit" that was guessed in K242(2) is just this fixed-step ladder 5m→1d). (The base `ITEMBASE` row
labels the family generically "Blueprint"; the authoritative name/desc is the `ITEMEXT_22` override.)

## P9-075 (part) — `CharacterAnimals.ItemFlag` + struct layout
`CharacterAnimals` (SDK, 0x18 bytes) — the registered mount/pet entry in `PlayerAnimals`:
```
int32 ItemId @0x00            // the mount/pet item id
int32 SkillId @0x04           // the animal's granted skill
int32 Level @0x08             // pet/mount level (sent 0 today — K202(1))
uint8 Type @0x0C              // animal type (mount vs pet …)
int32 UnixExprationTime @0x10 // rental/charm expiry, Unix seconds (0 = permanent)
uint8 Flag @0x14              // == the "ItemFlag"
```
⇒ **`CharacterAnimals.ItemFlag` = `Flag` (uint8 @0x14)** — the registered animal item's flag byte, same
`ItemFlag` family already decoded (re-build17-static-enum-reads.md: 9 = NOT_GARBAGE, 100-family =
SEALED/protected), i.e. the bind/seal/protection status of the mount/pet item. `Level @0x08` is the
K202(1) "sent as 0 today" field; `UnixExprationTime @0x10` is the rental expiry. (The other 17 K85-lifted
structs of P9-075 are a separate per-struct SDK pass — this closes the `CharacterAnimals.ItemFlag` part
and the full `CharacterAnimals` layout.)

---
Rows ticked: P9-037 (full), P9-045 (full), P9-075 (CharacterAnimals part). Evidence: `ITEMEXT_22.jsonl`,
SDK header build-17. Game data only; no network addresses, no player/character data, no keys.
