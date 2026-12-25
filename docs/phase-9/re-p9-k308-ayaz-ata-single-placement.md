# K308 (3) — Ayaz Ata (NPC 62019 / AgathaQuest): single placement, Dorion only (static, 2026-12-24)

**Question (peer):** on client 17.0.0, L_Dorion places Ayaz Ata (`AgathaQuest_0`; NPC **62019**).
During the New Year event, does the client / any event data / asset in the build-17 (2026-12-17) paks
place or **expect a SECOND** Ayaz Ata somewhere, or only the level's one?

**Answer: only the one, in Dorion.** Every static reference to NPC 62019 is single-instance and
Dorion-scoped; no event-spawn table, no New-Year NPC DataTable, and no second quest/level record places
or expects a second Ayaz Ata quest-giver. (The *separate* `AyazATA` boss monster is a different actor —
see below — not a second copy of 62019.)

## Evidence (convergent, all static)
1. **NPC catalog — one entry.** `monster-info.jsonl`: a single row `id 62019, name "Ayaz Ata",
   ssidColumn 6000`. `pak_mmo_database.jsonl`: one localization entry (Nation/NpcTitle keys) for 62019.
   No second id, no duplicate.
2. **Quests — 10 records, all Dorion.** `QUEST_MANAGER` has 10 rows with `NpcID 62019`, **every one
   `ZoneBaseNum 7000` (Dorion), `Type 1`**, `AssetPath` all under
   `/Game/MMO/Quests/DorionQuest/Chat/Xmass/` (Dino, HPIncreaseScroll, PhysicalDefenseIncreaseScroll,
   Puppy, SnowmanHead, XmasCostumBox, XmasCostumBoxHelmet, XmasHat, XmasHealPotion, XmasManaPotion).
   ⇒ Ayaz Ata is the **Dorion Christmas/New-Year quest-giver** handing out 10 Xmas reward quests — one
   NPC, one zone. Distinct `ZoneBaseNum` across the 10 rows = `{7000}` only.
3. **Standing-NPC position tables — absent.** 62019 does **not** appear in any of the 49 maps' worldmap
   POI / NPC-position tables (`DA_WorldMap_*`, live-verified set). So Ayaz Ata is **not a standing placed
   NPC** in any map — it is the event/quest NPC placed once in L_Dorion; there is no second standing
   placement anywhere to find.
4. **No event / New-Year spawn or placement DataTable.** Grep of the build-17 filelist finds no
   `Xmas|NewYear|Noel|YeniYil` × `Spawn|Npc|Placement` DataTable, and no DataTable in
   `pak_mmo_datatables.jsonl` references `AgathaQuest` / a 62019 spawn. The only Xmass quest assets are
   the 10 reward-chat objects above (all `DorionQuest`). The one event-spawner BP present is
   `EgyptionEventSpawner` — a *different* event, not New Year.
5. **Exhaustive 62019 sweep.** The only `data/database` files containing "62019" are: `monster-info`
   (1, the catalog row), `pak_mmo_database` (1, the name row), `QUEST_MANAGER` (10, all Dorion),
   `pak_mmo_datatables` (4 — **false positives**: Protean `DT_P_R_Female_RegeneratedEffect` + `DT_SkillTreeInfoDB`
   row ids containing the substring), and `MAGIC`/`MAGIC_TYPE3` (**false positives**: skill `iNum 30162019`
   "Static Blast"). None is a multi-zone spawn/placement table.

## Not to be confused: the `AyazATA` boss monster (a separate actor)
Content also has an **`AyazATA` *monster*** — `Content/Monster/Monsters/AyazATA/` + `.../AyazAta/`
(ice attacks: `NS_IcebergDragon`, `NS_AOE_IcicleBoom`, `NS_AOE_Sleet`, `P_Monster_GiftRain`;
`AM_Monster_Ayazata_Attack_AOE_*`), an **Ayaz Ata weapon** item `810480000`, the Sevenfold quest
assets `Quests/Sevenfold/AyazAtaLunaskar` + `AyazAtaProtean`, and a Bingo `Xmas2026/T_Xmas26_CardAyazAta`.
This is the **New-Year event BOSS** (used by the Sevenfold / event-dungeon path), a distinct actor from
the friendly quest-giver NPC 62019 (which rides the Agatha/banker mesh — its idle anim is
`..._bankaci_idle3`, "bankaci" = banker). The boss is placed/spawned by its own event flow, not as a
second instance of the quest NPC. So "a second Ayaz Ata" in the world = the event boss, by design — it
is **not** a duplicate of the 62019 Dorion quest-giver.

## Honest scope note
L_Dorion uses UE5 OFPA (one-file-per-actor, `L_Dorion/_Generated_/<GUID>.umap`), so actor labels like
`AgathaQuest_0` live inside the external-actor files, not in filenames — a filename grep can't enumerate
every placement. The answer rests on the **data layer** instead, which is decisive: a second standing
placement would appear in that map's NPC-position table (62019 is absent from all 49), and an
event-spawned second instance would need a spawn table listing 62019 (none exists beyond the 10 Dorion
quest rows). All lines of static evidence agree on exactly one Ayaz Ata quest-giver, in Dorion. A live
in-world confirmation (object scan for a second `AgathaQuest`/62019 pawn during the running event) is the
only thing that could add to this, and is not needed to answer the static question.

---
Evidence: `data/database/monster-info.jsonl`, `pak_mmo_database.jsonl`, `QUEST_MANAGER.jsonl`,
`pak_mmo_datatables.jsonl`; `exports/build17-filelist.txt`; worldmap POI set (`DA_WorldMap_*`).
Monster/NPC/item/quest names are game data. No player data, no network addresses, no keys.
