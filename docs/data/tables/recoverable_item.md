# `game.recoverable_item` — items kept for a buy-back

What the feature is: K319 (`docs/brainstorm/2026-12-06-decision-log.md`). The client's two windows that show these
items: `docs/phase-9/re-u8-u12-u14-clan-party-socketio.md` (U14 `item-recovery`), `docs/phase-9/re-u9-u10-u11-u15-ranking-guildboss-recovery.md`
(U15 `item-failed-pool`), `docs/phase-4/re-combat.md` (RE-17 / B7) and `docs/phase-4/RE-live-queue-status.md` (L5).

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 8 (K319) |
| Table status | guessed (our own table) |
| Approval | approved 2026-12-25 (K319; `_approvals.md`), migration game/0460 |
| Extractor | none |
| Rows | none at install; one per line of an NPC sale, one per item a failed upgrade destroys |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client Blueprint `Item-recovery_C` (`isInitItemRecovery`, `FuncItemRecoveryEmit`), `MMOPlayerController.ItemGenericEvent` | RE U14, B7, L5 | the window lists sold and lost items with `itemId`, `amount`, `buy_price`, `buy_index`, `buy_id`, `type`, `is_claimed`; the server decides, the client renders and emits claims | verified (static) |
| Client Blueprint `WBP_GiftofReclamation` | RE U15 | `item-failed-pool {action: "list", character_name, item_id}` lists the items lost in failed operations, the answer carries `results[]` | verified (static, dev-server wire log) |
| `RecoverItemSystemModule` / `ItemRecoverSystemData` (`content.item_recovery`) | `docs/phase-9/re-k319-item-recovery-reclamation.md` R-K319-3 (live read 2026-12-25) | a lost item's reclaim costs the asset row's `RecovedCostPrice` in gold, optionally behind `NeedPremiumForExchange`, and gives its `RecoveredItemID`; no Gift item is used | verified (live) |
| Kismet of `Item-recovery_C`, `WBP_GiftofReclamation_C`, `Item-RecoveryInfo_C` | same document, "R-K319 client-emitter clarification" (2026-12-25) | no player recovery widget emits `Server_RecoverItem` (the GM/RAP or server path); the player's reclaim is the socket `item-recovery` `{action: buy, buy_id, buy_index}`, answered through `RecoveryIsInitItemRecovery` | verified (static) |
| Patch notes 6.1.0 (20 July 2023) | `docs/research/riserehberi/riserehberi.sql` | "Eşya kurtarma sistemi eklendi" (the item recovery system was added); no value | observed |

The official server's store is not visible to the client: the columns are ours. The wire keys of both windows are
settled by `docs/phase-9/re-k319-item-recovery-reclamation.md` (2026-12-25): `buy_id` is the row's
`recoverable_item_id`, `buy_index` its position in the list sent (from 0, guessed), `buy_price` the row's `price`,
`itemId`/`item_id` and `amount` the item's; the entry key `type` stays open (section 5) and is not sent.

### 1c. The clan socket (`ro_social::recovery`, `ro_server::item_recovery::RecoveryDesk`)

| Request | Answer |
|---|---|
| `item-recovery` without `action` | `item-recovery {results: [{buy_index, buy_id, buy_price, amount, itemId, is_claimed}]}`: the `source` 1 rows and the `source` 2 rows whose item has a recovery row (decision 9), newest first, at most 50; a lost row's `buy_price` is its recovery row's `RecovedCostPrice`, its `itemId` the lost item's |
| `item-recovery {action: "buy", buy_id, buy_index}` | the entry must be in the list now, at `buy_index`, not claimed; the claim goes to the buyer's instance (a lost row with its recovery row's terms, section 1d); the refreshed list answers every buy, whatever its outcome |
| `item-failed-pool {action: "list", character_name}` | `message {results: [{character_name, item_id}]}`, every unclaimed `source` 2 row (with or without a recovery row); `character_name` must be the socket's character |
| `item-failed-pool` with another `action` | refused with a logged reason (the window emits only `list`; its reclaim is the `item-recovery` buy) |

A refused buy and one whose outcome is not certain are told after the list with a `notice-message` banner of our
own text to the buying socket alone (K329, `ro_social::recovery::refusal_notice` and `claim_notice`); a claimed one
sends none.

### 1d. The reclaim of a lost item (the `item-recovery` buy, K341 (3))

