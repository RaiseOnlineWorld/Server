# `content.class_reduce` — how much shield defense counts per class

Mapping: [`../mapping/class_reduce.toml`](../mapping/class_reduce.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 4 → 4 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `CLASS_REDUCE` | declared columns and types | verified |
| Client memory | `dump_ram_CLASS_REDUCE.jsonl` (4 rows) | row data | verified |
| SDK struct | `CLASS_REDUCE`, enums `CharacterClass`, `EClassReduceTypes` | shape | verified |
| Client code | `GetClassReduceValue(Class, ReduceType)`, `getCharacterJob`, item tooltip (E-10) | lookup key, formula, default 100; only `ReduceType` 1 (ShieldReduce) reads the table | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `class_type` | `_load_index` | integer | Class the row applies to: 0 warrior, 1 rogue, 2 mage, 3 priest. It is the key of the client container, looked up with the class number (E-10) | — | CharacterClass | no | verified |
| `description` | `Description` | text | English class name; confirms the key | — | — | no | verified |
| `shield_defense_rate_percent` | `ShieldDefenseRate` | integer | Share of a shield's defense that counts for this class | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `ClassType` | SDK member without a column of that name; the loader never fills it, 0 in all rows |
| `Id` | schema primary key; the client does not keep it |

### 2c. Which class number is looked up

`getCharacterJob` turns the character's `ClassType` into the key: 1, 5, 6 → 0; 2, 7, 8 → 1; 3, 9, 10 → 2; 4, 11, 12 → 3; anything else, among them the Portu classes 13..15, → 4. The tooltip passes this value, so the key is 0..3 (`CharacterClass`), not 1..4. `GetClassReduceValue` returns 100 for any `ReduceType` other than 1 (ShieldReduce).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `class_reduce_pkey` | `(class_type)` | 4 rows, 4 distinct keys; key order and names agree (Warrior, Rogue, Mage, Priest) |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `class_type` comes from the container key | The client finds the row for class c under key c, so the key is the meaning that counts, whatever `Id` is | E-10 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Kurian has no row. Its classes (`ClassType` 13..15, Portu) map to key 4, which has no row, so its shields count 100 % | none (rule known for the client) | observe a Kurian with a shield |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** class_type 1 equals the source row column by column.
- **Descriptions:** the group test asserts that `description` equals the `CharacterClass` name of `class_type` for all 4 rows.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
