# `content.magic_trigger` — charge counters that fire an extra effect (Rise-specific)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TRIGGER; charge counters that fire an extra effect` |
| Table status | verified (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 24 → 24 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TRIGGER` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TRIGGER.jsonl` from `tools/ro-ramtables` (Task 13b; 24 rows, 10 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TRIGGER.jsonl` has the same 24 rows and values | verified |
| SDK struct | `MAGIC_TRIGGER` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |
| Enums | `EMagicTriggerBaseType`, `EMagicTriggerChargeType`, `EMagicTriggerExecutionTypes` in the client dump | discrete values | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `base_id` | `BaseNum` | integer | What collects the charges: a `magic_id` in all 24 rows; with `base_type` 100 or 200 it would be a weapon | — | — | no | verified | schema primary key | 30154864..30326718, 24 distinct |
| `base_type` | `BaseType` | integer | Group of the base: 1 warrior, 2 rogue, 3 mage, 4 priest skills, 100 left-hand, 200 right-hand weapons | — | EMagicTriggerBaseType | no | verified | values 1, 2, 4 exist in the enum; it does not always match the class of the skill (section 5) | 1..4, 3 distinct |
| `required_charge_count` | `NeedChargeCount` | integer | Hits needed to fire | — | — | no | verified | "hit 6 times" = 6, "hit 2 times" = 2 | 0..6, 4 distinct |
| `charge_cooldown_seconds` | `ChargeCooldown` | real | Interval of the counted hits | sec | — | no | verified | "in 2s intervals" = 2.0, "in 10s intervals" = 10.0 | 0..10, 4 distinct |
| `reset_charge_after_death` | `ResetChargeAfterDead` | integer | 1 = charges are lost on death | — | — | no | verified | SDK `MAGIC_CHARGEINFO` has a bool of the same name; integer kept because naming standard N-11 says so | always 1 |
| `charge_type` | `ChargeType` | integer | On whom it triggers: 1 caster, 2 target, 3 monsters only, 4 players only | — | EMagicTriggerChargeType | no | verified | values 1, 2, 4 exist in the enum | 1..4, 3 distinct |
| `trigger_success_rate` | `TriggerSuccessRate` | integer | Chance that the trigger fires: 3000 on the Batons ("has a chance"), else 10000 | unresolved | — | no | verified | schema default 10000; 1/10000 fits but Rise does not define it (N-15) | 3000..10000, 2 distinct |
| `execution_type` | `ExecuteType` | integer | What happens: 1 basic attack, 2 archer attack, 4 buff/debuff, 100 clear the charges of the target | — | EMagicTriggerExecutionTypes | no | verified | values 1, 2, 4, 100 exist in the enum | 1..100, 4 distinct |
| `executed_magic_id` | `ExecuteMagicNum` | integer | Skill that is executed; 0 = none | — | — | no | verified | 8 of 8 non-zero values are a `magic_id` | 0..30326369, 9 distinct |
| `charge_lifetime_seconds` | `ChargeLifeTime` | real | Time in which the hits must be made | sec | — | no | verified | "within 15s" = 15.0, "within 25s" = 25.0 | 2..25, 5 distinct |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_trigger_pkey` | `(base_id)` | 24 rows, 24 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned `base_id` and `executed_magic_id` → `content.magic(magic_id)` | 0 violations in 24 and 8 values, but `base_id` may name a weapon (`base_type` 100, 200) and `executed_magic_id` is 0 in 16 rows |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_trigger` (Rise: `MAGIC_TRIGGER`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: charge counters that fire an extra effect; it is also the table comment | user, naming standard 5 |
| 2 | `BaseNum` → `base_id`, not `magic_id` | the enum allows weapons as base | SDK enum |
| 3 | `ExecuteMagicNum` → `executed_magic_id`; 0 stays 0, not NULL | N-9; the source has no null | schema |
| 4 | `charge_cooldown_seconds`, `charge_lifetime_seconds` | units proven by the texts ("hit 6 times in 2s intervals within 15s" = 6, 2.0, 15.0) | descriptions |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `base_type` does not match the class of 10 of 24 skills: the six mage Batons have 2 (rogue), Smash and Fire Burst of the Bounty Hunter have 1 (warrior). What does the server use it for? | trigger logic | observation |
| 2 | `charge_cooldown_seconds`: shortest or longest time between two hits? | trigger logic | observe Onslaught (106580) |
| 3 | 6 skills have `special_type` 101 but no trigger row (for example "Juggernaut") | none known | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (24 rows).
- **Sample row:** key `30154864` (plain 110767, "Baton of Lightning") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** every value of the enum columns exists in `EMagicTriggerBaseType`, `EMagicTriggerChargeType`, `EMagicTriggerExecutionTypes`.