No player recovery window sends `Server_RecoverItem` (`docs/phase-9/re-k319-item-recovery-reclamation.md`, R-K319
client-emitter clarification): that request stays the GM page's conversion of a bound item, served for a full GM
alone (`docs/data/tables/item_recovery.md`). The player reclaims a lost item with the Item-recovery window's buy:
`ro_server::item_recovery::RecoveryDesk::buyable` lists a `source` 2 row only when `content.item_recovery` holds a row
of its item with the flag it carried (`MainItemID`, `MainItemFlag`; `ro_game::item_recovery::reclaim_terms`), with
that row's `RecovedCostPrice` as `buy_price`. A buy of it goes to the instance with the row's terms
(`ro_game::item_recovery::reclaim`): the row's `RecoveredItemID` with its flag comes back for `RecovedCostPrice` gold,
behind an active premium when `NeedPremiumForExchange` says so, with the claim's once-only mark (decision 3). A lost
item without a recovery row stays in the Gift of Reclamation's pool but is not in the Item-recovery list, so a buy
that names it is refused with the K329 notice (`not_listed`); the instance refuses a lost row handed without terms
(`ro_game::item_recovery::claim`). Every refusal and an uncertain outcome is told with the K329 banner, as for a sold
row. Build 2026-12-17 ships one list, `SoulBoundRecoverySystem`, with one row (121210047 soulbound, back as 121210046
for 50,000 gold): only that lost item can be reclaimed (K341 (3)).

### 1b. Inspiration (HDKO, K40)

HDKO's buy-back ring of destroyed items (`trash_items`, `game/unit/Upc.cpp` `RepurchasePrice`, `PushTrashedItem`):
one row per destroyed item with its number, count, duration and flag; a deadline of 72 minutes; at most 250 rows;
price `buy price × count × 30`. Only the price factor of a lost item is taken over, as a guessed value.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `recoverable_item_id` | — | bigint | the number a claim names | — | — | no | guessed | identity |
| `character_id` | — | bigint | the character that sold or lost the item; only it may claim it | — | — | no | guessed | FK `game.character` |
| `source` | — | smallint | 1 sold to an NPC, 2 destroyed by a failed upgrade | — | `ro_db::RecoverableSource` | no | guessed | the two windows (U14, U15) |
| `item_serial` | — | bigint | the serial the item had | — | — | no | guessed | names the economy log's row of the removal; not unique, a stack is sold in parts |
| `item_id`, `amount`, `duration`, `remaining_rental_time`, `expires_at`, `item_flag`, `is_test_shop_item` | `game.item_instance` | as there | the item as it was removed; `amount` the pieces sold or lost | as there | `ItemFlag` | `expires_at` only | guessed | the item comes back whole; `item_id` FK `content.item` |
| `is_rune1_slot_empty` … `rune4_expires_at` (28 columns) | `game.item_instance` | as there | the four rune sockets | as there | as there | `rune<n>_expires_at` only | guessed | — |
| `sale_price` | — | bigint | the gold the sale paid for these pieces | gold | — | no | guessed | 0 for a loss (check) |
| `price` | — | bigint | the gold a claim costs | gold | — | no | guessed | fixed when the item is kept, so a later change of the rule does not change a kept row (section 4) |
| `kept_at` | — | timestamptz | the server time of the sale or of the failed upgrade | — | — | no | guessed | the item transaction's time |
| `claimed_at` | — | timestamptz | the server time of the claim | — | — | yes | guessed | NULL = not claimed; set once |

### 2a. Guessed columns

