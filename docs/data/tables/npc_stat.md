# `content.npc_stat` — server-side NPC/monster values (level, HP, attack, exp, drops, shop): not in the client; filled by observation (K33); all value columns NULL until observed

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned) |
| Rows | 31 seed rows (content migration 0014, K106): the `InitNpcClinet` values of the 31 Dorion NPCs (`npc_init_seed.md`); 72 town NPC rows of every other level (content migration 0039, K187: `npc_init_seed.md` section 7); 140 monster rows (content migrations 0035 … 0037, K161, K162): the monsters of the served kingdoms' spawners, the two parity monsters and Death Valley's monsters (their level group disabled), observed values where recorded and the fill rule of section 7 elsewhere |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `NpcTable : TableRowBase` (0xF0) | columns and types | verified |
| Memory dumps | MMOInstance_C.MonsterList empty in both dumps | not in the client | verified |
| pcap | InitNpcClinet (85 calls, Dorion), TCP 0x03 spawn short bodies (Lunaskar, Death Valley), NPC_C MaxHp/hp | observed values | observed |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`hdko_ref.monsters` / `npcs`: same K_NPC layout; confirms the server table; no values taken (K40).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `npc_id` | `m_sSid` | integer | NPC/monster id (content.npc_template.npc_id; the wire sends it as SpawnSSid) | — | — | no | verified |  |
| `name` | `m_strName` | text | name as the server sends it (InitNpcClinet NpcName) | — | — | yes | verified |  |
| `picture_id` | `m_sPid` | integer | m_sPid | — | — | yes | guessed | meaning unresolved (KO: picture id) |
| `size` | `m_sSize` | real | m_sSize | — | — | yes | guessed | meaning unresolved |
| `weapon_1` | `m_iWeapon_1` | integer | m_iWeapon_1 | — | — | yes | guessed | item id of a weapon by name; not observed |
| `weapon_2` | `m_iWeapon_2` | integer | m_iWeapon_2 | — | — | yes | guessed | as weapon_1 |
| `npc_group` | `m_byGroup` | smallint | m_byGroup ("group" is reserved) | — | — | yes | guessed | meaning unresolved (KO: nation group) |
| `act_type` | `m_byActType` | smallint | m_byActType | — | — | yes | guessed | meaning unresolved; **not** KO's aggression map (`actType` 1..4 passive in KO/HDKO): Rise's aggression is the AI triggers of `npc_ai_trigger` (`docs/phase-3/hdko-npc-ai.md` §2 row 2, §9 item 3); not loaded (Task 14) |
| `npc_type` | `m_tNpcType` | smallint | NPC function type sent in InitNpcClinet (22 merchant, 21 potion merchant, 31 bank/storage, 16 item holder observed) | — | — | yes | verified |  |
| `family_type` | `m_byFamilyType` | smallint | family; copied to the actor (+0xF14). Client code tests it: 180, 181 and 252 never drop a box (monster death 0x1457A0400, `fpl` §5.1); `IsHPRegeneration` (`0x145543630`) tests 180, 181, 251 and 252 (what it decides is not read; `HPTimeChange` does not call it, `fpl` §4.4; every living monster regenerates, `docs/phase-3/guessed-values.md` row "A monster's regeneration", G-P3-131); 250 takes the kill announcement path | — | — | yes | verified |  |
| `npc_rank` | `m_byRank` | smallint | rank | — | — | yes | verified |  |
| `title` | `m_byTitle` | smallint | title (InitNpcClinet NpcTitle); also drives the box drop type: `m_BoxDropType` is derived from it at spawn (0x145798030, `fpl` §5.2; see `box_drop_type`) | — | — | yes | verified |  |
| `selling_group` | `m_iSellingGroup` | integer | shop list (content.npc_shop_item.selling_group_id; 201, 202, 253, 254, 255 observed) | — | — | yes | verified |  |
| `level` | `m_sLevel` | integer | level (InitNpcClinet NpcLevel, TCP spawn level) | — | — | yes | verified |  |
| `experience` | `m_iExp` | real | experience reward; a float in Rise | — | — | yes | verified | N-16 exception: the Rise field is a float, so it stays real (no rounding, K33); open mechanic: how the server turns it into the bigint experience a character gets (truncate, round, carry) is not observed |
| `loyalty` | `m_iLoyalty` | real | loyalty reward; float in Rise | — | — | yes | verified | N-16 exception as experience; open mechanic as experience |
| `maximum_health` | `m_iMaxHP` | integer | maximum HP (TCP spawn maxHp, NPC_C MaxHp) | — | — | yes | verified |  |
| `maximum_mana` | `m_sMaxMP` | integer | maximum MP | — | — | yes | verified |  |
| `attack` | `m_sAttack` | integer | attack | — | — | yes | verified |  |
| `defense` | `m_sDefense` | integer | defense | — | — | yes | verified |  |
| `hit_rate` | `m_sHitRate` | integer | hit rate | — | — | yes | verified |  |
| `evade_rate` | `m_sEvadeRate` | integer | evade rate | — | — | yes | verified |  |
| `damage` | `m_sDamage` | integer | damage | — | — | yes | verified |  |
| `attack_delay` | `m_sAttackDelay` | real | attack delay | unresolved | — | yes | verified |  |
| `speed` | `m_sSpeed` | real | speed | unresolved | — | yes | verified |  |
| `speed_1` | `m_bySpeed_1` | real | speed 1 | unresolved | — | yes | verified |  |
| `speed_2` | `m_bySpeed_2` | real | speed 2 | unresolved | — | yes | verified |  |
| `speed_3` | `m_bySpeed_3` | real | speed 3 | unresolved | — | yes | verified |  |
| `stand_time` | `m_sStandTime` | real | stand time | unresolved | — | yes | verified |  |
| `magic_1_id` | `m_iMagic1` | integer | skill 1 (content.magic) | — | — | yes | verified |  |
| `magic_2_id` | `m_iMagic2` | integer | skill 2 | — | — | yes | verified |  |
| `magic_3_id` | `m_iMagic3` | integer | skill 3 | — | — | yes | verified |  |
| `fire_resistance` | `m_byFireR` | integer | fire resistance | — | — | yes | verified |  |
| `cold_resistance` | `m_byColdR` | integer | cold resistance | — | — | yes | verified |  |
| `lightning_resistance` | `m_byLightningR` | integer | lightning resistance | — | — | yes | verified |  |
| `magic_resistance` | `m_byMagicR` | integer | magic resistance | — | — | yes | verified |  |
| `disease_resistance` | `m_byDiseaseR` | integer | disease resistance | — | — | yes | verified |  |
| `poison_resistance` | `m_byPoisonR` | integer | poison resistance | — | — | yes | verified |  |
| `bulk` | `m_fBulk` | real | m_fBulk | — | — | yes | guessed | meaning unresolved |
| `search_range` | `m_bySearchRange` | real | search range (UE units) | — | — | yes | verified | no row has a value; the AI never reads it: the Idle within-distance trigger of `npc_ai_trigger` is the aggro radius (`hdko-npc-ai.md` §2 row 1); loaded, unused (Task 14) |
| `attack_range` | `m_byAttackRange` | real | attack range (UE units) | — | — | yes | verified |  |
| `tracing_range` | `m_byTracingRange` | real | tracing range (UE units) | — | — | yes | verified | no row has a value; the AI never reads it: the AttackMelee beyond-distance trigger and `npc_ai_setting.idle_maximum_slot_distance` are the give-up and the leash (`hdko-npc-ai.md` §2 row 11); loaded, unused (Task 14) |
| `money` | `m_iMoney` | real | gold reward; float in Rise; the actor takes it truncated to an integer (`InitMonsterInfo` / `SetNpcTable`, `fpl` §9.2), the base of the generator's gold roll (`fpl` §5.3) | — | — | yes | verified | N-16 exception as experience |
| `item` | `m_iItem` | integer | **box mode** of the monster's drops (monster death 0x1457A0400, `fpl` §5.1): below 0 no drops, 0 one roll shared by the loot owner or the owner's party, above 0 one roll per player around the corpse; `ro_content::BoxMode::from_stored`. Not a drop table key: the drop table is found by `npc_id` (`monster_drop_table.md`) | — | — | yes | verified | refutes the former reading "drop table of the NPC" (Task 13b, K143) |
| `direct_attack` | `m_byDirectAttack` | smallint | m_byDirectAttack | — | — | yes | guessed | meaning unresolved |
| `magic_attack` | `m_byMagicAttack` | smallint | m_byMagicAttack | — | — | yes | guessed | meaning unresolved |
| `group_special` | `m_byGroupSpecial` | smallint | m_byGroupSpecial | — | — | yes | guessed | meaning unresolved |
| `summoned` | `m_Summoned` | smallint | m_Summoned | — | — | yes | guessed | meaning unresolved |
| `dagger_resistance` | `m_sDaggerR` | integer | dagger resistance | — | — | yes | verified |  |
| `sword_resistance` | `m_sSwordR` | integer | sword resistance | — | — | yes | verified |  |
| `axe_resistance` | `m_sAxeR` | integer | axe resistance | — | — | yes | verified |  |
| `mace_resistance` | `m_sMaceR` | integer | mace resistance | — | — | yes | verified |  |
| `spear_resistance` | `m_sSpearR` | integer | spear resistance | — | — | yes | verified |  |
| `bow_resistance` | `m_sBowR` | integer | bow resistance | — | — | yes | verified |  |
| `jamadar_resistance` | `m_sJamadarR` | integer | jamadar resistance | — | — | yes | verified |  |
| `mage_magic_resistance` | `m_sMageMagicR` | integer | mage magic resistance | — | — | yes | verified |  |
| `maximum_gold_drop_level` | `m_sMaxGoldDropLevel` | integer | highest player level that still gets gold: below 1 = no limit; a looter above it gets no gold entry (drop generator 0x1457921B0, `fpl` §5.3) | — | — | yes | verified |  |
| `maximum_experience_drop_level` | `m_sMaxXPDropLevel` | integer | highest player level that still gets experience: below 1 = no limit; a member above it takes no part (`fpl` §1.2) | — | — | yes | verified |  |
| `action_point` | `m_sActionPoint` | integer | action points reward | — | — | yes | verified | meaning verified: copied to the actor by `InitMonsterInfo` and a reward input of `RecvUserExpServer` beside experience and loyalty (`formulas-progression-loot.md` §1.2, §9.2); the actor member is `AICharacter_C.LootActionPoints`. K324: the server pays no kill from it (only the listed bosses give action points, `ro_game::progression::action_points`) |
| `quest_task_up_type` | `m_sQuestTaskupType` | integer | who gets kill credit (EQuestTaskUpValueTypes, see 14d) | — | — | yes | guessed | 14d report |
| `box_drop_type` | `m_BoxDropType` | smallint | InitNpcClinet BoxDropType: mirrors MMO_Native_Player.m_BoxDropType (NPC_C RepLayout handle 54); not an NpcTable member; added by content migration 0014 (K106). The client derives it from `title` at spawn (0x145798030, `fpl` §5.2: 0, 1, 2, 4, 5, 6, 8 as is, 3 and 7 rolled, only while a runtime switch is on) and it selects the loot owner rule (`fpl` §5.1); the value sent is that result | — | — | yes | verified | plain uint8, no enum (G-P1-04); a non-zero value needs G-P1-04's enum check first |

