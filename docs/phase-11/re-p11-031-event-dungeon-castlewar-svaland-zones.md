# P11-031 — Wire numbers: event zones (T3), dungeon keys (T10), castle-war zone (T23a), Svaland entry (T11b)

**Row (was P9-130):** Wire numbers of the event zones (two zones of T3), the two dungeon keys
(T10), the castle-war zone (T23a); the official entry rule of Svaland (T11b). Find the
client-readable zone constants in BP/data; mark any server-only number "needs recording".

**Build:** 2026-12-23/17.0.1. **Method:** static — decrypted DataTables (`DT_DungeonInfoDB`,
`DT_TeleportGateInfoDB` in `pak_mmo_datatables.jsonl`), `ITEMEXT_22`/`RATE_INFO_MONSTER`,
`ZONE_BONUS.jsonl`, `DA_WorldMap_*`, prior RE (`re-p9-dungeon-window-zone-level.md`,
`re-t29-z1-z2-zones.md`, `re-p11-b17-5-dragonslair-keys.md`, `re-p7-t22-t23a-sevenfold-castle.md`).
Game data only.

## What the client has as a "zone number"

Two client-readable zone tables exist, both keyed on the *gate/dungeon port*:
- **`DT_TeleportGateInfoDB.LevelNumber`** (main-world gates): Dorion 7000, ProteanKingdom
  1000, LunaskarKingdom 2000, Haddar 3000, Hagard 4000, Narungard 5000, DeathValley 6000,
  ArdenValley 3500, DarkValleyWAR 17000, NarunDungeons 19000; all sub-points `= 0`.
- **`DT_DungeonInfoDB.ZoneMainPort`** (dungeons): 15000 Land of Despair, 15500 Dragon's Lair,
  17000 Darkness Cavern, 16500 Arachne's Den, 17500 Abandoners Cave, 8000 Clan Boss, 9000
  Kaleb, 8500 Svaland, 2500 Titan's Arena.

`ZONE_BONUS` uses small internal nation/zone codes (21, 22, 71, 73) — **not** the full ports,
and has no event-zone row. There is **no client TMap<zone,level>**; the server sends the level
at enter time (`re-p9-dungeon-window`).

## T3 — the two event-zone wire numbers → server-assigned (needs recording)

The event/arena levels ship a `DA_WorldMap_*` but have **no fixed gate port** in either client
table: `L_CrystalFortress`, `L_InfernoTemple`, `L_BloodValley`, `L_CastleDefenceWar`,
`L_8v8Arena`, `L_MountRace`, `L_DeathMatch`, `L_MageTournement`, `L_SnowBall`, `L_SevenFold`,
`L_DeathValleyClassic`. These are server-driven zones (the room director assigns the room id /
zone at open time, carried by the room/`ClientEventStartNotify` + the s2c 0x35 zone push). The
client-readable constant is only the **level package + the room-type category** (`RoomType`
3-bit: Event 0, PvP 1, PartyvsParty 2, ClanvsClan 3, Dungeon 4, None 5 — RE dc8327cc3). The
two T3 event zones' **wire numbers are the server's own choice and are not in the client** →
**needs recording** (an official event-room open / the 0x35 push).

## T10 — the two dungeon keys → client-readable (settled)

Dragon's Lair (15500) gating items in `ITEMEXT_22` (Kind 104, countable):
- **800010010 "Missing Bones"** ("…activate the gate", IconID 80001001) — dropped by monsters
  90001-90008, 90060, 90061 (`RATE_INFO_MONSTER`).
- **800010030 "Missing Mechanical Part"** ("…for the elevator") — dropped by 90027, 90028.
- (800010020 is a second "Missing Bones" id identical to 010, with no drop row — a
  server-granted/reserved variant, `re-p11-b17-5`.)

So the two key **item numbers** are client-readable (settled). The **count required** to open
the gate/elevator is **server config** (no client threshold table; the trigger is c2s
`MMOPlayerController_C.ServerRecvObjeTrigger`, server validates+consumes).

## T23a — the castle-war zone wire number → server-assigned (needs recording)

Castle Defense War is `L_CastleDefenceWar` (a byte-copy of Narungard geometry; the war runs on
the Narungard map per the official notes). It has a `DA_WorldMap` but **no gate port** in the
client tables (note: `DT_TeleportGateInfoDB` lists `DarkValleyWAR = 17000`, a *different* war
gate that also clashes with dungeon 17000 Darkness Cavern — not CDW). The CDW **zone wire
number / 0x35 value is server-assigned** → **needs recording**. Client-readable: the level
package `L_CastleDefenceWar`, its actors (crystal `BP_CastleDefenseWarCrystal`, doors/levers,
`re-p7-t22-t23a`), and the Narungard `LevelNumber 5000` it copies.

## T11b — Svaland entry rule → table row readable, rule server-side (partly)

`DT_DungeonInfoDB` row for Svaland: **ZoneMainPort 8500, editorName `Svaland`, cooked
`L_Svaland`, Solo(1)**, level ranges **Easy 80-85 / Hard 85-85 / hell+death NOT ACTIVE**.
These are client-readable (settled). The **entry rule itself** — one run a day, rights reset
12:00, the daily quest, the 15-minute auto-open door, drop/difficulty rates — is **server/
official config** (web research, no client table) → **needs recording** for the exact values.

## Verdict

**partly.**
- **T10 dungeon keys — settled:** item numbers **800010010/800010020 "Missing Bones"**,
  **800010030 "Missing Mechanical Part"** (ITEMEXT_22); required count is server config.
- **T11b Svaland — settled (table) / needs recording (rule):** zone **8500**, level
  `L_Svaland`, Solo, Easy 80 / Hard 85; the daily-reset/quest/door entry rule is server-side.
- **T3 event zones (two) — needs recording:** no fixed client port; the zone wire numbers are
  server-assigned at room open (only the level package + `RoomType` category are client-side).
- **T23a castle-war zone — needs recording:** `L_CastleDefenceWar` ships but carries no gate
  port; its zone wire number / 0x35 value is server-assigned.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
