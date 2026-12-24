# P9 static loop — batch 1 (2026-12-24)

Working `RE-P9-LIST.md` in order. This batch resolves rows answerable from the SDK header, the
decrypted game DB, and prior live reads. Each row names its P9 id.

## P9-021 — `Server_SetItemDropInfoOnServer` element types of `iItem`, `sPercent`, `RuinType`
**All three are `TArray<int32>`** (parallel arrays: item id, per-item drop percent, ruin/rune
type). Live-read in the 2026-12-23 batch (`read_class` on trial-17) and already committed in
`docs/phase-4/re-live-batch2-20261223.md` (B11). So the GM drop-table save (G-P8-64) sends three
int32 lists of equal length; `sPercent` is the per-row drop chance as int32 (base/scale server-side,
RE8-8). **ANSWERED** (confirm + cite).

## P9-042 — `ClinetGetGuildMemberInfo`: `Points`, `ClanPointFund`, `Flag`
From the SDK header `ClanMembersStructClinetInfo` (the member row the RPC fills) and the live read:
- **`Points` = `ClanPoint` : int32** (@0x13C0).
- **`ClanPointFund` : int32** (@0x13C4).
- **`Flag` : plain uint8** (no enum) — live-read in `re-live-batch2-20261223.md` (P6-R6b).
So the per-member info carries two int32 point totals (the member's own contribution `ClanPoint`
and the shared `ClanPointFund`) plus a 1-byte `Flag`. **ANSWERED.**

## P9-045 — clan speed-up items 607020000–607090000: how much each takes off
8 tiers exist in `ITEMBASE` (607020000, 607030000 … 607090000), all **Kind 191**, generic strName
"Blueprint", `Duration = None`. **The per-item time-reduction amount is NOT in the client item
DB** — ITEMBASE has no reduction/value column for them, and they carry no Duration. The reduction
is applied **server-side** through the clan-building socket (`building`/`building-upgrade` action,
`UseSpeed` in the clan store — see `re-clan.md`/`re-daily.md` 7-28); the client only consumes the
item id. **BLOCKED (static ceiling):** the per-tier minutes/seconds each removes lives in the
server's clan-building config, not the client. *What settles it:* the clan-building server config,
or a recording of using one tier and reading the building timer before/after. (The 8 ids + Kind 191
+ "no client value" is the static answer.)

## P9-075 — G-X-08: `CharacterAnimals.ItemFlag` meaning (+ the K85 structs)
`CharacterAnimals` fully decoded from the SDK header (`//Script/RiseOnline/CharacterAnimals`,
Size 0x18):
```
int32  ItemId             // 0x00
int32  SkillId            // 0x04
int32  Level              // 0x08
uint8  Type               // 0x0C
int32  UnixExprationTime  // 0x10
uint8  Flag               // 0x14   <-- "CharacterAnimals.ItemFlag"
```
So **`CharacterAnimals.ItemFlag` = the `Flag` uint8 at 0x14** (a 1-byte flag on each registered
mount/pet/emote entry). Live reads (A8/F3, `re-mount-pet.md`) show the client **does not read**
`Level`/`Type`/`Flag` — the P-window reads only `ItemId` + `UnixExprationTime`. So `Flag`'s
**semantics are server-authoritative** and not decidable from the client. *What settles it:* a
capture of a mount/pet with a non-zero Flag (the server's meaning). The other 17 K85-lifted structs
(InventorySlotInfo, ItemRuinSlot, RuinSlotDetails, GameNftInfo, …) are already decoded in
`re-combat-records.md` RE8-19; this row adds the `CharacterAnimals.Flag` offset + the server-owned
status. **ANSWERED (offset) / server-semantics BLOCKED (capture).**

## Already answered elsewhere (confirm + cite, no new work)
- **P9-076** (world map tilesX/tilesY, NorthRotation unit) — answered RE8-17 in
  `re-world-item-residues.md` (tile grid per zoom; NorthRotation i32 degrees; server sends none).
- **P9-077** (GM param meanings isSummon/ShowTopNotice/ForceKill/AllSsid/beacon) — answered RE8-6 +
  F20 in `re-gm.md` (names resolved; a few values capture-gated).

Evidence: SDK header `RiseOnline-Win64-Shipping_SDK-Ingame_17.h`, decrypted DB
`data/database/sqlite-tables-game/ITEMBASE`, prior live reads. Offsets/ids are game data; no
network addresses / player data / keys.
