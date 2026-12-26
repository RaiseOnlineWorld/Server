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
| `rune_stone_id` | `RuneStoneID` | integer | item number of the rune (508150101..); for an expiring rune `item class x 1,000,000 + bonus type x 1000 + level`, where the last two are the `duration` of the Arcstone item (`monster_drop_pool_item`: 508150115 with 3001, 4001, ...) | — | — | no | verified | |
| `rune_stone_name` | `RuneStoneName` | text | name | — | — | no | verified | |
| `success_rate_basis_points` | `SuccessRate` | integer | chance that the rune takes | basis_points | — | no | verified | 10000 in every row |

### 2a. Guessed columns

None.

### 2b. The copies

`DT_DefaultRuneValue_Expirated` and ten more tables (5 armor, 4 jewelry, gathering tools) hold the same 5,280 rows. One copy is stored under `DT_DefaultRuneValue_Expirated`; the extractor compares the ten others with it on every import (`identical`, `identical_to`) and stops if a patch makes one differ. The three `DT_Weapon*_Expirated` tables differ (5,412 rows each) and are stored.

Every place has its `_Expirated` table: the timed-rune records of that place, one per bonus, grade and level, named `<BONUS>_<grade>_+<n>_(Expirated)`; an ended Arcstone's socket shows the matching record of its place (P9-139, `docs/phase-9/re-r2-p9-139-expirated-runes.md`). The server reads the weapon, shield and armour tables by name (`ro_content::rune::RuneBonusTable`); the 5,280 records of the armour copies carry no bonus, so their sockets are left empty at the end (`content.rune_stone_type` decision 3, K329). The rows of the weapon tables carry the hand an Arcstone counts in: the one hand and the shield the left, the two hands the right (decision 4, C-11).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rune_stone_pkey` | `(rune_table, rune_stone_id)` | one row per stone and table |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 0 | Task 11a creates and imports the table. The rune socket (Phase 5 T3, K210 (2)) reads `rune_stone_type`; `success_rate_basis_points` stays unused: the client's own rates are 60 to 100 percent (`docs/phase-4/re-sets-runes.md`) | K188 |
| 1 | One copy plus an identity check | 28-B (K65) |
| 2 | `DT_SpesificItemBonusDB` (5 costume coupons, another struct) is not part of this table | it belongs to the costume bonus, not to the upgrade |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | ~~The gold fee of a rune (`EGoldLossType` 16 RuneCost) is in no client table~~ **It is compiled into the client** (`getRuneCostByItemTable` 0x1455836C0): `ro_content::rune::rune_fee` | – | closed |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