All, as a table of our own.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `recoverable_item_pkey` | identity | — |
| Foreign keys | `recoverable_item_character_id_fkey`, `recoverable_item_item_id_fkey` | `ON DELETE RESTRICT` | a character is never deleted (`deleted_at`) |
| Checks | `recoverable_item_source_check`, `recoverable_item_amount_check`, `recoverable_item_prices_check`, `recoverable_item_sale_price_check` | 1 or 2; at least 1 piece; prices not negative; a loss paid nothing | — |
| Indexes | `recoverable_item_character_id_source_kept_at_idx`, `recoverable_item_item_id_idx` | — | the window's list; the foreign key |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table for both windows, the window by `source` | one row can be claimed once, whichever window asks | K319 |
| 2 | Written in the database transaction of the sale or of the failed upgrade; read only when a window asks; no copy in memory | K171 (minimal database access) | `ro_db::RecoveryWrite::Keep` |
| 3 | A claim is one item transaction (an Exchange): it gives the item back with a new serial, takes `price`, and marks the row with `UPDATE … WHERE claimed_at IS NULL AND kept_at > <oldest time served>`; no row changed refuses the whole transaction | spec 11.4: the database decides that a claim succeeds once, also for two claims at once | `ro_db::RecoveryWrite::Claim`, `ro_db::RECOVERY_NOT_CLAIMABLE` |
| 4 | What is kept: every line of an NPC sale; the item an anvil or accessory failure destroys. Not kept: a relic's or Nyra's failure (the item stays, as its fail item), a test-shop item (K59), an item with an end (never sold or upgraded), a destroyed item the player threw away, a used-up or expired item, a crafting material | the two windows name sales and failed upgrades; the others are not losses the windows show (RE open, section 5) | `ro_game::item_recovery` |
| 5 | The price of a sold item is what the sale paid. A lost row is kept with its `BuyPrice` × pieces × 30, at most the gold carry cap (guessed, the factor is HDKO's), but no path charges it: its reclaim costs its recovery row's `RecovedCostPrice` (verified, R-K319-3; section 1d) | guessed (`docs/phase-8/guessed-values.md`) | `ro_game::item_recovery` |
| 6 | An item can be claimed for 7 days after it was kept; a window lists the 50 newest of its rows in that time (the Item-recovery window the 50 newest of its sold and reclaimable lost rows together), claimed ones with `is_claimed` | guessed (same) | `ro_game::item_recovery`, `ro_server::item_recovery::RecoveryDesk::buyable` |
| 7 | Rows are not deleted by the server yet | the claim window bounds what is served; the purge belongs with the economy log's period (section 5) | — |
| 8 | The economy rows of a claim: the item `EGiveItemType::ItemRecoveryModule` (24), the gold `EGoldLossType::ItemRecoveryModule` (24); counterpart none | client enums that name the item recovery; which of `ItemRecoveryModule` (24) and `ItemRecoveryModuleRecover` (29, the GM page's soulbound recovery) the official window writes is guessed | `EconomyReason::ItemRecovery` |
| 9 | A lost item can be reclaimed only when its item has a client recovery row (`content.item_recovery`) of the flag it carried; the Item-recovery window lists it beside the sold items, the Gift of Reclamation pool lists every loss. The player's reclaim is the `item-recovery` buy, never `Server_RecoverItem` | K341 (3); the RE shows that no player window sends `Server_RecoverItem` and that the pool window only lists | `ro_server::item_recovery`, `ro_game::item_recovery::reclaim_terms` |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~The keys of `item-recovery` requests~~ settled (RE K319 Q1) | — | — |
| 2 | The meaning of the entry key `type`; the payload of `item-recovery-success` (a buy is answered with the refreshed `item-recovery` list meanwhile); an error form of the window, if any | the `type` key, a success or error answer of a buy | RE peer (Item-recovery_C, MMOPlayerController.ItemGenericEvent) |
| 3 | ~~How a lost item is reclaimed and paid~~ settled (R-K319-3: gold `RecovedCostPrice`, optional premium; the client-emitter clarification: the player's reclaim is the `item-recovery` buy, `Server_RecoverItem` is the GM/RAP path). Still open: whether the official Item-recovery list carries the lost items the way ours does (beside the sold ones, newest first) and which item number its `itemId` shows for one (the lost or the recovered item; ours: the lost); whether `type` tells a sold entry from a lost one; whether `NeedPremiumForExchange` is ever set (no asset stores it, it is not imported); the `Client_*` answer of `Server_RecoverItem`; whether the pool's answer rides `message` without an `event` key | the list's form for lost items; the premium gate's data | RE peer (`Item-recovery_C` `isInitItemRecovery`, `RecoveryIsInitItemRecovery`), an official recording |
| 4 | Official prices, the time an item stays recoverable, how many are listed; whether the Gift of Reclamation is paid at all | the guessed values of decisions 5 and 6 | an official recording |
| 5 | Other losses the windows show (a crafting failure, a destroyed item, an expired item) | decision 4 | RE peer; an official recording |
| 6 | The purge of old rows (with the economy log's period, K276 (3)) | the table's growth | Phase 8 follow-up |

## 6. Verification

`crates/ro-db/tests/item_repo.rs` and `crates/ro-db/tests/repo_memory.rs` through `crates/ro-db/tests/recoverable_item/mod.rs`
(the same steps on Postgres and in memory: a kept row, its list, one claim, a second one refused, a claim too late or of
another character refused); `crates/ro-game/tests/shop/sales.rs` and `crates/ro-game/tests/upgrade/anvil.rs` (a sale and
a failure keep the item); `crates/ro-game/tests/item_txn/recovery.rs` (a claim's transaction and its refusals); `crates/ro-game/tests/upgrade/recovery.rs` (a claim through the instance: once with its price, the refusals, K145);
`crates/ro-server/src/item_recovery.rs` unit tests (the lists read and the claims sent for the clan socket, the
entries and claim answers the socket sees; the Item-recovery list holds the sold and the reclaimable lost rows newest
first, at most 50, a lost row at its recovery row's fee; a claim of a reclaimable lost row goes on with its terms; a
lost row without a recovery row and another character's rows never reach the instance);
`crates/ro-social/src/recovery.rs` unit tests (the requests judged, a buy checked against the list, the answers'
keys, the K329 notice text of every refused or uncertain buy and none for a claimed one);
`crates/ro-social/tests/item_recovery.rs` (both windows end to end on the clan socket: the lists, a buy, another
character's row, a stale position, a buyer playing nowhere, an unknown outcome or a refusal of the server, each with
its notice after the list); `crates/ro-game/tests/upgrade/recovery.rs` (a reclaim through the instance: the asset's fee and item once, the
refusals for gold, premium and a row that is not the reclaim's; a lost row without terms is never claimed);
`crates/ro-game/src/item_recovery.rs` unit tests (only a lost item with a recovery row of its flag has terms);
`crates/ro-social/tests/item_recovery.rs` (a lost item reclaimed with the `item-recovery` buy at its fee, once; one
only in the pool refused as not listed with the notice, a stale position too);
`crates/ro-game/tests/item_services/recovery.rs` (`Server_RecoverItem`: a full GM's conversion; anyone else's
refused as an unauthorized GM call with nothing changed; the authority read at every call).
