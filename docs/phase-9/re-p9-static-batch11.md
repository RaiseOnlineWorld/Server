# P9 static loop — batch 11 (2026-12-24): Dragon's Lair (P9-016) — blocked, with the pattern

## P9-016 — Dragon's Lair (pearls, 1NdKey1/1NdKey2, boxes 90027/90028, poison, revival, doors)
**Blocked statically this pass, with a clear next step + a strong pattern inference.**

Evidence gathered:
- Dragon's Lair = **zone 15500** (DT_DungeonInfoDB row 2, per the 7-01 answer in `re-events.md`).
- There is **no standalone `Dragon`/`Lair` `.umap`** in `Maps/` (the Maps folder has ArdenValley,
  BloodValley, CastleDefenceWar, ClanBoss, ClanDungeon, CrystalFortress, Dorion, Haddar, Hagard,
  Inferno, Jail, Kaleb, **Lava**, Lunaskar, MountRace, Narun, Narungard, Portal, Protean, SevenFold,
  Svaland, Swamp, Teleport — none named Dragon).
- The **pearl UI** is `UserInterface/DungeonCristal` (pearl-red/green/blue/purple), i.e. the
  **crystal-dungeon** pearl interface — so the Dragon's Lair uses the crystal-dungeon UI.
- The specific actors the row asks for (`1NdKey1`/`1NdKey2`, boxes `90027`/`90028`, the pearls, the
  revival/poison triggers) were **not found as standalone assets** in the PAK.

**Pattern inference (consistent with Kaleb P9-014):** the Dragon's Lair gameplay actors (keys, boxes,
pearls, revival triggers) are almost certainly **server-spawned event-room actors** (via an
`EvennRoomActorSpawner_C`-style spawner), not placed `.umap` actors — exactly as Kaleb's Crystal of
Balance turned out to be server-spawned. The client holds the DungeonCristal pearl UI; the keys/
boxes/pearls + their open/revival/poison logic are server-driven.

**What settles it fully (the exact next step):** read `DT_DungeonInfoDB` row 2's level/map field
(the zone-15500 → map mapping) — it points at the dragon level (likely a sublevel of `L_LavaDungeon`
or a dedicated streaming level) — then export that `.umap` and read the placed actors; or a recording
of a Dragon's Lair run. (The DT grep for this timed out on the large datatable file this pass; it is a
single targeted lookup, not a research gap.) So P9-016 is **blocked on the zone→map lookup + one more
level export**, with the server-spawned-actors pattern as the working answer meanwhile.

Evidence: cue4parse-export list (Maps + Pearl/key assets), 7-01 zone id. Game data; no network
addresses / player data / keys.
