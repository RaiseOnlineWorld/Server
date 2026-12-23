# `content.npc_ai_setting` — AI setting of an NPC/monster template (MonsterStructe.AISetting): scalar settings

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_ai_setting` |
| Rows | 1104 -> 1104 (one per row key, variants included) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |
| Enums | Enum_BehaviorType, Enum_ScanType, Enum_MessageTag, Enum_IdleType, Enum_PatrolType (Blueprint enums), EAIBehaviorType, TagTrigerGroup, TagTrigerMoveType, AgreeTringerInfo, AIAgreeModeAtack (native) from the dump | enum values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none (KO has no such AI data).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `row_name` | `RowName` | text | MonsterInfoDb row key ("7101", "8325_0"); covers npc_template and npc_template_variant | — | — | no | verified |  |
| `npc_id` | `NpcId` | integer | number of the row key (= npc_template.npc_id for unsuffixed rows) | — | — | no | verified |  |
| `agree_delay_time` | `AgreeDelayTime` | real | AgreeDelayTime (0; 10 in 2 rows) | unresolved | — | no | verified |  |
| `agree_maximum_health_damage` | `AgreeMaxHpDamege` | real | AgreeMaxHpDamege (0; 10 in 2 rows) | — | — | no | verified | source spelling Damege |
| `agree_maximum_health_threshold` | `AgreeMaxhpPercent` | real | AgreeMaxhpPercent: 0 in 1102 rows, 99.0 in 2 (outliers: kept raw, listed by the import report); source number unchanged | — | — | no | guessed | unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them; unit: 0-1 fraction (K63) |
| `agrry_mode` | `AgrryMode` | boolean | AgrryMode (true in 6 rows) | — | — | no | guessed | meaning unresolved (N-23 example); kept under the converted source name |
| `initial_behavior` | `InitialBehavior` | smallint | behaviour the AI starts in | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `ai_tag` | `Tag` | text | AI tag (Monster in all rows) | — | — | no | verified |  |
| `behavior_tree_path` | `BehaviorTree.AssetPathName` | text | behaviour tree asset (BT_GenericAI in all rows) | — | — | no | verified |  |
| `attack_station_distance` | `AttackSetting.AtackStationDistance` | real | AtackStationDistance (UE units; 0, 4500, 5000) | — | — | no | verified | source spelling Atack |
| `attack_require_line_of_sight` | `AttackSetting.RequireLineOfSight` | boolean | attack needs line of sight | — | — | no | verified |  |
| `targets_consideration_radius` | `AttackSetting.TargetsConsiderationRadius` | real | radius in which targets are considered (UE units) | — | — | no | verified | Our reading until the behaviour tree is decoded (G-P3-02): bounds a target switch; only units inside it are considered |
| `melee_animation_wait` | `AttackSetting.Melee.AnimationWait` | boolean | melee waits for the animation (true in all rows) | — | — | no | verified |  |
| `attack_melee_distance` | `AttackSetting.Melee.AttackMeleeDistance` | real | melee attack distance (UE units) | — | — | no | verified |  |
| `attack_melee_transition` | `AttackSetting.Melee.AttackMeleeTransition` | smallint | behaviour after melee | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `attack_ranged_distance` | `AttackSetting.Ranged.AttackRangedDistance` | real | ranged attack distance (UE units) | — | — | no | verified |  |
| `attack_ranged_transition` | `AttackSetting.Ranged.AttackRangedTransition` | smallint | behaviour after a ranged attack | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `ranged_attack_speed` | `AttackSetting.Ranged.AttackSpeed` | real | ranged AttackSpeed (0; 20 in 2 rows) | unresolved | — | no | verified |  |
| `ranged_number_of_attacks` | `AttackSetting.Ranged.NumAttacks` | integer | NumAttacks (0 in all rows) | — | — | no | verified |  |
| `ranged_number_of_attacks_before_reload` | `AttackSetting.Ranged.NumAttacksBeforeReload` | integer | NumAttacksBeforeReload (0 in all rows) | — | — | no | verified |  |
| `defend_transition` | `DefendSetting.DefendTransition` | smallint | behaviour after defend | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `flee_distance` | `FleeSetting.FleeDistance` | real | flee distance (UE units) | — | — | no | verified |  |
| `flee_transition` | `FleeSetting.FleeTransition` | smallint | behaviour after flee | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `follow_distance` | `FollowSetting.FollowDistance` | real | follow distance (UE units) | — | — | no | verified |  |
| `follow_should_match_speed` | `FollowSetting.ShouldMatchSpeed` | boolean | follower matches the speed of the target | — | — | no | verified |  |
| `hit_transition` | `HitSetting.HitTransition` | smallint | behaviour after being hit | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `idle_group_family` | `IdleSetting.GroupFamily` | integer | GroupFamily (0 in all rows) | — | — | no | verified |  |
| `idle_group_move_type` | `IdleSetting.GroupMoveType` | smallint | group move type | — | TagTrigerMoveType | no | verified |  |
| `idle_group_radius` | `IdleSetting.GroupRadius` | real | group radius (UE units) | — | — | no | verified |  |
| `idle_group_type` | `IdleSetting.GroupType` | smallint | group type (NOGroup, Family ...) | — | TagTrigerGroup | no | verified | Our reading until the behaviour tree is decoded (G-P3-02): `Family` rows (10) assist the members of their own NPC family (`npc_stat.family_type`) inside `idle_group_radius`; `NOGroup` rows do not; `OtherFamily` (another family) and `AisID` (no id in the data: alone) are in no row (Phase 4 Task 30, K205) |
| `idle_type` | `IdleSetting.IdleType` | smallint | idle type: Stationary 0, RandomLocation 1, RandomWork 2, RandomTalking 3 (the enum asset's display names); only RandomLocation rows wander | — | Enum_IdleType | no | verified | names of the Blueprint enum asset (`docs/phase-3/enum-review.md` §4.1, catalog `blueprint.toml`) |
| `idle_maximum_random_location_distance` | `IdleSetting.MaxRandLocationDistance` | real | radius of random idle movement (UE units) | — | — | no | verified |  |
| `idle_maximum_slot_distance` | `IdleSetting.MaxSlotDistance` | real | maximum distance from the spawn slot (UE units) | — | — | no | verified | Our reading until the behaviour tree is decoded (G-P3-02): the leash, the maximum distance of the monster from its spawn slot; 0 = the row sets none (`ro_content::AiProfile::leash_cm`) |
| `idle_maximum_slot_speed` | `IdleSetting.MaxSlotSpeed` | real | MaxSlotSpeed | unresolved | — | no | verified |  |
| `idle_random_location_delay` | `IdleSetting.RandLocationDelay` | real | delay between random idle moves | unresolved | — | no | verified |  |
| `idle_talking_interval` | `IdleSetting.TalkingInterval` | real | TalkingInterval (5 in all rows) | unresolved | — | no | verified |  |
| `investigate_current_count` | `Investigate.CurrentInvestigateCount` | integer | CurrentInvestigateCount (0 in all rows) | — | — | no | verified |  |
| `investigate_count` | `Investigate.InvestigateCount` | integer | InvestigateCount (0 in all rows) | — | — | no | verified |  |
| `investigate_distance` | `Investigate.InvestigateDistance` | real | investigate distance (UE units) | — | — | no | verified |  |
| `investigate_interval` | `Investigate.InvestigateInterval` | real | InvestigateInterval (0 in all rows) | unresolved | — | no | verified |  |
| `investigate_transition` | `Investigate.InvestigateTransition` | smallint | behaviour after investigate | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `patrol_type` | `PatrolSetting.PatrolType` | smallint | patrol type: Sigle 0, Lop 1, BackFront 2 (the enum asset's display names) | — | Enum_PatrolType | no | verified | names of the Blueprint enum asset (`docs/phase-3/enum-review.md` §4.1, catalog `blueprint.toml`) |
| `seek_acceptance_radius` | `SeekSetting.SeekAcceptanceRadius` | real | seek acceptance radius (UE units) | — | — | no | verified |  |
| `seek_transition` | `SeekSetting.SeekTransition` | smallint | behaviour after seek | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |

### 2a. Guessed columns

- `agree_maximum_health_threshold`: unit = 0-1 fraction (0.5 = 50 %) by user decision K63; values above 1 are kept raw and listed by the import report as outliers; an override (K52) can correct them
- `agrry_mode`: meaning unresolved (N-23 example); kept under the converted source name

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `AgrryAnim` | animation montage, client presentation |
| `AttackSetting.Ranged.ReloadAnimation` | animation, null in all rows |
| `AttackSetting.Melee.MeleAtackSpeed` | new in client 17.0.0: 0.8 for 109 monsters, 0 for the other 996; absent before. Meaning unresolved (R-PROTO-1); see [build-17-tables-diff.md](../build-17-tables-diff.md) section 5 |
| `BehaviorTree.SubPathString` | empty in all rows (soft path suffix) |
| `<config>.Animations, <config>.Audio` | animations and sounds of the behaviours, client presentation |
| `<10 behaviour configs>` | part npc_ai_behavior and npc_ai_trigger |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_ai_setting_pkey` | (row_name) | 1104 distinct |
| Foreign key | `none on row_name` | would point to npc_template or npc_template_variant | a column cannot reference two tables; all 1104 row names exist in one of them (test) |
| Index | `npc_ai_setting_npc_id_idx` | (npc_id) | lookup by template id |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | AI belongs to the template row (K62) | keyed by the MonsterInfoDb row, never by zone or spawn; every spawn of an NPC uses the same AI | data / SDK |
| 2 | Blueprint enum values stored as numbers | Enum_BehaviorType has only NewEnumeratorN names. Its values match EAIBehaviorType: in every row the Follow config has type 1 (Follow), Flee 2, Patrol 3, Seek 4, AttackMelee 5, AttackRanged 6, Defend 7, Hit 8, Investigate 9 whenever the config is active, so the server can read them as EAIBehaviorType | data / SDK |
| 3 | Scalars here, configs and triggers in child tables | AISetting has 10 identical behaviour configs with 6 trigger lists each; one wide table would have ~150 columns | data / SDK |
| 4 | Engine defaults kept | columns that are constant in this build (TalkingInterval 5, NumAttacks 0 ...) are kept: K36, a client patch may change them | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of AgrryMode and the Agree* scalars (6 / 2 rows) | boss AI (Phase 3) | client code |
| 2 | Units of speeds and times | AI (Phase 3) | observation of monster movement in a capture |

## 6. Verification

- **Parity:** source rows = DB rows (1104 -> 1104 (one per row key, variants included)); `ro-import report` diff 0.
- **Sample row:** row_name = "40021" (Beast): idle_maximum_random_location_distance 1500, idle_maximum_slot_distance 7000.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
