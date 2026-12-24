# `content.skill_actor` — actor blueprint the server spawns for a placed skill

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/skill_actor.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 30 -> 30 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Skill/DT_SkillActorInfo` (one record per path, P66) | rows | verified |
| SDK struct | `ActorSkillsDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| 14c | `content.magic_type_18` (223 complete rows) | rows of `action_type` 1 point here by `action_id` | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `action_id` | `_row` | integer | placed-skill number (magic_type_18.action_id) | — | — | no | verified | row key; plain number, 29 of 30 used by a magic_type_18 row of action_type 1 |
| `actor_name` | `ActorName` | text | actor name | — | — | no | verified |  |
| `actor_class` | `SkillActor` | text | blueprint class to spawn | — | — | no | verified | soft class path of the blueprint the server spawns (all end in _C) |
| `actor_type` | `ActorType` | integer | ActorType field | — | — | no | guessed | SDK int32; 1 only for the two teleport portals and the two whirlwinds, 0 for the rest; meaning not traced |

### 2a. Guessed columns

- `actor_type`: SDK int32; 1 only for the two teleport portals and the two whirlwinds, 0 for the rest; meaning not traced

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `skill_actor_pkey` | `(action_id)` | 30 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | 29 of 30 rows are used by a `magic_type_18` row of `action_type` 1; row 1 ("UntitledSkillActor") by none. 4 such rows (319761, 329761, 330761, 340761) have no actor (14c: they cast a skill instead). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `actor_type` (1 = portals and whirlwinds). Since SK-1 (`docs/phase-4/re-sk1-skill-actors.md`: 1 = gate, teleport, knockback by the blueprint names) the server loads `action_id` and `actor_type` (`ro_content::SkillActorDef`): a placed skill of `actor_type` 1 aimed at a point and without an effect skill is a gate (`magic::type18::placement`); since SK-1b (`docs/phase-4/re-sk1b-skill-actor-defaults.md`) `actor_class` is loaded too, for its blueprint's collision only (`ro_content::blueprint_shape`: the class defaults of build 17, verified). | nothing | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 300500: 'Curse X' (asset `/Game/Blueprints/PuzzleActors/BossActors/Posion.Posion_C`); 'Poisonous Mushroom' is 300505, 208572 and 108572. Corrected in the implementation step: the design draft named the wrong row.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
