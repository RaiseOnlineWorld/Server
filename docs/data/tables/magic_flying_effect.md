# `content.magic_flying_effect` — projectile speed and life of ranged skills

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/magic_flying_effect.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 56 -> 56 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/VFX/DT_FlyVFXInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `FlyVFXInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| SDK struct | `FlyVFXInfoServerDT {Velocity, Life}` | the server-side form of this table | verified |
| 14c | `content.magic.flying_effect` (`MAGIC.FlyingEffect`) | 193 skills refer to 55 values | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `flying_effect_id` | `_row` | integer | projectile id (magic.flying_effect) | — | — | no | verified | row key; content.magic.flying_effect refers to it (54 of 56 rows used by 191 skills) |
| `skill_name` | `SkillName` | text | designer label | — | — | no | verified | FText source string; designer label (FireBall, snowball, ...) |
| `velocity_x` | `Velocity.X` | double precision | speed component along the flight direction | unresolved | — | no | verified | FVector (double in UE5); 2400..5555; guessed UE units per second along the flight direction |
| `velocity_y` | `Velocity.Y` | double precision | side component | unresolved | — | no | verified | 0 in every row |
| `velocity_z` | `Velocity.Z` | double precision | up component | unresolved | — | no | verified | 0 in every row |
| `life` | `Life` | real | flight life of the projectile | unresolved | — | no | verified | SDK float; 5, 6 or 20; guessed maximum flight time in seconds |
| `fly_sleep` | `FlySleep` | real | FlySleep field | unresolved | — | no | guessed | SDK float, not in FlyVFXInfoServerDT; 1.5 in 2 rows, else 0; guessed delay before the projectile starts |

### 2a. Guessed columns

- `fly_sleep`: SDK float, not in FlyVFXInfoServerDT; 1.5 in 2 rows, else 0; guessed delay before the projectile starts

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_flying_effect_pkey` | `(flying_effect_id)` | 56 distinct |
| Foreign key | none (rule for 14c) | `content.magic.flying_effect` -> this table is not a database foreign key: value 193 (2 skills) has no row, and an FK would reject Rise data (K33); 0 means no projectile | the import reports unresolved values; the server checks at startup and treats a skill whose `flying_effect` has no row as having no projectile data (logged; the value is kept, never replaced by NULL); rows 300040 and 300100 are unused |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rise name `DT_FlyVFXInfoDB`; proposed `magic_flying_effect` because the key is `MAGIC.FlyingEffect` (K53 keeps the `magic` prefix for skill data). | data | DataTable, SDK |
| 2 | Only the fields of `FlyVFXInfoServerDT` plus `FlySleep` become columns; particles, meshes, transforms and the start socket are client rendering. | data | DataTable, SDK |
| 3 | `Velocity` is an FVector of doubles in UE5: `double precision`. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Units of `velocity_*` and `life` (guessed UE units per second and seconds); travel time = distance / velocity_x is a Phase 3 formula to confirm by observation. | nothing in Phase 0 | observation (K33) |
| 2 | Meaning of `FlySleep`. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 1: FireBall, velocity (3300, 0, 0), life 20, fly_sleep 0.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