### 2a. Guessed columns

- `picture_id`: meaning unresolved (KO: picture id)
- `size`: meaning unresolved
- `weapon_1`: item id of a weapon by name; not observed
- `weapon_2`: as weapon_1
- `npc_group`: meaning unresolved (KO: nation group)
- `act_type`: meaning unresolved; not KO's aggression map (the AI triggers decide aggression)
- `bulk`: meaning unresolved
- `direct_attack`: meaning unresolved
- `magic_attack`: meaning unresolved
- `group_special`: meaning unresolved
- `summoned`: meaning unresolved
- `quest_task_up_type`: 14d report

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_stat_pkey` | (npc_id) |  |
| Foreign key | `none` | npc_id in npc_template or npc_server_template (test) | see decision 2 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Overrides only (K52/K62) | NPC drops and properties stay exactly as imported / observed for every zone, map and event; a change is made only through an override table that the import never touches, never by editing or copying the NPC row | data / SDK |
| 2 | One row per NPC (K62) | npc_stat is keyed by npc_id only, with no zone, map or event column; a value differing per zone would be an event/zone rule override (14h), never a second NPC row | data / SDK |
| 3 | Server-owned table (consequence of K46/K52, not a choice) | observed and operator values must live outside imported tables (K46, K52); the plan text "empty columns in npc_template" is realised as this table; every value carries its own status in npc_stat_value_status | data / SDK |
| 4 | No foreign key on npc_id | values exist for client templates and for server-only actors (npc_server_template, e.g. the Death Valley towers); a column cannot reference both. Test: every npc_id is in npc_template or npc_server_template | data / SDK |
| 5 | Floats kept as floats | m_iExp, m_iLoyalty, m_iMoney are FloatProperty: no bigint (N-16 conflict, stated) | data / SDK |
| 6 | The Phase 3 monster rows follow one written fill rule (K132 Q5 = A, K161) | the client holds no monster value; the recordings give 17 monsters' level, HP and MP, two experiences, two gold ranges and the fits of section 7; every other value comes from the rule of section 7, status `guessed` with the rule in its basis (R-PROTO-10) | Task 35 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Every value column | combat, drops, shops (Phases 3-4) | observation list in the 14f report; Phase 3 monsters: section 7 (a later observation replaces a guessed value with its status row) |
| 2 | The Death Valley monsters (38): on since Phase 5 (K219 (1), content 0111) with guessed values | – | observations replace the values; gap G-P3-140 |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** 31 Dorion NPCs (`npc_init_seed.md` section 6; `tools/ro-import/tests/group_14j.rs`, `crates/ro-content/tests/load.rs`). The 102 Phase 3 monsters of content 0035 and 0036 (K161, K162): each combat-ready with 31 values and their 31 status rows, 77 values observed, every monster with its `attack_delay` (three observed, 1240 ms guessed for the rest); Mountain Harpie 70002 defence 343 and poison resistance 233 observed (the middle of the P-DMG range, recomputed with the ported damage bodies), Turtle 52001 the rule's level 5, 59 HP, 461 MP, damage 6, defence 27, resistances 19, money 137, experience 20; the 38 Death Valley monsters stored with all 31 values guessed while their level group `L_IsleOfConquest_Revize/level` is disabled (`crates/ro-content/tests/phase3_npc_magic/phase3_rows.rs`; the seed keeps the group disabled and fills its points: `ro-import::level_spawner`; the served levels schedule every point: `ro-game::npc_spawn_real`, `ro-content::phase3_npc_magic_real`).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

## 7. The Phase 3 monster rows (content 0035 … 0037, K161, K162)

Approved 2026-12-15 (K161, and K162 for `attack_delay`; the approval table `.superpowers/sdd/2026-12-11-phase-3-combat/task-35-approval-table.md`). **Counts** (K161 says 2958 values, the approval table's count, one column short): content 0035 stores 102 rows × 30 values = 3060 (74 observed); content 0036 adds their `attack_delay` (3 observed, 99 guessed): 102 × 31 = 3162 values, 77 observed; content 0037 adds Death Valley's 38 rows × 31 = 1178 values, all guessed (137 guessed attack delays in all). The 140 monster rows hold 4340 values: 77 observed, 4263 guessed. 102 rows: the monsters of the spawner slots and boss points of the served kingdoms' default levels (`L_Dorion` 28, `L_LunaskarKingdom` 70, `L_ProteanKingdom` 71; 100 distinct) and the two Haddar parity monsters (Mountain Harpie 70002, M1 of the parity tests and the drop monster M2; Cunning Harpie 70003). Death Valley's 38 monsters have their rows too (content 0037), all values guessed by the same rule, and are **disabled** (K161): content 0037 writes their level group `L_IsleOfConquest_Revize/level` with `is_enabled = false` and its zone 6000 link. The spawn loader and the spawnable report honour the switch; the spawn seed compares a group and a zone link by `level_path` only, so it finds both "same", never switches the group on and adds the level's points to it (`level_spawner/seed_row.rs`, `diff.rs`). An operator who enables the group gets all 38 monsters (gap G-P3-140). The header of content 0035 states that no such switch exists; that statement is wrong (corrected in 0037 and here; 0035 is left unchanged). Each row has 31 values: `level`, `maximum_health`, `maximum_mana`, `damage`, `defense`, `hit_rate`, `evade_rate`, the six resistances, the seven weapon-kind resistances and `mage_magic_resistance`, `experience`, `money`, `item`, `title`, `family_type`, `npc_rank`, the two drop levels and `box_drop_type` (content 0035, K161), and `attack_delay` (content 0036 and 0037, K162); 77 of the 4340 values of the 140 rows are observed, none of Death Valley's.

**Observed** (status `observed`): level, maximum HP and MP and box drop type of the 17 monsters seen in s2c 0x03/0x05 entries (Chicken, Manki, Monkster, Zombie Hammerman, Beast, Frost Soldier, Treant, Stalker, Bandit Mage, Axe Brute, Saboteur, Fat Ogre, Poisonous Rock, Charming Centaur, Flame Rock, Mountain Harpie, Cunning Harpie); the experience of Mountain Harpie (4692, kill 1 of P-EXP) and Cunning Harpie (11956); Mountain Harpie's `defense` 343 and `poison_resistance` 233 (the middle defence of the P-DMG range 335 … 352 under the ported `GetDamage`, then the middle of the resistances 198 … 269 that fit at it; protocol §8.3 as amended by K161) and `money` 1613 (the middle of the P-GOLD range 1564 … 1662); Cunning Harpie's `money` 1779 (the middle of 1460 … 2098, one amount); the `attack_delay` of Mountain Harpie (1240 ms), Stalker (1170 ms) and Bandit Mage (1520 ms), the median gap between two of their hits on the observation priest (K162; `official-session-mining.md` §6).

**Fits under a guessed form or input** (status `guessed`): the `damage` of the 7 monsters whose hits on the priest were recorded (the middle of the range for which every hit lies inside HDKO F7 followed by the ported priest passive; Mountain Harpie 1806); the `defense` of Bandit Mage, Stalker, Treant and Cunning Harpie (the middle of the range their recorded hits allow at the resistance of r6).

**The fill rule** (status `guessed`; `L` = the level, observed or r1):

| Rule | Column(s) | Value |
|---|---|---|
| r1 | `level` | lowest `MinLevel` of the monster's kill quests (client quest assets, `KillTasks`) + 4: the lower middle of (observed level − lowest quest `MinLevel`) over the 20 observed monsters with a kill quest (0 … 8) |
| r1a | `level`, no kill quest, not a boss | the lowest r1 level of its map (Lunaskar / Protean 29, Death Valley 64) |
| r1b | `level`, a boss point without a kill quest | the highest level of its map + 5 (Dorion 29, Lunaskar / Protean 68, Death Valley 93) |
| r1c | `level`, training dummies | 1 |
| r2 | `maximum_health` | trunc(exp(3.6048243724837485 + 0.09567952811008364 × L)) in `f64`: the least squares fit of ln(HP) on the level over the 22 observed monsters (the stored values use these full-precision coefficients; the four-digit ones of content 0035's basis text give 15 values one lower) |
| r3 | `maximum_mana` | trunc(exp(5.93664539759547 + 0.039707730391456114 × L)) in `f64`: the same fit for MP |
| r4 | `damage` | trunc(max HP × 1806 / 16480): the middle damage-per-HP ratio of the 9 monsters with hits taken |
| r5 | `defense` | trunc(272 × L / 49): the middle defence-per-level ratio of the 7 monsters with hits dealt |
| r6 | the six elemental resistances | trunc(233 × L / 60): proportional to level through Mountain Harpie's fitted poison resistance |
| r6w | the seven weapon-kind resistances and `mage_magic_resistance` | 0 |
| r7 | `hit_rate` | max(1, round(e^−2.842 × L^1.874)): HDKO's level pattern, `guessed (HDKO)` (K138) |
| r8 | `evade_rate` | max(1, round(e^−1.291 × L^1.652)): HDKO's level pattern, `guessed (HDKO)` |
| r9 | `experience` | trunc(max HP × 0.349): the geometric mean of the two observed experience-per-HP ratios; training dummies and the two seasonal Death Valley monsters (Santa Claus, Ramadan Drummer) 0 |
| r10 | `money` | trunc(27.55 × L): the geometric mean of the two observed money-per-level ratios; training dummies and the two seasonal Death Valley monsters 0 |
| r11 | `item` (box mode) | 0 (one shared roll): every observed kill dropped a box; training dummies −1 (no drops) |
| r12 | `maximum_gold_drop_level`, `maximum_experience_drop_level` | L + 10 for the kingdom and Death Valley monsters (the six zero-reward observations allow 0 … 18); the two Haddar monsters 0 (no limit: a level-82 priest got both); training dummies 0 |
| r13 | `box_drop_type` | 0 (the client derives it from `title` only with the runtime switch `0x14C48DF4C` on, compiled 0) |
| r14 | `title`, `family_type`, `npc_rank` | the client template's (`npc_template`) |
| r15 | `attack_delay` (milliseconds, as the AI reads it) | 1240: Mountain Harpie's observed interval, the middle of the three observed monsters (K162); the training dummies have it too, but never attack: their client AI row has no aggro and answers damage with `SleepNpc` (no reaction), so they never take a target |

**Official values since (K238, content 9001 on).** Generated migrations put measured values over the guessed ones of this rule: level, HP, MP, attack, defence, poison resistance, swing interval, experience and gold, each with its status row (`observed`, or `guessed` with its interval). The source is `data/official-values/monster-values.csv`; the rules and the one command are in `data/official-values/README.md`. An observed value of the table above is never overwritten. The counts above are those of the hand-written migrations. What a rule derived from a value that changed still holds the amount of the old value: r6 to r8 (from the level), and r9 and r10 where no experience or gold was measured. For r9 (from the HP) these are 40002, 40018, 52013, 52014 and 52018 (52018: HP 365 to 1850); for r10 (from the level) 40002, 52013 and 52018. They stay `guessed` until a recording measures them. **Rules r4 and r5 are replaced** (K244 (3)): attack = trunc(0.227 × L^2.10), defence = trunc(7.99 × L^0.98), at the official level where one was measured, for every monster nobody measured; the training dummies keep their values. The rule stands in one place, `tools/capture-content/rules.py`; 9001 carries its values. It was fitted on ordinary monsters up to level 68, so a boss far above that is an extrapolation; it holds for bosses for now, and every newly measured boss or elite is compared with it (K245 (4)). **Family estimates in front of the rules** (K355, K357 (1), content 9009): HP (r2), attack and defence of a guessed, never-measured value take a factor of the monster's family fitted on the measured monsters (`tools/monster-family`, `data/official-values/family-estimates.csv`, `docs/research/monster-stats/2026-12-26-family-estimates.md`); boss HP and HP above level 72 stay with r2 until a recording names them; still `guessed`, and a measurement replaces them. **Rule r12 is withdrawn** (K242 (5), content 0161): both drop-level limits are 0, because a recording shows gold and experience up to 30 levels above a monster and the rules by level difference are in code; Bandit Mage, Poisonous Rock and Flame Rock keep 81. The experience of the two Harpies is the base calculated from the observed amounts (9384 and 11956, guessed).

Not written: `name`, `npc_type`, `selling_group` (no `InitNpcClinet` seed), `attack`, `loyalty`, `action_point`, the speeds and ranges, the three skills and the unresolved columns of section 2a. The register (`docs/phase-3/guessed-values.md`) has one row per rule; a later observation replaces a guessed value together with its status row (a later content migration).

**M1's Θ, scanned in full.** The approval's analytic mirror of the ported bodies (Task 35 step A, `tmp/t35/theta.py` of the task worktree) scanned every defence 0 … 1499 with every poison resistance −249 … 1499 and found Θ inside defences 335 … 352 and resistances 174 … 325 (819 pairs), the same set the Rust port's sweep of 330 … 357 × 160 … 340 gives (`ro-game::npc_spawn_real::the_middle_of_m1_theta_is_the_stored_row`); the middle is the lower middle of each even count, defence 343 of 18, then resistance 233 of the 72 that fit at 343.

## 8. The Phase 5 monster rows (content 0111, K219)

54 rows × 31 values by the rule of section 7, 20 observed: 33 monsters of the Haddar and Hagard maps (70001 to 70036 without the two of section 7, 70028, 70033 and 70035, which do not stand there; Bear 55003 and Elephant 55004, which the plan had not counted), Oakenna 84101 (the dead-spawner slots of Death Valley, a class that does not spawn yet), the quest wheel's targets 20112 and 20113 (no spawn point in any level) and the 18 monsters of Narun Tower. Death Valley's level group is switched on by the same migration.

- **Observed:** level, maximum HP and MP and box drop type of Tyrant (72, 54400, 5492), Gloomgong (68, 37900, 641), Venom Golem (65, 13870, 5492), Lizardman (61, 21200, 5491) and Ogre 70021 (70, 51820, 5491), the "fit anchors" of the approval table.
- **Own fits** (guessed form): Gloomgong damage 2579 (2445 … 2713) and defence 371; Ogre damage 4374 (3331 … 5418) and defence 834 (two hits each way, so a weak fit). The same arithmetic gives the six stored fits of section 7 again.
- **r12** is 0 (no limit) in the Haddar and Hagard maps: a level-82 character was rewarded by both observed monsters of the map; level + 10 would stop a level-85 player at most monsters of a map for levels 59 to 85. The other rows have level + 10.
- **The highest levels are extrapolated:** the rule was fitted on levels 4 to 72. Monsters above that (79 to 88 here, up to 93 in Death Valley) get 70,000 to 270,000 HP and an attack term that kills a level-82 character in one or two hits.
- **Drops:** `ro-import copy-drops` gives them their client drop lists with the K172 placeholder chances, as every monster; it needs no migration. 70036 has no client list, so it drops nothing.

`crates/ro-content/tests/phase5_zones/monsters.rs` recomputes every row from the quests and the rule.

Since content 9005 (K268, 2026-12-23) the generated migrations give these rows the attack and defence of K244 (3) (`tools/capture-content/rules.py`), but for Ogre 70021, whose own fit stands, and Gloomgong 70009, whose attack, defence, poison resistance and attack delay its recorded hits gave (the monster fit of K268). The test takes those values from `data/official-values/monster-values.csv`.

**The quests of client build 2026-12-17** (content 0332, Phase 5 Task 1c): since the switch the rule reads the quests of the served build. Their Haddar quests ask for other levels, so rule r1 gives six castle monsters another level: 70004 71 (SweepingHarpies 67 + 4), 70005 69 (DefeatWingedMaidens 65), 70010 and 70016 74 (DefeatUndeadKings, DefeatGravecrawlers 70), 70029 and 70032 80 (RepeatableXA, RepeatablePD 76); content 0332 writes their level and the values r2, r3 and r6 to r10 derive from it (only where the row still holds 0111's level), content 9008 attack and defence by K244 (3). 70011 keeps its observed 65; 70034 has a kill quest now (RepeatableUD, 60): rule r1 instead of r1a, the same 64.

## 9. Sevenfold's monsters (content 0304, Phase 5 T5b)

8 rows × 31 values, all guessed: Oakenna 84001, Slythera 84002, Aqualon 84003, Nightwatcher 84004, Nysira 84005, Kalemor 84006, Lightwarden 84007 and DarKhan 84008, one body in each of the 47 field slots of `L_SevenFold`.

- **Level 88, rule r1z** (new): no monster of the map is a kill target, so r1a ("the lowest r1 level of its map") has no level to take. The level is the lowest `MinLevel` of the quests that need the zone (`NeedZones` 7500: AyazAtaLunaskar and AyazAtaProtean, both 84) + 4, r1's offset. The client gives no other hint: the monster table has no level, the eight differ only in scale (1.0 to 2.0). The same monster Oakenna stands in Death Valley as 84101 with 64 (r1a of that map).
- **Attack and defence by K244 (3)** (trunc(0.227 × L^2.10) = 2750, trunc(7.99 × L^0.98) = 642), not r4 and r5: the rule since K244, written directly, so the official-values generator finds no r4 or r5 cell here.
- **Drop level limits 0** (K242 (5), content 0161), the rest by section 7 (HP 166812, MP 12468, resistances 341, experience 58217, gold 2424, attack delay 1240 ms).
- **Drops:** 84001 to 84007 have three client list entries each (an own item 385071000 to 385077000, group 2003 and item 389020000); `ro-import copy-drops` copies them with the K172 placeholder chances, no migration. DarKhan 84008 has no client list, so it drops nothing.

`crates/ro-content/tests/phase5_zones/maps.rs` (`the_sevenfold_monsters_follow_the_fill_rule`) recomputes every row.

## 10. The Christmas monsters (content 0177, K268)

Snowman 62002 and Chestmunch 62006 of client 17.0.0: level 70, HP 200 and MP 25 observed (the server's monster entries of the official recording of 2026-12-22, 15 each); the rest by the rule of section 7 (title, family type and rank from the client template: 0, 0, 0 and 0, 13, 0). Content 9005 gives them K244 (3)'s attack and defence and the Snowman its measured swing interval (3090 ms, rough). The Snowman takes a fixed 20 per hit officially (`docs/phase-5/monster-stats-measured.md` section 2.1); no column here expresses it, so our server computes its damage from the defence until a family type does.

## 11. The dungeon monsters (content 0927, P11, 2026-12-30)

230 rows × 31 values: every monster a selectable difficulty of the nine dungeons of `DT_DungeonInfoDB` spawns (the
`dungeonSpawner_C` lists, the index is the difficulty; the held `2ndBoss` slots; the final bosses, Kaleb's switched-off
`1Goblinler` among them; Kaleb's wave lists). Before, no dungeon monster had a row (content 0311, gap G-P5-20), so a
room left every one of them out ("dungeon monster without combat values"). Written by
`tools/monster-calibration/dungeon_rows.py` from the snapshot of build 2026-12-23; a monster with a hand-written row
or one a field or boss point spawns is left to its own row.

**Rule r1d (level):** the base level of a difficulty is the lowest entry level of its `DT_DungeonInfoDB` range (the top
of the range where anyone enters, `1-85`); `NOT ACTIVE` and difficulties past the table's list count not.

- Land of Despair (15000) EASY: the level the official server sent (observed 2026-12-26, K357).
- Land of Despair's other difficulties: the EASY level of the same slot + (base level − 55).
- Every other dungeon: base level − 3 for a regular monster, + 9 for a boss (rank 255): the rounded mean offsets of the
  measured Land of Despair EASY monsters (regulars 44 … 60, boss 64, against 55).
- A monster several difficulties or slots name takes the lowest level they give.

The other values follow section 7 with K244 (3) attack and defence (K245 (4): bosses too) and no drop level limit
(K242 (5)), as section 9. **K414 (6) (user, 2026-12-30):** the 27 HARD, HELL and DEATH monsters of Land of Despair take
the measured value of their EASY twin (the EASY monster of the same slot) times the ratio of the K400 fit's curve
between the two levels, for HP (exp(−1.0407 ln L + 0.5996 ln² L)), MP (L^1.265), attack (exp(0.5662 ln L + 0.2745
ln² L)) and defence (L^1.150), and the twin's swing interval: a harder difficulty is never weaker than EASY. 132 cells,
`guessed`, basis "K414 (6) …" (`tools/capture-content/base.py` `DERIVED`: no target of the calibration). Ogre 91001's
attack was only seen, so the attack of its three twins stays with the rule and the fit (monotone in the level). Then the generators put the measured EASY values over them (content 9018: HP, MP, attack,
defence, poison resistance, swing interval, K357 (9), tagged "Land of Despair EASY") and the K400 calibration fits
every other value nobody measured (content 9019). `tools/monster-calibration/test_dungeon_rows.py` recomputes the
migration; `crates/ro-content/tests/phase7_events_real/dungeon_monsters.rs` checks that every monster of every selectable
difficulty can fight.

## 12. Death Valley's monument and portals (content 1032, K415 (10), 2026-12-30)

4 rows × 31 values: Nation Crystal 65001 (the Monument of Fate of `monomentSpawnernat7_0`, also Arden Valley's monument)
and the portals Acid 65014, Lava 65015 and Void 65016 (`PortalTimeSpawner_C` of `L_IsleOfConquest_Revize`; RE A8). The
user chose to spawn them now as persistent guessed spawns (`SpawnerClass::stands_with_its_level`), so they need combat
values. Level 93 by rule r1b (a boss point without a kill quest: the highest level of Death Valley + 5; they stand on
`bossPoint_C`); every other value the section 7 row of that level (the values of
`tools/monster-calibration/dungeon_rows.py` `values`), title, family and rank the template's (0, 0, 0); all guessed. The
K400 calibration then fitted what nobody measured (content 9020: the swing interval and the other fitted columns of
the four). Haddar's and Hagard's portals (65012, 65013) have no row and do not spawn.

## 13. The guard tower 100000 (content 1040, Phase 11 BATCH21-M, 2026-12-31)

1 row × 32 values: NPC 100000, the `SSid` of every placed `AICharacter_ChildKule_C` (the guard towers). Its name `Tower`, level 70,
maximum HP 1,000,000 and MP 2000 and box drop type 0 are observed (the 26 `Tower` monster entries of the Death Valley
recording D6A-V, `docs/phase-3/observation-offline.md` section 3); attack, defence, hit, evade and resistances follow
section 7 at level 70 (K244 (3) attack and defence); experience 0, money 0 and item −1 (no reward: the level's
`LootExp`, `LootCoin` and `LootLoyalty` are 0 on every tower); title, family and rank the template's (0, 23, 0);
`attack_delay` 1240 ms (r15). The monster entry sends the name instead of the template's `Oracle` (K420: `npc_stat.name`
where set). Everything but the observed five is guessed
(`docs/phase-11/guessed-values-batch21-towers.md`). The K400 calibration has not been run over this row.
Content 1041 adds its `npc_type` 62 (guessed): the `NpcType` of the `InitNpcClinet` a tower's body sends after its
open, which the client writes to `+0xF14` and its `isGuardTower()` reads (62 or 63; RE 924a958e6, cbcca1b50).
