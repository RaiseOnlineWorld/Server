# `content.npc_ai_trigger` — a trigger of a behaviour config (within/beyond distance, message) that switches the AI to another behaviour

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_ai_trigger` |
| Rows | 3875 trigger elements -> 3875 rows (2875 distance, 1000 message) |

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
| `behavior_configuration` | `Config` | text | config the trigger belongs to (npc_ai_behavior.behavior_configuration) | — | — | no | verified |  |
| `trigger_list` | `TriggerList` | text | list: WithinDistanceTriggers, BeyondDistanceTriggers or MessageTriggers (the Health/LoseSight/OnSight lists are empty in all rows) | — | — | no | verified |  |
| `trigger_index` | `TriggerIndex` | smallint | 0-based position in the list | — | — | no | verified |  |
| `actor_tag` | `ActorTag` | text | tag of the actor that triggers (distance triggers) | — | — | yes | verified |  |
| `behavior_to` | `BehaviorTo` | smallint | behaviour entered | — | Enum_BehaviorType | no | verified | value of the Blueprint enum Enum_BehaviorType (entries are named NewEnumeratorN); each behaviour config carries its own kind with the value of EAIBehaviorType (Idle 0 ... Investigate 9), see the table document |
| `distance` | `Distance` | real | trigger distance (UE units; distance triggers) | — | — | yes | verified |  |
| `line_of_sight` | `LineOfSight` | boolean | needs line of sight (distance triggers) | — | — | yes | verified |  |
| `scan_type` | `ScanType` | smallint | scan type (distance triggers): Tag 0, TagDusman 1, TagDost 2, Dusman 3 (enemy), Dost 4 (friend) | — | Enum_ScanType | yes | verified | the enum asset's display names (`docs/phase-3/enum-review.md` §4.1) |
| `message_tag` | `MessageTag` | smallint | message that triggers (message triggers): Talk 0, Lure 1, Threat 2, Damage 3, Help 4 | — | Enum_MessageTag | yes | verified | the enum asset's display names (`docs/phase-3/enum-review.md` §4.1) |

### 2a. Guessed columns

- none (the scan type and message tag names are verified, `docs/phase-3/enum-review.md` §4.1)

### 2b. Source columns not imported

none: every source column is mapped.

### 2c. How the server reads the trigger lists (Task 14; our reading until the behaviour tree is decoded, G-P3-02)

The behaviour tree `BT_GenericAI` that interprets these lists is not decoded (`docs/phase-3/hdko-npc-ai.md` §1.3, O-5). Until it is, the server reads them as follows (`ro_content::AiProfile`, one register line in `docs/phase-3/guessed-values.md`):

- **Empty slots:** an element whose `actor_tag` is the FName `None` has every field at its UE default (distance 0, to Idle, scan type Tag) and is no trigger; the server drops it from every distance list. The build holds 10: the 9 Idle within-lists above and the only AttackMelee beyond-list element of Cunning Harpie 11026 (which therefore has no AttackMelee give-up; its leash 11000 and its AttackRanged give-up 4800 govern).

- **Aggro:** the Idle configuration's `WithinDistanceTriggers` element that leads to an attack behaviour (AttackMelee or AttackRanged) is the aggro radius (`distance`) and the class of target (`actor_tag`, `scan_type`). A row without one is passive (735 rows aggro; 9 rows carry an empty trigger back to Idle, which is no aggro). The tag decides the class (K205, Phase 4 Task 30; `docs/phase-4/re-monster-aggro.md` §3, §4): `Player` (671 rows: Dusman 500 cm in 505, Dusman 3000 cm in 146, Tag 200 cm in 13 …) takes a hostile player by sight; `PawnAtack` (64 rows, scan type Tag, 10000 cm, all NOGroup) takes only a player who attacks the monster itself or a member of its `idle_group_type` group from inside the distance, never a player who walks by or a fight nearby.
- **Reaction to a hit:** the Idle configuration's `MessageTriggers` element with `message_tag` Damage: to an attack behaviour = attack, to Flee = flee, to Idle or no such trigger = no reaction (955 / 25 / 124 rows).
- **Give-up:** the nearest `BeyondDistanceTriggers` element of the AttackMelee configuration (to Idle, or to AttackRanged in the 26 rows that switch); the AttackRanged configuration has its own. In 10 rows the AttackMelee list holds 8000 → Idle and 900 → AttackRanged: the give-up is the 900 switch, which always fires first, and the AttackRanged configuration's own beyond-distance trigger then disengages; a give-up whose target is AttackRanged is a switch, not a disengage (Task 21 and the D-6 activity gate read the AttackRanged give-up for those rows). 73 rows have no AttackMelee give-up (`ro_content::AiCounts::without_give_up`). The AttackMelee `WithinDistanceTriggers` element is not read (O-5).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_ai_trigger_pkey` | (row_name, behavior_configuration, trigger_list, trigger_index) | 3875 distinct |
| Foreign key | `none on row_name` | would point to npc_template or npc_template_variant | a column cannot reference two tables; all 1104 row names exist in one of them (test) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | AI belongs to the template row (K62) | as npc_ai_setting | data / SDK |
| 2 | One table for all trigger kinds | distance and message triggers share BehaviorTo; kind-specific columns are NULL for the other kind | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Meaning of the message tags~~ Named by the enum asset (Damage = 3 is the hit; `docs/phase-3/enum-review.md` §4.1) | — | — |

## 6. Verification

- **Parity:** source rows = DB rows (3875 trigger elements -> 3875 rows (2875 distance, 1000 message)); `ro-import report` diff 0.
- **Sample row:** row_name "40021", IdleSetting.IdleBehaviorConfig, WithinDistanceTriggers, 0: distance 500, behavior_to 5 (AttackMelee).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
