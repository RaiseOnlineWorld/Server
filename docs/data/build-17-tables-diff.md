# Content tables of client 17.0.0 (2026-12-17) against 2026-12-04

**Basis:** K238 (3), K36. **Compared:** our snapshot `data/builds/2026-12-04` with the packages of the installed client 17.0.0, exported by task snapshot-17 with the type list of 2026-12-04 (sha256 `7e0cbd2d…`). Quests and levels have their own tasks (`phase-5/quests-17`, `phase-4/snapshot-17`). **Status:** values read from the packages are `verified`; what stands only in the client's own database is **not read yet** and is named so.

Lists: [build-17-tables-diff/](build-17-tables-diff/), written by `tools/build-tables-diff/compare.py`. Run it again when the final `ro-uexport` files of 17.0.0 are there.

## 1. In plain words

| Area | Old | New | What is different |
|---|---:|---:|---|
| Monsters and NPCs | 1,104 | 1,105 | **1 new: Hexcaller (70037)**. None gone, none renamed |
| Monsters that attack a player on sight | 671 | 594 | **77 stopped**; nobody got it anew |
| Monster attack speed | no such value | 109 set | **New value 0.8** for 109 monsters, 0 for all others; meaning open (section 5) |
| Level, HP, defence, experience of monsters | – | – | Not in the client's files, before and now. Only the server knows them |
| Mounts | 48 | 49 | **New: Santa's Sleigh (item 810450450), speed 920**. The fastest mounts have 1,100 |
| Fishing rods | 29 | 39 | **10 new entries: Enhanced Unique Fishing Rod +1 to +10**, with the values of the +0 rod. The items existed; the entry that makes them a rod was missing. This fits the repaired rod of the patch notes |
| Craft: rare stones | one reward | all rewards | **5 recipes now give all their rewards**: Bloodstone, Fury of Goliath, Luna's Tear, Manastone, Soulstone. The notes name the first one, "Exceptional Ruby + Sapphire" |
| Craft: Christmas | off | on | **6 recipes switched on**: Snowman, both Christmas Present Boxes, Xmas Cloak, Costume Body, Costume Helmet. The cloak recipe gives item 810650000 instead of 820631000. Amounts are unchanged |
| Chat commands | 77 | 78 | New: `/playerinfo <name>` |
| Gathering | | | New object: Xmas Tree, level 1 |
| Collection race | 1 | 0 | The old event list and its rules are gone from the client; only the window is left |
| Skill effect 11101 | hand | point of impact | Where the flying effect starts; a picture only |
| Awakening levels, runes, dungeons, event calendar, teleport gates, skill trees, upgrade boosters, item exchange, dismantling, rewindable upgrade, fish, profession levels, character creation | | | **No change** |
| Items, sets, skills, shops, level experience, premium, chest and drop pools | ? | ? | **Not readable yet** (section 2) |

New items show only where a file points to one: the sleigh, and six new item pictures (31011081, 32011081, 33021081, 34011081, 50822006, 80045045). The full list of new items needs the memory dump.

## 2. Which tables can be read

Per table: [sources.csv](build-17-tables-diff/sources.csv) (one line per table and source file).

| Source of our snapshot file | Lines | Readable now |
|---|---:|---|
| Packages: DataTables, data assets, monster table | 53 | **Yes.** 40 equal, 6 changed, 7 are parts of the monster table |
| `content.profession_level`, so far from a dump | 1 | **Yes, from the packages:** all 900 dumped rows stand in the craft assets of 17.0.0 with the same values |
| Packages of the levels, world map, `DefaultGame.ini` | 20 | Task snapshot-17 |
| Packages of the quests | 11 | Task quests-17 |
| **Client database, only in the memory of a running client** | 38 | **No** |
| `content.class_start` | 2 | Partly: the races come from the packages (unchanged), the start values from COEFFICIENT (dump) |

**Needs a dump of the new client on our own server:** ITEMBASE, ITEMEXT_0 to _44, SET_ITEM, SET_ITEMEXTRA, CHANGE_ITEM, ITEM_RUNEGEARSCORE, MAGIC, MAGIC_TYPE1 to 9 and 18, MAGIC_TRIGGER, LEVEL_UP, COEFFICIENT, CLASS_REDUCE, BONUS_CLAMPLIMIT, BONUS_MAXLIMIT, SELLINGITEM, PREMIUM_ITEM, PREMIUM_ITEM_EXP, RATE_INFO_MONSTER and its POOL, RATE_INFO_EXCHANGE and its POOL, GATHERING_TOOLS, GATHERING_BONUS, RANK_REWARDS, SPESIFIC_TITLE_BONUS, DMCharacterData, QUEST_MANAGER.

Not looked at: constants inside the program (formulas, limits). They stand in no table; comparing them is reverse engineering of the new program.

**The packages alone cannot be imported.** The new mount refers to an item that the old item list does not have, and `mount.toml` allows no missing item. The import of 17.0.0 waits for the dump.

## 3. Proof that the reading is right

