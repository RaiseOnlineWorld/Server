# Client snapshots 2026-12-04 and 2026-12-17 (17.0.0): what changed

The old/new comparison owed by Phase 4 Task 41 box 2 (closing scan section 7, P4-C1, Phase 5 Task 1c). One page per
area, with numbers only; the details are in the pages linked from each section.

**Sources of the numbers.** Row counts and checksums: the committed manifests `data/builds/2026-12-04/manifest.toml`
and `data/builds/2026-12-17/manifest.toml`. Everything else was counted on 2026-12-25 with Python from the snapshot
files those manifests describe (`data/builds/<build>/`, checked against the manifests' SHA-256; the files themselves
are not in git, spec 18.4). A table is "the same" when its SHA-256 is equal; "added", "gone" and "changed" count keys
(item `Num`, monster `id`, skill `iNum`, registration `ID`, package path).

## 1. The two snapshots

| | 2026-12-04 | 2026-12-17 |
|---|---|---|
| Client | the build of 2026-12-04 | 17.0.0 |
| Package export | `uexport` 2026-12-04-v6 | `uexport` 2026-12-17-v7 |
| Memory dump of the client's tables | an in-zone dump of 2026-12-03 | an in-zone dump of 17.0.0 |
| Client database export | none | `gamedb` 2026-12-17 (the new file `game_db_GATHERING_TOOLBONUS.jsonl`, 704 rows) |
| Files | 90 | 91 |
| Files whose content changed | | 39 (21 of them `dump_ram_ITEMEXT_*`) |
| Files byte-equal | | 51 |

The server served 2026-12-04 until the switch; the development database runs 17.0.0 since K261. How to move and go
back: [../tools/switch-build.md](../tools/switch-build.md).

## 2. Quests

| What | 2026-12-04 | 2026-12-17 | Difference |
|---|---:|---:|---|
| Quest packages (`pak_quest_assets.jsonl`) | 895 | 1,033 | 138 added, 152 changed, none gone |
| Quests in our catalog | 727 | 853 | 126 new quests |
| Registrations (`QUEST_MANAGER`) | 671 | 797 | 126 added, all of kind 1 (an NPC starts the quest): 92 on, 34 off |
| Registrations that are on | 543 | 473 | of the older rows 172 were switched off and 10 on; no other column of a registration changed |

What the 126 new quests are (two new lines of 60 for Lunaskar and Protean, level 25 to 59, and three new quests each in
Haddar and Hagard), what changed in Haddar and Hagard (64 and 63 quests in experience, target or count) and the reset
of the quest progress at the switch (K242 (1)): [quests-17-diff.md](quests-17-diff.md). Which of them our server
offers and why the others are off (170 switched off officially, Narun Tower kept on by K271):
[quest-coverage-17.md](quest-coverage-17.md).

## 3. Monsters

| What | 2026-12-04 | 2026-12-17 | Difference |
|---|---:|---:|---|
| Rows of the monster table (`monster-info.jsonl`) | 1,104 | 1,105 | one new monster, Hexcaller 70037; none gone (five ids have two rows in both builds) |
| Monsters that attack a player on sight | | | 77 lost the trigger (`WithinDistanceTriggers` empty now). The world maps their rows name (a monster can name several): Protean's renewed level 45, Lunaskar 44, Haddar 30, Hagard 30, Death Valley 2, Isle of Conquest 1 |
| New member `AttackSetting.Melee.MeleAtackSpeed` | absent | 0.8 in 109 rows, 0.0 in 996 | meaning unresolved (R-PROTO-1), dropped by the import |
| Other columns | | | the animation class of 10 rows (a path); nothing else |

