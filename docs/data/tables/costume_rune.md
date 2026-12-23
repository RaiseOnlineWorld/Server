# `content.costume_rune` — the bonus a coupon gives a costume

Mapping: [`../mapping/costume_rune.toml`](../mapping/costume_rune.toml).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 35 |
| Table status | verified |
| Approval | approved 2026-12-22 (K210 (4); `_approvals.md`); migration content 0100 |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md), array = RuneBonusInfo |
| Rows | 5 -> 5 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `/Game/MMO/DataTables/RuneSystem/Spesific/DT_SpesificItemBonusDB` | rows | verified |
| Window | cooked `CosplayRune` (`docs/phase-4/re-sets-runes.md`, "Costume rune") | how the row is used | verified |

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `coupon_item_id` | `CouponItemNum` | integer | the coupon | — | — | no | verified | 680007010, 680007020, 680007030, 680007040, 680007050 |
| `bonus_name` | `BonusProcessTag` | text | the name in the window's question | — | — | no | verified | HP Bonus, Physical Defense Bonus, XP Bonus, BP Bonus, Gold Bonus |
| `bonus_place` | `SlotType` | smallint | the place of the bonus | — | ESpesificRuneBonusType | no | verified | 1 (primary) in every row |
| `useable_item_kind` | `UseableItemKind` | integer | the kind of the items that take it (`content.item.kind`) | — | — | no | verified | 252 (costume) in every row |
| `cost_price` | `CostPrice` | integer | the price | gold | — | no | verified | 0 in every row |
| `rune_type` | `RuneType` | smallint | the bonus | — | ERuinType | no | verified | HPBONUS, ACBONUS, EXPBONUS, BATTLEPOINTBONUS, COINBONUS |
| `rune_value` | `MinValue` | integer | its value (`MaxValue` is 0: the value is fixed) | as the rune | — | no | verified | 75, 15, 3, 2, 3 |
| `rune_flag` | `RuinFlag` | smallint | kind of rune | — | ERuinFlagType | no | verified | 0 in every row |
| `limited_slot` | `RuinLimitedSlot` | smallint | slot the bonus is limited to | — | ERuinLimitedSlotType | no | verified | 0 in every row |

### 2a. Guessed columns

None. That `bonus_place` 1 to 4 names the rune slot 1 to 4 is the server's reading (`docs/phase-3/guessed-values.md`, P4 T35).

Not stored: `Droprate` (10000 in every row), `UseableItemList`, `MaxValue` and `RuinExpirationTime` (empty or 0 in every row; the import stops when a patch changes one).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `costume_rune_pkey` | `(coupon_item_id)` | one bonus per coupon |
| Foreign key | `costume_rune_coupon_item_id_fkey` | → `content.item(item_id)` `ON DELETE RESTRICT` | the coupon is an item |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One table, no child table for the bonus | every coupon has one bonus; a second one breaks the key at the import |

## 5. Open questions

None in the data.

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, a sample row, every column against its mapping.
