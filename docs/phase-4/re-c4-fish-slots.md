# C4 — the five new map slots of client 17.0.0 = the FISH_* tables (2026-12-23)

**Question (C4):** five new `0x50`-byte TSet slots in the module data section between
RANK_REWARDS and COEFFICIENT (0x14C0B81B0 / 0x200 / 0x250 / 0x2A0 / 0x2F0 in the 2026-12-17
in-zone dump), all empty, no known loader. Are they the client side of the official server's
FISH_* tables, and if so what is their key/element struct?

## Answer: **verified** — they are the client containers of the 5 FISH_* tables

The 17.0.0 reflection (usmap → `RiseOnline-Win64-Shipping_SDK-Ingame_17.h`) defines **exactly
five** plain row structs with the FISH_ prefix — the same "one plain struct per DB table"
pattern that backs the neighbouring RATE_INFO_* slots (RATE_INFO_MONSTER/_POOL/_EXCHANGE/…):

| # | struct (`//Script/RiseOnline/…`) | size |
|---|---|---|
| 1 | `FISH_INFO` | 0x60 |
| 2 | `FISH_EQUIP` | 0x48 |
| 3 | `FISH_DROP_POOL` | 0x28 |
| 4 | `FISH_EQUIP_POOL` | 0x20 |
| 5 | `FISH_AREA` | 0x58 |

Five structs = five slots. **evidence:**
* These 5 structs exist in the 17.0.0 type system (SDK header lines 91152–91228), alongside
  `RATE_INFO_*` structs that are the proven backing type of the neighbouring slots.
* The client's own SQLite DB (decrypted `pakchunk0-game.pak`, 88 tables) has **no** FISH_*
  table — so the client has the *types* but ships no *rows* (matches C4's "client database
  schema has no new table" and "all five slots empty in the dump").
* `MMOFishInfo`/`MMOFishEquip` (DataAssets) and `MMOFishInfoData`/`FishDropSetting`
  (TableRowBase) also exist — the UE-asset side of the same feature — but the five flat
  FISH_* structs are the row mirrors that match the 5 TSet slots 1:1.
* The FISH_* type-name strings are present in the binary (reflection registration), but a
  byte search finds **no `SELECT … FROM FISH`** SQL and **no `CREATE TABLE FISH`** — the
  client never loads these from its own DB, confirming they are populated by the server, not
  by the local SQLite loader.

**Conclusion:** the five slots are the client-side caches of the server's FISH_* tables.
Because the client ships them empty, **our server must send these rows** for fishing to work
(same model as the other server-owned tables). This answers C4's core: yes, FISH_*, not clan
bank / clan premium.

## Element structs (verified from usmap) — what the server must send

Key of each TSet = `ID` (int32 @ 0x0), the first field of every struct (standard for this
table group).

**FISH_INFO** (one fish) — `ID`, `IconPath`:FString, `MeshPath`:FString, `Name`:FString,
`Description`:FString, `ItemNum`:int32, `IsCountable`:bool, `Weight`:int32, `WatchMin`:float,
`WatchRate`:float, `XP`:int32.

**FISH_EQUIP** (rod/tackle) — `ID`, `Name`, `Description`, `ItemNum`:int32, `ItemLevel`:int32,
`MinWatchTime`:float, `MaxWatchTime`:float, `WatchSpeedBonus`:float, `RateBonus`:float,
`XpBonus`:float.

**FISH_DROP_POOL** (fish pool membership) — `ID`, `Name`, `PoolID`:int32, `InfoId`:int32
(→FISH_INFO.ID), `Count`:int32.

**FISH_EQUIP_POOL** (equip pool membership) — `ID`, `Name`, `PoolID`:int32, `EquipId`:int32
(→FISH_EQUIP.ID).

**FISH_AREA** (a fishing spot) — `ID`, `Name`, `TypeIdentity`:int32, `MaxPlayerPosses`:int32,
`LevelDrop1..6`:int32 (six drop-pool references by PoolID), `EquipItems`:int32 (equip-pool
ref), `UseItem`:int32, `ServerId`:FString, `Status`:int32.

The relationship is self-describing: FISH_AREA → six LevelDrop pools + one EquipItems pool →
FISH_DROP_POOL / FISH_EQUIP_POOL rows (by PoolID) → FISH_INFO / FISH_EQUIP rows (by InfoId /
EquipId). `FishAreaOverlepPlayer` TMap + `MaxPlayerPosses` show an area has a player-capacity
rule (like a gathering node).

## Not answerable statically here (**not found** → Part B on the 17.0.0 binary, or live)

*Which functions write/read the five slot globals.* The loaded Ghidra program is the
**2026-11-24** build; the five slots are new in the 2026-12-17 module, so the C4 addresses do
not line up there — xrefs to 0x14C0B81B0/200/250/2A0/2F0 (and to RANK_REWARDS 0x14C0B8160) are
empty in the 2026-11-24 image (the slots were inserted later; RANK_REWARDS/COEFFICIENT were
adjacent in the old layout). Naming the exact loader/reader needs the 2026-12-17 binary in
Ghidra or a live read on our own server. Not blocking the server work: the element structs
above are the full contract for what to send.

Evidence source: `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` (17.0.0 usmap); decrypted DB
table list (round-41 DB-PAK decrypt). No network addresses / player data / keys in this doc.