Level, health, defence and experience of a monster are not in the client in either build; they are server values
(`content.npc_stat`; Hexcaller's are guessed, register section "Quests (Phase 5)"). Details and the patch notes
against the data: [../data/build-17-tables-diff.md](../data/build-17-tables-diff.md) sections 1, 4 and 6.

## 4. Drops

| What | 2026-12-04 | 2026-12-17 | Difference |
|---|---:|---:|---|
| Monster drop rows (`RATE_INFO_MONSTER`) | 3,706 | 3,189 | −517 |
| Monsters with a drop list | 754 | 753 | the lists of 90025 and 90026 are gone (2 rows), Hexcaller 70037 has a new one (7 rows) |
| Lists of the same monster | | | 233 equal, 518 shorter (514 by one entry, 4 by two), 1 of the same length with another content, none longer |
| What left the shortened lists | | | drop groups: 11002 from 447 lists, 11003 from 72, 11001 from 3; one item entry |
| Drop pools (`RATE_INFO_MONSTER_POOL`) | 188 pools, 2,949 rows | 185 pools, 2,937 rows | 3 pools gone, none changed |
| Chest and exchange tables (`RATE_INFO_EXCHANGE` and its pool) | 1,695 and 936 rows | the same | byte-equal |

The chances on the new lists were measured from the official recordings (K266) and wait to move with the switch
(`migrations/build-2026-12-17/content/9004_measured_list_chances.sql`, which also deletes the 524 slots that lie beyond
a monster's new list, K308 (2)); the last measuring run: `data/official-values/build-2026-12-17/last-run.md`.

## 5. Maps

| What | 2026-12-04 | 2026-12-17 | Difference |
|---|---:|---:|---|
| Level and actor packages read (`level-actors.jsonl`) | 214 | 216 | 7 added, 5 gone, 66 changed |
| World map points (`worldmap-pois.jsonl`) | 1,764 | 1,765 | +1 |
| Data assets (`pak_data_assets.jsonl`) | 1,953 | 1,954 | +1 |
| DataTables of ours (`pak_mmo_datatables.jsonl`) | 154 | 149 | 5 gone, 11 changed |

Added: the renewed levels of Haddar and Lunaskar under `/Game/Maps/REMAKE`, three New Year decoration levels
(Dorion, Lunaskar, Protean), the gathering object `Lv_1_XmasTree` and the gate `BP_JailEscape`. Gone: the older
`LunaskarKingdomNew` level outside `REMAKE` and four Lunaskar crystal mine sublevels. The nation zones 1000 to 4000 are
played on the renewed levels (content 0171, K263); Dorion 7000 keeps its level with new content. Per level, the six
World Partition maps and how each file is read again: [../tools/level-data-17.0.0.md](../tools/level-data-17.0.0.md).
Ground grids and navigation meshes of 17.0.0 are committed under `data/zones/2026-12-17` and `data/navmesh/2026-12-17`.

## 6. Items, sets and skills

| What | 2026-12-04 | 2026-12-17 | Difference |
|---|---:|---:|---|
| Items (`ITEMBASE`) | 2,832 | 2,834 | 2 new (508220000, kind 21; 800655000, kind 22), none gone, none changed |
| Item extension rows (`ITEMEXT_0` to `_44`) | 27,682 | 27,711 | +29 rows in 12 tables; 9 more tables changed without a new row; 25 byte-equal |
| Set bonuses (`SET_ITEM`) | 5,995 | 6,045 | 50 added, none changed; `SET_ITEMEXTRA` byte-equal |
| Skills (`MAGIC`) | 1,891 | 1,894 | 3 added (30318808 to 30318810), 3 changed (30028684 to 30028686) |
| Skill rows of type 18 / type 4 | 223 / 740 | 226 / 740 | 3 added / some rows changed |
| Bonus limits (`BONUS_CLAMPLIMIT`, `BONUS_MAXLIMIT`) | 51 / 60 | 51 / 60 | values changed, no row added |
| Shop (`SELLINGITEM`), level experience, premium, gathering tools and bonus, rune gear score, change item | | | byte-equal |

An item number of the client is its base row and an extension row: Santa's Sleigh 810450450, for example, is one of
the new rows of `ITEMEXT_22`. Which item change of the patch notes each changed row carries was not compared here; the
open points of the patch notes are listed in [../data/build-17-tables-diff.md](../data/build-17-tables-diff.md)
section 4, written before the 17.0.0 dump was in the snapshot.

## 7. The protocol

Not part of the snapshot: the network version is the same; three TCP records grew (the login result by one byte, the
compact spawn entry by one byte, the zone info by four); town NPCs and gathering nodes are spawned actors now; 857
call numbers are verified in the 17.0.0 layer `catalog/builds/2026-12-17`.
[../phase-4/build-17-report.md](../phase-4/build-17-report.md).
