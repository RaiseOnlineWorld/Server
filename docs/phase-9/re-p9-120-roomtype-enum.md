# P9-120 — RoomType enum value map + per-room type (2026-12-25)

Research-C R / P9-120. The `RoomType` each `ClientEventStartNotify` carries. Recovered the full enum value map
from the 17.0.0 client object dump; the per-`EventRoom` class is read from the class + enum. No player data.

## The event-room type enum (EEVTRoomType) — full value map
From the client dump (the big event-type enum, member → value):
`Event 0, CastleDefenseWar 1, MountRace 2, BloodValley 3, CrystalFortress 4, InfernoTemple 5, Deathmatch 6,
SnowballWar 7, NavalBattle 8`, then the dungeon block `DungeonsBase 100, SoloDungeon 101, GroupDungeon 102,
SvalandDungeon 103, KalebDungeon 104, ClanDungeon 105`, and `OthersBase 200, ClanBoss 201, RoomTypeMax 255,
EEVTRoomType_MAX 256`.
There is **also a smaller category enum (ERoomType)** with overlapping raw values: `None 0, PvP 1, PartyvsParty
2, ClanvsClan 3, Dungeon 4` — this is the one research-C read as "Dungeon 4" / the PvP-vs-party categories. The
two are distinct enums; the start-notify's `RoomType` is the **EEVTRoomType** (event identity) above. (Mind the
collisions: value 4 is `CrystalFortress` in EEVTRoomType but `Dungeon` in ERoomType — so a captured "4" must be
read against the right enum.)

## Per-EventRoom class → value (by class + enum)
- `EventRoom_Bp_CFW_C` (Crystal Fortress Wars) → **CrystalFortress = 4**.
- `EventRoom_DM_C` (Death Match) → **Deathmatch = 6** (SnowballWar = 7 for the snowball variant).
- `EventRoom_Mount_C` (Mount Race) → **MountRace = 2**.
- `EventRoom_Bp_C` (base/generic) → **Event = 0** (the generic event room).
- `EventRoom_Bp_COM_C` (common) → the generic/common room; value from its CDO (likely Event 0 or the specific
  event it hosts).
The exact **CDO default per class** did not surface in the static property export (the EventRoom BP exports came
back minimal — the RoomType default is a class-default-object value not in the plain export), so the per-class
number above is inferred from the class name + the enum, not read from the CDO. **Confirmation step (live/CDO):**
read each EventRoom CDO's `RoomType` default and whether `MMOEventRoom`'s native default overrides it, and
whether the start-notify sends `self.RoomType` (vs a server-chosen value), plus whether `L_CastleDefenceWar`
holds a room actor — those are the remaining precise checks for Phase 7.

⇒ **P9-120 deliverable:** the full EEVTRoomType value map (above) — Phase 7 can send CrystalFortress=4 for CFW,
Deathmatch=6 for DM, MountRace=2 for Mount, etc. The start-notify RoomType is this enum; the per-class CDO
default confirmation is a live CDO read (handoff).

---
Row: P9-120 — RoomType = EEVTRoomType enum (full value map recovered: CastleDefenseWar 1, MountRace 2,
BloodValley 3, CrystalFortress 4, InfernoTemple 5, Deathmatch 6, SnowballWar 7, NavalBattle 8, dungeons 100-105,
ClanBoss 201); per-room by class (CFW→4, DM→6, Mount→2, base→0). Distinct from ERoomType category enum (Dungeon
4, PvP 1, PartyvsParty 2, ClanvsClan 3). CDO-default-per-class + start-notify self.RoomType + L_CastleDefenceWar
room actor = live-CDO confirmation (handoff). Evidence: client object dump enum + EventRoom class names. Game
data only; no player data, no network addresses, no keys.
