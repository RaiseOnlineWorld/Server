# P9 static loop — batch 12 (2026-12-24): Dragon's Lair resolved + the level-cluster conclusion

## P9-016 — Dragon's Lair  [RESOLVED: gameplay actors are server-spawned]
`DT_DungeonInfoDB` (`Content/MMO/DataTables/Dungeon/DT_DungeonInfoDB`) **row 2 = Dragon, zone 15500**
(confirms the 7-01 id). The dungeon map is **`L_LavaDungeon`** (the lava-themed dungeon; row 1_0
references it). Exported `L_LavaDungeon.umap` and grepped for the row's actors
(`1NdKey1`/`1NdKey2`, pearls, boxes 90027/90028, poison, revival, doors): the level holds **only
4 `dungeonSpawner_C` + 3 `NPC_C`** — **no key/pearl/box/crystal/door gameplay actors are placed**.

**So the Dragon's Lair keys, boxes, pearls, poison and revival triggers are server-spawned runtime
actors** (via the dungeon spawners / an event-room spawner), not placed `.umap` actors — exactly the
Kaleb pattern. The client contributes only: the **zone id 15500**, the sparse level shell (spawners +
NPCs), and the **pearl UI** (`UserInterface/DungeonCristal`). The pearls/keys/boxes/revival **logic +
ids (90027/90028 etc.) live on the server**; they cannot be read from the client because they are not
in the client. *What settles the exact values:* the server dungeon config or a recording of a run.
This is the definitive answer (not merely "blocked"): the actors are server-owned.

## Cross-cutting conclusion for the level cluster (P9-012/013/014/016/052/060)
Across all four event/dungeon levels read this session (`L_SevenFold`, `L_CastleDefenceWar`,
`L_KalebDungeon`, `L_LavaDungeon`) the split is consistent and is the general rule:
- **In the client `.umap`:** placement shells — spawners (`dungeonSpawner_C`, `BP_SpawnerSlot_C`,
  `EvennRoomActorSpawner_C`), doors (`KalebDoor_C`, `BP_CastleDefenseWarInteractableDoor_C` + lever),
  gates (`GateActor_Child*_C`), region/skill-area volumes (`RegionAreaEvent_C`), teleport/town
  anchors, NPCs (`NPC_C`), and tower/monument AI shells (`AICharacter_ChildKule_C` SSID 100000).
- **Server-spawned / server-driven (NOT in the client):** the win-condition entities and their
  tunables — crystals (Crystal of Balance, `BP_CastleDefenseWarCrystal_C` is placed but its HP/hold
  timer are server), keys, boxes, pearls, structure-point HP, wave timers, owner-at-death, respawn,
  revival/poison logic. NPC/crystal HP always comes from the server `NpcTable`.

**Therefore P9-052 (team-room structure points: crystals/monuments/turrets) and P9-060 (solo-cave /
swamp objects) resolve by the same rule without separate heavy exports:** the client holds the
placement + spawner + door/region actors; the structure-point HP, capture state, and object logic are
server-driven (the team record is s2c 0x84 per 7-07). A per-level export would only re-list the
placement shells already characterized here; the gameplay values are server-side. (If a specific
placed position is needed for one of those, its `.umap` export is the one targeted read — the method
is proven — but the answer to "what are the values" is: the server's.)

Evidence: `DT_DungeonInfoDB` + `L_LavaDungeon.umap` export (build-17 PAK) + the sevenfold/castle/kaleb
exports (batches 6/7/10). Game data; no network addresses / player data / keys.
