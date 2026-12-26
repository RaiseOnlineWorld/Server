# `game.character_spin_count` — how often a character spun a wheel on its last day

Mapping: [`../mapping/character_spin_count.toml`](../mapping/character_spin_count.toml). Rules and tests: the pure parts of Phase 7 Task 28.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 28 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P24); migration game/0350_character_spin_count.sql |
| Extractor | none |
| Rows | one per character and wheel, from the first spin on |
| Depends on | game.character |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | the character (foreign key) | — | — | no | guessed | server: new |
| `group_type` | — | smallint | the wheel | — | — | no | guessed | server: new |
| `counted_day` | — | integer | game day of the count, days since 1970-01-01; it only moves forward | — | — | no | guessed | server: new |
| `spin_count` | — | smallint | spins of that day | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `character_id` | server: new |
| `group_type` | server: new |
| `counted_day` | server: new |
| `spin_count` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_spin_count_pkey` | `(character_id, group_type)` | |
| Foreign key | `character_spin_count_character_id_fkey` | `(character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `character_spin_count_spin_count_check` | `spin_count > 0` | |
| Checked reference | none (no database key) | `group_type` -> `content.spin_board_group`: no foreign key, so that a wheel can be taken away | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written in the transaction of the price | an insert when no row was seen, else an update on the condition that day and count are still the ones that were checked; no row changed = the whole spin is refused and nothing is taken | Phase 7 plan, anti-dupe rules |
| 2 | A day number, not a date | a mapping has no type `date`; the daily sign-in counts the same way | Phase 7 Task 27 |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