| Check | Result |
|---|---|
| Untouched values of the monster table | all 1,104 old rows are equal in every column except three: sight trigger (77 rows), attack speed (new column), animation class (10 rows, a path) |
| DataTables and assets we import | every row equal except those of section 1. A wrong type list would have shifted whole tables |
| Monsters recorded on 2026-12-22 on 17.0.0 (`tools/monster-stats/measured/monsters-seen.csv`) | 22 of 22 rows: id and name in the new table, and the idle speed, chase speed and size noted there equal the new table's. In 18 rows the server was also seen using the idle or chase speed; in four (52001, 52009, 52023, 62002) only other speeds were seen |
| Item ids named in the new files | 4,432 different ones; 4,431 are in our item list of 2026-12-04, the other is the sleigh |

Known wrong, not used here: `FishArea` (its class changed, and the old type list loses its values). The animation kind of 75 gathering objects cannot be compared yet: the exporter used writes one name for five values. The final export tells them apart.

## 4. The publisher's changes in the data

| Patch notes | In the data? | Where |
|---|---|---|
| No attack on sight in five maps | **Found** | Monster rows, `IdleBehaviorConfig.WithinDistanceTriggers`: 77 lists are empty now (section 6) |
| New monster Hexcaller | **Found** | Row 70037: looks like the Soothsayer, does not attack on sight, has no special attacks. HP and the rest: server only |
| Monsters' time between two hits +50 % | **Not found as a number** | A new column exists (0.8 for 109 monsters), but nothing proves that it is this change. Troll 40001 was recorded with 2,769 ms and has 0 there |
| Experience in Hagard and Haddar −50 % | **Not in the client** | Server only: from recordings |
| HP and defence of eight monsters | **Not in the client** | Their rows (70002, 70003, 70004, 70006, 70011, 70014, 70015, 70020) changed only in sight trigger and attack speed. Values: from recordings |
| Mage staffs −30 / −20 % | **Open** | ITEMBASE / ITEMEXT: dump |
| XP Boost Scroll 50 / 40 / 30 % | **Open** | Items and skills: dump |
| Attack Booster, Superior Rejuvenation Potion repaired | **Open** | The table of upgrade boosters is unchanged; items and skills: dump |
| Unique Fishing Rod repaired | **Found** (by inference) | 10 new `MMOFishEquip` assets for items 191387001 to 191387010: level 30, bite time 8 to 12, each bonus 7 |
| Ruby + Sapphire gave one material | **Found** | `bGiveAllReward` is now true, in five recipes |
| Snowman 10 / 2 / 1 / 2; Present Box 1 / 5 / 5 or 100 stockings | **Found, equal** | Recipes; now switched on |
| Santa's Sleigh | **Found** | `DT_MountInfoDB` |
| `/playerinfo` | **Found** | `DT_ChatCommands` |

## 5. What our importer needs

| What | Where | State |
|---|---|---|
| New member `AttackSetting.Melee.MeleAtackSpeed`: the import stops on an unknown member | `tools/ro-import/src/extract/monster_info.rs`, `AI_DROPPED` | written, unbuilt: dropped with the reason "meaning unresolved" (R-PROTO-1). Once resolved: a column `melee_attack_speed` in `content.npc_ai_setting`, beside `ranged_attack_speed` (needs the user's approval) |
| `DT_CollectionRaceInfo` is gone: the import stops on the missing table | `docs/data/mapping/collection_race.toml` | written, unbuilt, as its own commit: `schema_only`. No server code reads the table. Dropping it is the user's decision |
| Row counts in tests that are bound to the build | `tools/ro-import/tests/group_14f.rs:42-46` (1098 → 1099, 1104 → 1105, 11040 → 11050, 3875 → 3803), `group_14d.rs:83` and `group_14e.rs:91` (1098 → 1099), `group_14g.rs` mount (48 → 49), `group_14i.rs:85` (rods 29 → 39), `crates/ro-content/tests/phase3_npc_magic_real.rs:356` and `:447`, `crates/ro-game/tests/npc_spawn_real.rs:288` (1104 → 1105) | at the switch, not before |
| Values for Hexcaller (level, HP, attack, ...) | `content.npc_stat`, server owned | from a recording |
| Other new columns or changed types | | none in the tables read |

The other DataTables that are gone (`DT_BowAnimationMontageDB`, `DT_ChatEmotes`, `DT_CookClassReferentialDB`, and the second spelling `GamePlay/DT_PlayerAwakening`) are in no mapping.

## 6. The rule "no attack on sight"

**It is in the monster rows, not in a map row.** After the import K205 works unchanged on the new rows; no rule per map is needed.

- 77 rows lost their trigger ([monster-aggression.csv](build-17-tables-diff/monster-aggression.csv)). 75 stand in the five maps, two (Bael 70033, Paralyzed Dragonkin 70035) only in Death Valley levels. All still fight back when hit.
- **The notes say "no longer", the data keeps some:** the animals Wolf, Zebra, Bear, Elephant, Boar, Stag, Leopard and Tiger (55001 to 55005, 55007 to 55009), and Lizard Dragon 20002, Undead Champion 20114, Undead Skeleton 20115, Ent 20116 and Wraith 20117 still have the trigger at 5 m.
- Where a monster stands comes from the old levels and the new Dorion and Protean levels. Lunaskar, Hagard and Haddar of 17.0.0 were not read yet.
