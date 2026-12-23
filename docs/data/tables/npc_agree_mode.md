# `content.npc_agree_mode` — a mode of an HP/time trigger turn of a template (AgreeHpTurns): skill, summon, flee, teleport ... when the trigger fires

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_agree_mode` |
| Rows | 240 templates with turns, 287 turns, 589 modes -> 589 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |
| Enums | Enum_BehaviorType, Enum_ScanType, Enum_MessageTag, Enum_IdleType, Enum_PatrolType (Blueprint enums), EAIBehaviorType, TagTrigerGroup, TagTrigerMoveType, AgreeTringerInfo, AIAgreeModeAtack (native) from the dump | enum values | verified |
| pcap | TCP 0x84/0x09 ACTOR_AI_HP_TURN_UPDATE and short body aiHpTurn (0 in the captures) | turn index on the wire | observed |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`monster_summons` has the summon idea; nothing taken (Rise defines it).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `row_name` | `RowName` | text | MonsterInfoDb row key ("7101", "8325_0"); covers npc_template and npc_template_variant | — | — | no | verified |  |
| `npc_id` | `NpcId` | integer | number of the row key (= npc_template.npc_id for unsuffixed rows) | — | — | no | verified |  |
| `turn_index` | `TurnIndex` | smallint | 0-based index in AgreeHpTurns; the wire field aiHpTurn (TCP 0x03 short body, 0x84/0x09) is the turn the actor is in | — | — | no | guessed | the link wire aiHpTurn -> this index is inferred from the names |
| `mode_index` | `ModeIndex` | smallint | 0-based index in AgreeModeList | — | — | no | verified |  |
| `is_debuff_agree_mode` | `DeBuffAgreeMode` | boolean | DeBuffAgreeMode | — | — | no | guessed | meaning not traced |
| `help_monster_id` | `HelpMonsterID` | integer | monster called for help; 0 in all rows | — | — | no | verified |  |
| `health_threshold` | `HpPercent` | real | HpPercent: HP level that fires an HP trigger; source number unchanged: 0 .. 0.9 in 587 rows, 70.0 in 2 rows (templates 21011 and 70027, both HPTringer + CenterRegionSkill) | — | — | no | guessed | unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them; unit: 0-1 fraction (K63) |
| `health_trigger_maximum_wait_seconds` | `HpTringerMaxWaitSeconds` | real | HpTringerMaxWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed; source spelling Tringer |
| `health_trigger_minimum_wait_seconds` | `HpTringerMinWaitSeconds` | real | HpTringerMinWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed; source spelling Tringer |
| `health_trigger_wait_seconds` | `HpTringerWaitSeconds` | real | HpTringerWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed; source spelling Tringer |
| `trigger_info` | `Info` | smallint | trigger kind: TimeTringer, RandomTimeTringer, HPTringer | — | AgreeTringerInfo | no | verified |  |
| `maximum_trigger_count` | `MaxTringerCount` | integer | how often the trigger can fire | — | — | no | verified |  |
| `minimum_health_threshold` | `MinHpPercent` | real | MinHpPercent: lower HP level of the trigger; 0 .. 0.8 in 587 rows, 40.0 in the same 2 rows as health_threshold 70.0 | — | — | no | guessed | unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them; unit: 0-1 fraction (K63) |
| `mode` | `Mode` | smallint | action: TargetRegionSkill, SpawnMonster, FleeMode, GotoTeleportTarget ... | — | AIAgreeModeAtack | no | verified |  |
| `magic_id` | `ModeSkillId` | integer | skill used by the mode (content.magic; 109 distinct, all resolve); 0 = none | — | — | no | verified |  |
| `random_maximum_player_attack` | `RandomMaxPlayerAtack` | integer | RandomMaxPlayerAtack | — | — | no | guessed | meaning not traced; source spelling Atack |
| `random_maximum_wait_seconds` | `RandomMaxWaitSeconds` | real | RandomMaxWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed |
| `random_minimum_wait_seconds` | `RandomMinWaitSeconds` | real | RandomMinWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed |
| `range_agree_distance` | `RangeAgreeDistance` | real | RangeAgreeDistance (UE units) | — | — | no | verified |  |
| `range_agree_maximum_wait_seconds` | `RangeAgreeMaxWaitSeconds` | real | RangeAgreeMaxWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed |
| `range_agree_minimum_wait_seconds` | `RangeAgreeMinWaitSeconds` | real | RangeAgreeMinWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed |
| `range_agree_trigger_wait_seconds` | `RangeAgreeTringerWaitSeconds` | real | RangeAgreeTringerWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed; source spelling Tringer |
| `region_skill_count` | `RegionSkillCount` | integer | number of region skills cast | — | — | no | verified |  |
| `send_notify` | `SendNotityf` | boolean | SendNotityf: send a notification when the mode fires | — | — | no | guessed | name; source spelling Notityf |
| `trigger_radius` | `TringerRadius` | real | TringerRadius (UE units) | — | — | no | verified |  |
| `trigger_wait_seconds` | `TringerWaitSeconds` | real | TringerWaitSeconds | sec | — | no | guessed | the Rise name says seconds (...WaitSeconds); not observed; source spelling Tringer |
| `wait_animation` | `WaitAnim` | boolean | wait for the trigger animation | — | — | no | verified |  |
| `trigger_animation_path` | `TringerAnim` | text | the montage the server names to the client with the skill (`package.object`) | — | — | yes | observed | the Snowman's two rows in the official recording of 2026-12-22; 428 rows hold one (content 0132) |
| `trigger_effect_path` | `TringerNotityfFx` | text | the mark on the ground of an area, a particle system | — | — | yes | guessed | 61 rows; never captured |
| `trigger_niagara_path` | `TringerNotityfNiagra` | text | the same as a Niagara system | — | — | yes | guessed | 5 rows; never captured |

### 2a. Guessed columns

- `turn_index`: the link wire aiHpTurn -> this index is inferred from the names
- `is_debuff_agree_mode`: meaning not traced
- `health_threshold`: unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them
- `health_trigger_maximum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `health_trigger_minimum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `health_trigger_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `minimum_health_threshold`: unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them
- `random_maximum_player_attack`: meaning not traced; source spelling Atack
- `random_maximum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `random_minimum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `range_agree_maximum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `range_agree_minimum_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `range_agree_trigger_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed
- `send_notify`: name; source spelling Notityf
- `trigger_wait_seconds`: the Rise name says seconds (...WaitSeconds); not observed

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `SpawnAIList` | part npc_agree_spawn |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_agree_mode_pkey` | (row_name, turn_index, mode_index) | 589 distinct |
| Foreign key | `none on row_name` | would point to npc_template or npc_template_variant | a column cannot reference two tables; all 1104 row names exist in one of them (test) |
| Foreign key | `none on magic_id` | would be -> content.magic (14c) | 109 distinct, all in MAGIC_TABLE; 0 = none, so no FK |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Boss mechanics belong to the template row (K62) | keyed by the MonsterInfoDb row, not per zone or event | data / SDK |
| 2 | Server behaviour, not presentation | modes cast skills, summon monsters, flee, teleport at HP or time triggers: boss mechanics the server must run (K33). The montage and the ground marks are imported since content 0132 | data / SDK |
| 3 | HP thresholds: 0-1 fraction, outliers raw (K63) | unit = 0-1 fraction (0.5 = 50 %), status guessed. HpPercent 70.0 / MinHpPercent 40.0 (templates 21011, 70027) and AgreeMaxhpPercent 99.0 (npc_ai_setting) are kept raw; the monster_info extractor emits them unchanged and ro-import report lists every threshold value above 1 as an outlier (not an error): `[[range]]` blocks 0..1 with the documented counts (2, 2; 2 in npc_ai_setting); an override table (K52) can correct them | data / SDK |
| 4 | Scripted turns, not the aggression switch (Task 14) | the modes are scripted turns of bosses fired by HP, time and random-time triggers (`trigger_info`); whether a monster attacks on sight is the Idle within-distance trigger of `npc_ai_trigger` (`docs/phase-3/hdko-npc-ai.md` §2 clarification). The server loads the turns into the AI profile (`ro_content::AgreeTurn`) for the report and a later task; they stay inert in Phase 3 (K140 U-1). Our reading until the behaviour tree is decoded (G-P3-02) | `hdko-npc-ai.md` §1.3, §4.2 |
| 5 | The turns that cast a skill run (Phase 4 Task 38c) | what each column means, which rows run and why the others are held: `docs/phase-4/monster-skills.md` section 1. `turn_index` is the health stage (patch note 4.2.0) | data / patch notes |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of RandomMaxPlayerAtack, DeBuffAgreeMode, SendNotityf | boss AI (Phase 3) | client code / observation |
| 2 | Scale of HpPercent / MinHpPercent / AgreeMaxhpPercent (fraction vs percent; 70.0 and 40.0 rows) | boss AI (Phase 3) | client code of the HP trigger, or observation of templates 21011 / 70027 |

## 6. Verification

- **Parity:** source rows = DB rows (240 templates with turns, 287 turns, 589 modes -> 589 rows); `ro-import report` diff 0.
- **Sample row:** row_name "11001", turn 0, mode 0: trigger_info 2 (HPTringer), health_threshold 0.5, mode 6 (SpawnMonster).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
