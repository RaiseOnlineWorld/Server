# `content.item_recovery` — items whose bound form can be turned back

Mapping: [`../mapping/item_recovery.toml`](../mapping/item_recovery.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0043 |
| Extractor | `pak_data_asset` (class = RecoverItemSystemModule, array = RecoverableItemArray) |
| Rows | 1 -> 1 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | `SoulBoundRecoverySystem`, array `RecoverableItemArray` | rows | verified |
| SDK struct | `RecoverItemSystemModule`, `ItemRecoverSystemData` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | member names, types, offsets | verified |

**Snapshot.** The assets are in the snapshot of build 2026-12-04 since the export of 2026-12-20 (16 more packages; the 1,937 earlier ones are byte-identical).

HDKO (K40): none.

**What it is.** A list of items and their recovered versions with a gold fee. Two uses:

- `Server_RecoverItem` names a list and an item: a full GM's request turns a soulbound item it holds into its free version (the GM page `WBP_RAP_SelfPage`); anyone else's is an unauthorized GM call. No player recovery window sends this request (R-K319 client-emitter clarification, `docs/phase-9/re-k319-item-recovery-reclamation.md`).
- The player's reclaim of an item lost in a failed upgrade (K319, K341 (3); `docs/data/tables/recoverable_item.md` 1d): only a lost item whose `item_id` and `item_flag` have a row here can be reclaimed, through the clan socket's `item-recovery` buy; it comes back as `recovered_item_id` with `recovered_item_flag` for `gold_cost`.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Value |
|---|---|---|---|---|---|---|---|---|
| `item_recovery_asset` | object path | text | the list; the client names it in `Server_RecoverItem` | — | — | no | verified | 1 |
| `item_id` | `MainItemID` | integer | item given | — | — | no | verified | 121210047 Swiftblade (+7) |
| `item_flag` | `MainItemFlag` | smallint | flag the item must carry | — | ItemFlag | no | verified | 12 SOULBOUND |
| `recovered_item_id` | `RecoveredItemID` | integer | item received | — | — | no | verified | 121210046 Swiftblade (+6) |
| `recovered_item_flag` | `RecoveredItemFlag` | smallint | its flag | — | ItemFlag | no | verified | 0 NONE |
| `gold_cost` | `RecovedCostPrice` | integer | price | — | — | no | verified | 50,000 |

### 2a. Guessed columns

None. `NeedPremiumForExchange` (a member of the list, R-K319-3: a reclaim needs an active premium when it is true) is not stored by the asset, so the native default false holds (`docs/phase-4/RE-queue.md` Q-UP-2); it is left out, and the server's `ro_content::ItemRecovery::needs_premium` is false for every row. A client whose asset stores it needs a column here first. `GroupName` is the name of the list and is not imported.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_recovery_pkey` | `(item_recovery_asset, item_id)` | one entry per item |
| Foreign keys | one per item column | → `content.item(item_id)` `ON DELETE RESTRICT` | 0 violations |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Imported although it has one row | the list is data the client ships; a patch can extend it |

## 5. Open questions

None.

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
