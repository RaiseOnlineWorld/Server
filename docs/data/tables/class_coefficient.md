# `content.class_coefficient` — factors of the stat formulas per class

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14a |
| Table status | verified |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | 30 → 30 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `COEFFICIENT` (16 columns, `sClassNum` primary key, the rest `REAL NOT NULL`) | columns, key | verified |
| Live RAM rows | `dump_ram_COEFFICIENT.jsonl` (30 rows, 16 keys, no NULL) | row data | verified |
| SDK struct | `CLASS_COEFFICIENT : TableRowBase` (`int32`, 15 × `float`) | types | verified |
| Enum | `EPlayerClass` | 24 of the 30 class ids | verified |
| TCP captures | 0x03, 0x13/02, 0x31 | proof of the HP, MP, SP and AC formulas (`class_start.md` 1c) | observed |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `character_classes` | only the names of the ids 113–115 (Kurian) and 213–215 (Portu) | the Rise client defines no such classes | no column |

## 2. Columns

All factors are dimensionless `real` values, stored unchanged.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `class` | `sClassNum` | integer | class id | — | see decision 2 | no | verified | 101–115, 201–215 |
| `short_sword` | `ShortSword` | real | attack factor with this weapon kind | — | — | no | verified | 0 .. 0.00032 |
| `sword` | `Sword` | real | same | — | — | no | verified | 0 .. 0.00032 |
| `axe` | `Axe` | real | same | — | — | no | verified | 0 .. 0.00032 |
| `club` | `club` | real | same | — | — | no | verified | 0 .. 0.00032; formula proven with a club (attack 649) |
| `spear` | `spear` | real | same | — | — | no | verified | 0 .. 0.00032 |
| `pole` | `Pole` | real | same | — | — | no | verified | 0 .. 0.00032 |
| `staff` | `Staff` | real | same | — | — | no | verified | 0.0001 .. 0.00015 |
| `bow` | `bow` | real | same | — | — | no | verified | 0 .. 0.00038 |
| `jamadar` | `jamadar` | real | same | — | — | no | verified | 0 .. 0.00032 |
| `health_factor` | `hp` | real | maximum HP factor | — | — | no | verified | 0.0004 .. 0.003 |
| `intelligence_mana_factor` | `mp` | real | maximum mana factor of classes whose mana grows with intelligence (MP); 0 = the class uses the stamina factor | — | — | no | verified | 0 in 18 rows |
| `stamina_mana_factor` | `SP` | real | maximum mana factor of classes whose mana grows with stamina (SP); 0 = the class uses the intelligence factor | — | — | no | verified | 0 in 12 rows; exactly one of the two mana factors is non-zero in every row |
| `defense_factor` | `Ac` | real | defence factor | — | — | no | verified | 1.0 in every row |
| `hit_rate` | `Hitrate` | real | hit rate factor: `m_fTotalHitrate = (((Hitrate × level) × DEX total) + 1) × item hit rate × ((amount / 100) × 0.01)` (`formulas-attack-defence.md` §1.7) | per level and DEX point | — | no | verified | 0.01 .. 0.06 |
| `evasion_rate` | `Evasionrate` | real | evasion factor: `m_fTotalEvasionrate`, the same form (`formulas-attack-defence.md` §1.7) | per level and DEX point | — | no | verified | 0.01 .. 0.025 |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `class_coefficient_pkey` | `(class)` | declared key; 30 distinct values in 30 rows |

Referenced by `content.class_start.class` and `game.character.class`.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The key is called `class`, not `class_id` | shared identifier of the table groups: class, race and nation are enum columns | task contract |
| 2 | **No `enum` key in the mapping.** 113–115 and 213–215 are not members of `EPlayerClass`, so the value check against the catalog would fail. All 30 rows are imported | nothing is dropped; the column in `game.character` and `content.class_start` does carry the enum | enum dump, RAM rows |
| 3 | The six extra ids are Knight Online's Kurian/Portu numbers. Their rows are copies of the warrior rows: 113 = 101, 114 = 105, 115 = 106 except `hp` (0.003 instead of 0.0026); the same for 213–215 | explains the rows; for Kurian see K45 and `class_start.md` decision 2 | RAM rows, HDKO names |
| 4 | Both nations have equal factors except one: `staff` is 0.00015 for class 112 and 0.0001 for class 212. Kept | K33 | RAM rows |
| 5 | Column names are full English words (K53). `hp`, `mp`, `SP` and `Ac` are named by what the verified formulas use them for: HP, mana from intelligence (+30), mana from stamina, defence. What the letters SP stand for is not resolved and is not needed for the name | formulas in `class_start.md` 1c | K53 |
| 6 | Re-import is an upsert by `class`, never delete-and-reload: `content.class_start` references the rows (and through it `game.character`). A row missing in a new build stops the import if it is referenced (spec §11.1.1) | references from `game` | spec §11.1.1 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Exact use of `hit_rate` and `evasion_rate` in the hit formula~~ **Answered** by the stat recalc (`formulas-attack-defence.md` §1.7, `0x1457C1070`) and the hit roll (§4); loaded since Phase 3 Task 22 | combat (Phase 3) | done |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `class = 112`: `sword` and `club` 0.0002500000118743628, `health_factor` and `intelligence_mana_factor` 0.001500000013038516, `stamina_mana_factor` 0, `staff` 0.0001500000071246177 (the `real` values are equal as `f32`).
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
