# `content.npc_ai_behavior` — one of the 10 behaviour configs of a template AI (idle, follow, flee, patrol, seek, melee, ranged, defend, hit, investigate)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_ai_behavior` |
| Rows | 1104 x 10 = 11040 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |
| Enums | Enum_BehaviorType, Enum_ScanType, Enum_MessageTag, Enum_IdleType, Enum_PatrolType (Blueprint enums), EAIBehaviorType, TagTrigerGroup, TagTrigerMoveType, AgreeTringerInfo, AIAgreeModeAtack (native) from the dump | enum values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `row_name` | `RowName` | text | MonsterInfoDb row key ("7101", "8325_0"); covers npc_template and npc_template_variant | — | — | no | verified |  |
| `npc_id` | `NpcId` | integer | number of the row key (= npc_template.npc_id for unsuffixed rows) | — | — | no | verified |  |
| `behavior_configuration` | `Config` | text | path of the config struct in AISetting, e.g. IdleSetting.IdleBehaviorConfig | — | — | no | verified |  |
| `behavior_type` | `BehaviorType` | smallint | behaviour kind of the config | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `ascending_order_animation` | `AscendingOrderAnim` | boolean | play animations in order (false in all rows) | — | — | no | verified |  |
| `delay_behavior_to` | `DelayTrigger.BehaviorTo` | smallint | behaviour entered when the delay trigger fires | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `delay` | `DelayTrigger.Delay` | real | delay of the delay trigger | unresolved | — | no | verified |  |
| `delay_random_deviation` | `DelayTrigger.RandomDeviation` | real | random deviation of the delay (0 in all rows) | unresolved | — | no | verified |  |
| `movement_speed` | `MovementSpeed` | real | movement speed in this behaviour (UE units per second by convention) | unresolved | — | no | verified |  |
| `prioritize_list` | `PrioritizeList` | boolean | PrioritizeList (false in all rows) | — | — | no | verified |  |
| `random_animation` | `RandomAnim` | boolean | pick a random animation | — | — | no | verified |  |
| `scan_type` | `ScanType` | smallint | scan type of the behaviour: Tag 0, TagDusman 1, TagDost 2, Dusman 3 (enemy), Dost 4 (friend) (the enum asset's display names, `docs/phase-3/enum-review.md` §4.1) | — | Enum_ScanType | no | verified | the enum asset's display names (`docs/phase-3/enum-review.md` §4.1) |
| `target_tag_1` | `TargetTags.0` | text | first target tag (Player or PawnAtack); NULL when the list is empty | — | — | yes | verified |  |
| `target_tag_2` | `TargetTags.1` | text | second target tag; NULL when the list has one entry | — | — | yes | verified |  |
| `animation_count` | `Animations.Num` | smallint | length of the config's `Animations` list (AnimMontage references; `Num` of the TArray). The s2c 0x26 index of a monster's basic swing selects into the AttackMelee config's list (G-P3-70): melee lists of length 0 in 230 rows, 1 in 94, 2 in 512, 3 in 214, 4 in 43, 5 in 7, 10 in 4; ranged lists of length 1 in 25 rows | — | — | no | verified | added by content migration 0038 (2026-12-15, G-P3-70 follow-up; re-import required after it, decision 4); the RE peer's table of the same lengths: `docs/phase-3/npc-attack-montage-count.md` (reproduced for all 1104 rows by the group test) |

### 2a. Guessed columns

- none (the scan type names are verified, `docs/phase-3/enum-review.md` §4.1)

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `Animations[*]` | the AnimMontage references: client presentation (their number is `animation_count`) |
| `Audio` | client presentation |
| `trigger lists` | part npc_ai_trigger |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_ai_behavior_pkey` | (row_name, behavior_configuration) | 11040 distinct |
| Foreign key | `none on row_name` | would point to npc_template or npc_template_variant | a column cannot reference two tables; all 1104 row names exist in one of them (test) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | AI belongs to the template row (K62) | as npc_ai_setting | data / SDK |
| 2 | behavior_configuration holds the source path | IdleSetting.IdleBehaviorConfig ... Investigate.InvestigateBehaviorConfig: no invented short names | data / SDK |
| 3 | Two target tag columns | TargetTags has 0 to 2 entries in every config (0 in 12, 2 in none); the extractor fails on a third | data / SDK |
| 4 | **Re-import required after content migration 0038.** `animation_count` has no default; 0038 gives the rows of an earlier import the placeholder -1, and the content loader refuses the boot on it (`ContentError::ImportedBeforeMigration`: "row ... was imported before content migration 0038 added the column; import the content again"). A row set without an AttackMelee config is refused as well (`behavior_configuration`: "no AttackSetting.Melee.AttackMeleeBehaviorConfig row"); all 1104 row names have one | a default of 0 would read as an empty melee montage list and silently send no s2c 0x26 for every monster (G-P3-70); a refusal, never a default | review of the montage-count change (2026-12-16) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Is Enum_ScanType the same order as EAIScanType?~~ Settled for the server: the content holds `Enum_ScanType` values and the server reads them by the asset's names (`docs/phase-3/enum-review.md` §4.1); whether the client's native AI converts them otherwise matters for nothing the server sends | — | — |

## 6. Verification

- **Parity:** source rows = DB rows (1104 x 10 = 11040 rows); `ro-import report` diff 0.
- **Sample row:** row_name "40021", behavior_configuration "IdleSetting.IdleBehaviorConfig": movement_speed 300.
- **Montage lists:** `animation_count` of the AttackMelee and AttackRanged configs equals `V_melee` and `V_ranged` of `docs/phase-3/npc-attack-montage-count.jsonl` for all 1104 row names (group test check "montage counts").
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
