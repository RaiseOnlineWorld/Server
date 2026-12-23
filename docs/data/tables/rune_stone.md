# `content.rune_stone` — rune stones and the table their roll is taken from

Mapping: [`../mapping/rune_stone.toml`](../mapping/rune_stone.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0044 |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md) |
| Rows | 74,381 in 33 DataTables -> 21,581 (10 identical copies of 5,280 rows are an alias list, decision 28-B, K65) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: the 33 tables of row struct `RuinStoneInfo` under `/Game/MMO/DataTables/RuneSystem/` | rows | verified |
| SDK struct | `RuinStoneInfo`, `RuinStoneTypeInfo` | types | verified |

HDKO (K40): none. The data is in the snapshot already.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `rune_table` | name of the DataTable | text | which slot or use the roll is for (`DT_ArmorBootRuneValue`, ...) | — | — | no | verified | 23 stored, one of them empty |
| `rune_stone_id` | `RuneStoneID` | integer | item number of the rune (508150101..), or the number of an expiring rune (`grade x 1000 ...`) | — | — | no | verified | |
| `rune_stone_name` | `RuneStoneName` | text | name | — | — | no | verified | |
| `success_rate_basis_points` | `SuccessRate` | integer | chance that the rune takes | basis_points | — | no | verified | 10000 in every row |

### 2a. Guessed columns

None.

### 2b. The copies

`DT_DefaultRuneValue_Expirated` and ten more tables (5 armor, 4 jewelry, gathering tools) hold the same 5,280 rows. One copy is stored under `DT_DefaultRuneValue_Expirated`; the extractor compares the ten others with it on every import (`identical`, `identical_to`) and stops if a patch makes one differ. The three `DT_Weapon*_Expirated` tables differ (5,412 rows each) and are stored.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rune_stone_pkey` | `(rune_table, rune_stone_id)` | one row per stone and table |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 0 | Task 11a creates and imports the table. Nothing reads it yet: the rune socket moved to Phase 5 T3 (K210 (2)) | K188 |
| 1 | One copy plus an identity check | 28-B (K65) |
| 2 | `DT_SpesificItemBonusDB` (5 costume coupons, another struct) is not part of this table | it belongs to the costume bonus, not to the upgrade |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | The gold fee of a rune (`EGoldLossType` 16 RuneCost) is in no client table | rune code | capture, or the reply of `Server_ScanRuneRates` |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
