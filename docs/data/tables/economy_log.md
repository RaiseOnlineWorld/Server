# `game.economy_log` — append-only audit of item and gold exchanges

> **Design approved by the user on 2026-12-11 (K133)**, with the counterpart as kind + id and the server reasons as a catalog server enum. The migration is `migrations/game/0021_economy_log.sql`. **Reason decoding amended on 2026-12-11** by the Phase 3 pre-flight ruling M7 (controller, reported to the user): `reason` is decoded by one rule per row and `amount` is signed; no column was added or removed. Player-to-player trade and the player merchant are logged in this table too (Phase 4 adds their rows; the columns already fit them). Plan Task 9 of `docs/superpowers/plans/2026-12-11-phase-3-combat.md`; decision D-8.

| Field | Value |
|---|---|
| Kind | dynamic (server-written log) |
| Task group | Phase 3 (new; not part of groups 14a-14g) |
| Table comment | `server: one row per committed item or gold exchange, append-only` |
| Table status | approved design; the reason codes follow verified client enums, our own ones are guessed |
| Approval | approved 2026-12-11 (K46, K133) |
| Extractor | none |
| Rows | none at install; one row per committed Exchange (D-1) and per gold change, the gift of a new character included (§10) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Enum | `catalog/enums/rise/trade_economy.toml`: `EGoldLossType` (ItemRepair 0 ... NpcBuy 5, NpcSell 6, NpcDrop 7, GateTeleport 15 ...) | reason codes for gold, gains and losses alike (NpcSell names a gain) | verified |
| Enum | `catalog/enums/rise/trade_economy.toml`: `EGoldLogType` (Gain 0, Loss 1, Default 2) | only the direction of a gold change; **not stored** (the sign of `gold_delta` carries it) | verified |
| Enum | `catalog/enums/rise/item.toml`: `EGiveItemType` (0 MonsterDrop, 1 GMCommand, 2 NPCShop, 16 FreeShopReward, … 29) | reason codes for item gains | verified |
| Enum | `catalog/enums/rise/item.toml`: `EItemDeleteOperationType` (UserSelf 1, GM 2, NpcSelling 4, …) | reason codes for item removals | verified |
| Enum | `catalog/enums/rise/item.toml`: `EItemDeleteType` (Inv 0, Bank 1, Equip/Bag 2, None 3) | the **container** an item was deleted from, not a reason; not stored | verified |
| Table | `item.md`, `character.md`, `item_instance.md` | foreign keys and serial rules (K58) | verified |

The client enums name the reasons the official game uses. The client enums are checked first: item gains use `EGiveItemType` where it names the reason (monster drop, GM command, NPC shop, free shop; Phase 3 enum review, `docs/phase-3/enum-review.md` §2b), item removals `EItemDeleteOperationType`, gold changes `EGoldLossType`. Only a reason no client enum names takes a code of the server enum `ServerEconomyReason` from 1000 (K133). Plan Task 15 checked the candidates against the enums when it created the server enum (`catalog/enums/server/economy.toml`): the test shop is `EGiveItemType::FreeShopReward` (16), so it needs none; a player's drop to the ground and its pick-up were given `GroundDrop` (1000) and `GroundPickUp` (1001), which no row ever carried: the client has no such request (`docs/phase-4/RE.md` Q9-2), so Phase 4 Task 9 removed them and their numbers stay unused. Phase 4 Task 8 adds `BankDeposit` (1002) and `BankWithdrawal` (1003): an item that crosses between a character and its account's bank gets one row from the character's side (a merge or a split one row for the pieces moved, with the serial of the character's stack); gold has the client's own `EGoldLossType::Banka` (3). The item services of Phase 4 Task 11c need no server reason: the item received is `EGiveItemType::CrossExchange` (19), `ChangeItemModule` (25) or `ItemRecoveryModuleRecover` (29), the items given `DeleteOperationItemExchange` (13), the gold `EGoldLossType::CrossExchange` (22) or `ItemRecoveryModule` (24); locking or unlocking an item writes no row, the owner stays. Phase 4 Task 11b adds `ItemUpgraded` (1004): the item an upgrade or a fall back gives. An attempt writes `-1` of the old item and `-n` of every material with `EItemDeleteOperationType::DeleteOperationUpgrade` (9), `+1` of the new item under the **same serial** with `ItemUpgraded`, and its gold with `EGoldLossType::ItemUpgrade` (8); a destroyed item has no `+1` row, and a fall back to the same item neither row. P9-306 adds `NewCharacterGift` (1009): the gold and the items a new character gets at its creation (K284; §10); no `EGiveItemType` or `EGoldLossType` member names them. The counterpart kinds are `EconomyCounterpartKind`: Npc 1, Ground 2, Gm 3, TestShop 4, Player 5, Merchant 6. How a stored `reason` is read is the decoding rule in §2.

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| HDKO `docs/server/PersistenceSystem.md` | audit rows written in the same transaction as the change | Rise defines no server audit table | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `log_id` | — | bigint | Row number | — | — | no | guessed | `GENERATED ALWAYS AS IDENTITY`, primary key |
| `occurred_at` | — | timestamptz | Server time of the commit (injected clock, R-ARCH-8) | — | — | no | guessed | |
| `character_id` | — | bigint | Character whose items or gold changed | — | — | no | guessed | FK `game.character(character_id)` |
| `kind` | — | smallint | 1 = item, 2 = gold | — | — | no | guessed | CHECK in (1,2) |
| `reason` | — | smallint | Why the row was written, decoded per row (below) | — | see 1a and the decoding rule | no | guessed | server reasons are a catalog server enum `ServerEconomyReason` in its own range from 1000, never overlapping the client codes (K133) |
| `item_serial` | — | bigint | Serial of the item involved | — | — | yes | guessed | NULL for a pure gold row; no foreign key (the item may be destroyed) |
| `item_id` | — | integer | Item table id of the item involved | — | — | yes | guessed | FK `content.item(item_id)` |
| `amount` | — | integer | Signed item count: positive = gained, negative = removed | — | — | yes | guessed | NULL for a pure gold row; never 0 on an item row (its sign selects the reason enum) |
| `gold_delta` | — | bigint | Signed change of carried gold (negative = loss) | gold | — | yes | guessed | NULL for a pure item row; gold is `i64` (Phase 3 constraints) |
| `counterpart_kind` | — | smallint | Other side's kind: npc, ground, gm, test shop; in Phase 4 also player (trade) and merchant (player merchant) | — | `EconomyCounterpartKind` (catalog server enum, created by plan Task 15) | yes | guessed | K133; NULL only where there is no other side |
| `counterpart_id` | — | bigint | The other side's id: npc id, or the other character's id for trade and merchant | — | — | yes | guessed | NULL for ground, gm and test shop |

**Decoding rule of `reason` (pre-flight ruling M7, 2026-12-11).** One rule per row, so every stored code has exactly one meaning:

| Row | Condition | `reason` is a code of |
|---|---|---|
| any | `reason` ≥ 1000 | `ServerEconomyReason` (catalog server enum, K133) |
| gold (`kind` 2) | `reason` < 1000 | `EGoldLossType`; the direction is the sign of `gold_delta` (`EGoldLogType` is not stored) |
| item (`kind` 1) | `reason` < 1000 and `amount` > 0 | `EGiveItemType` |
| item (`kind` 1) | `reason` < 1000 and `amount` < 0 | `EItemDeleteOperationType` |

The counterpart: `counterpart_kind` + `counterpart_id` (K133). The id is the npc id for an NPC and, from Phase 4, the other character's id for trade and the player merchant; it is NULL for ground, GM and test shop, and both columns are NULL where there is no other side.

**Limit: a split changes the serial (Phase 4 Task 8).** When a part of a stack crosses between a character and the account's bank, the pieces form a new stack with a new serial. The one row names the stack they left: 15 of 40 potions put into the bank are `-15` of the old serial, and no row names the new one. When the new stack is taken out later, its row is `+15` of a serial no earlier row knows. Pieces that join a stack lose their serial the same way. The totals per character and item are exact; following pieces by serial is not possible. An audit follows stacks by `item_id`, `amount` and the reasons `BankDeposit` and `BankWithdrawal` (1002, 1003), not by `item_serial`. A single item keeps its serial everywhere.

### 2a. Guessed columns

The table is ours (K133), so its columns have no Rise original. Reason codes for server-only reasons are guessed until observation or a decision fixes them (R-PROTO-10).

### 2b. Source columns not imported

none (no source table).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `economy_log_pkey` | `(log_id)` | identity never repeats |
| Check | `economy_log_kind_check` | `kind in (1,2)` | closed set |
| Check | `economy_log_payload_check` | `reason >= 0 and (counterpart_id is null or counterpart_kind is not null) and ((kind = 1 and item_id is not null and amount is not null and amount <> 0 and gold_delta is null) or (kind = 2 and gold_delta is not null and item_id is null and amount is null and item_serial is null))` (migration `game/0048`, Phase 4 Task 9; before it only the first half of each kind) | a row carries what its kind needs and nothing of the other kind; an item row's sign selects its reason enum (§2) |
| Foreign key | `economy_log_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | a log row without a character is refused (test `economy_log_refuses_a_row_without_character`); characters are not hard-deleted while logged |
| Foreign key | `economy_log_item_id_fkey` | `→ content.item(item_id)` `ON DELETE RESTRICT` | as `item_instance` |
| Index | `economy_log_character_id_occurred_at_idx` | `(character_id, occurred_at)` | the audit query "what did this character exchange between two times"; also covers the character FK |
| Index | `economy_log_item_id_idx` | `(item_id)` | covers the item FK (`every_foreign_key_has_a_covering_index`) |

Append-only: the server role gets INSERT and SELECT only, no UPDATE or DELETE. `scripts/db/grants.sql` gives the role exactly that (Phase 8 Task 5, G-P3-26; [database-operations.md](../../tools/database-operations.md)). Besides, the only writer (`ro-db` `repo::economy_log`) offers an insert and a read and nothing else, and a test scans the production sources for any other statement on the table. The same writer cannot build a row the payload check refuses. No purge in Phase 3; retention is a gap-list row.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written in the Exchange's own database transaction | the log and the change commit together or not at all; a dupe investigation can trust it | D-8, spec 11.4 |
| 2 | One table for items and gold, split by `kind` | one audit trail per character; a shop sale writes an item row and a gold row in one transaction | D-8 |
| 3 | No foreign key on `item_serial` | the serial may no longer exist in `item_instance` after destruction or a sale | K58 |
| 4 | Reasons reuse the verified client enums; item gains use `EGiveItemType` first, and a server reason from 1000 only where no client enum names the reason | no new vocabulary where Rise already has one | catalog enums, K133 |
| 5 | Exchanges and gold changes only; Consume and Rearrange are not logged (a destroy is a Rearrange) | they have no counterpart and would flood the table; the Exchange class is where duplication and loss can happen | D-1 |
| 6 | `reason` is decoded by one rule per row (§2); `amount` is signed | the client code spaces overlap (`EGoldLogType` 0–2 inside `EGoldLossType` 0–20; `EGiveItemType` 0–29 inside any removal enum), so a code alone is ambiguous; the kind and the sign pick the enum without a new column | pre-flight ruling M7 (2026-12-11) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Code space of server-only item reasons (loot pick-up, GM give, test-shop give, ground drop) | — | **resolved (K133):** catalog server enum from 1000, only for reasons no client enum names; item gains use `EGiveItemType` first (2026-12-11) |
| 2 | Should `counterpart` become a small enum column instead of text | — | **resolved (K133):** `counterpart_kind` + `counterpart_id`; trade and merchant are logged here too |
| 3 | Retention and purge of old rows | later phase | gap-list row |

## 6. Verification

- **Parity:** not an imported table; no `ro-import report` row.
- **Sample row:** a shop purchase writes one item row (`amount` > 0, `reason` = `EGiveItemType` NPCShop 2, counterpart npc) and one gold row (`gold_delta` < 0, `reason` = `EGoldLossType` NpcBuy 5) with the same `occurred_at` and `character_id`; a sale writes an item row with `amount` < 0 and `EItemDeleteOperationType` NpcSelling 4 and a gold row with `gold_delta` > 0 and `EGoldLossType` NpcSell 6 (R-TEST).
- **Mapping vs migration:** this table has no mapping file; the migration is the definition.
- **Enum values (decoding rule of §2):** every `reason` ≥ 1000 exists in `ServerEconomyReason`; every other gold `reason` exists in `EGoldLossType`; every other item `reason` exists in `EGiveItemType` when `amount` > 0 and in `EItemDeleteOperationType` when `amount` < 0; no item row has `amount` = 0.

## 7. Cash and Action Points (Phase 4 Task 28; approved 2026-12-21, K204 (3))

K203 (1): every change of Rise Cash goes to this log like gold. Rise Cash and Action Points are no gold, and `gold_delta` means "carried gold" (R-DATA-1: a column's meaning does not change), so two kinds and one column are added (migration `game/0051` with `account.cash` and `cash_shop_order`):

| Change | Definition |
|---|---|
| `kind` | 3 = Cash (Rise Cash) of the account (through the named character), 4 = Action Points of the character; `economy_log_kind_check` becomes `kind in (1,2,3,4)` |
| new column `currency_delta` | bigint, NULL: the signed change of the currency the kind names (kind 3 Rise Cash, kind 4 Action Points); NULL on item and gold rows |
| `economy_log_payload_check` | adds `(kind in (3,4) and currency_delta is not null and currency_delta <> 0 and item_id is null and amount is null and item_serial is null and gold_delta is null)`, and kinds 1 and 2 require `currency_delta is null` |
| decoding of `reason` | kinds 3 and 4: `reason` ≥ 1000 is `ServerEconomyReason`, below 1000 an `EGoldLossType` code (the client's money reasons; a GM's give or take is `GMProcess` 12) |
| new server reason | `ServerEconomyReason::CashShopPurchase` (1006): the Rise Cash, Action Points or gold a web shop purchase pays; no client enum names it (`EGoldLossType` has no shop member). The items a purchase gives are `EGiveItemType::ShopingMall` (8) |
| an awakening's Action Points | kind 4, `currency_delta` the points taken (negative), `reason` `EGoldLossType::AwakeningLevelChange` (30), the fee's reason; in the awakening's own transaction beside its item and gold rows (Phase 6 Task 18, audit A-1) |

## 8. The order of a Cash purchase (Phase 4 Task 36, review M-5)

No column is added: two members of the server enums say what the existing columns hold.

| Value | Meaning |
|---|---|
| `counterpart_kind` 8, `EconomyCounterpartKind::CashShopOrder` | `counterpart_id` is the `cash_shop_order_id` the row paid. Every Cash row of a purchase (`kind` 3) carries it; the order row names the product, the buyer and a gift's recipient |
| `reason` 1008, `ServerEconomyReason::CashShopGift` | Cash paid for a gift to another account, and with a **positive** `currency_delta` the same Cash coming back because the recipient refused the gift (Phase 8 Task 12, K223 (2)); an own purchase stays 1006. (1007 is `CharacterService`, Phase 4 Task 34) |
| `reason` 1030, `ServerEconomyReason::DungeonKey` | the key an entry into a dungeon uses up (Phase 7 Task 10); a key that comes back is a gain with the reason of a reward. (1020 to 1023 are Phase 6's) |

Cash rows written before this change, and the rows of purchases paid with Action Points or gold and of deliveries, keep `counterpart_kind` 7 (`CashShop`) with the product's number.

## 9. A web shop order given away (K256; migration game/0093)

No money and no item moves: a paid order that waits changes its owner. It is logged all the same, so that an audit sees who gave what.

| Change | Definition |
|---|---|
| `kind` | 5 = a waiting web shop order was given away by `character_id` |
| the row | `reason` 1008 (`CashShopGift`), `counterpart_kind` 8 (`CashShopOrder`), `counterpart_id` the order; every value column NULL. The recipient stands in the order row |
| how many | one row per order that moved: a premium and each of its free pieces |
| `economy_log_payload_check` | adds kind 5: `counterpart_id` not NULL, no item, amount, serial, gold or currency |

On a Cash row (`kind` 3) the reason 1008 still means "Cash paid for a gift".

## The period of the rows (K276 (3), migration game 0455)

The rows are kept `db.economy_log_keep_days` days (default 30). Once a day the server calls
`game.purge_economy_log(keep_days, batch)`, batch after batch of 10,000 rows, oldest first; the function
runs with the owner's rights (`SECURITY DEFINER`), refuses a period under one day and a batch outside 1 to
100,000, and is the only way the server role removes a row (`scripts/db/grants.sql`, `server_calls`).

## 10. The gift of a new character (P9-306, K284)

No column is added. The creation of a character writes the rows of its gift in its own transaction (`ro-db` `repo::character`, `create`; the memory repository the same), so gold that leaves a new character has a logged source.

| Row | Values |
|---|---|
| gold | `kind` 2, `gold_delta` = the start gold (`content.character_new_value.gold`); no row for 0 gold |
| item | one per start item (`content.character_new_item`): `kind` 1, its new serial, item id and `amount` (positive) |
| both | `reason` 1009 (`ServerEconomyReason::NewCharacterGift`), `occurred_at` = the character's `created_at`, no counterpart (the server gives it) |
| order | the gold row first, then the items in the order of the start template |

The reason comes with the start grant (`StartGrant::gift_reason`), which the content's start template sets; a grant without a reason (characters that tests make to test something else) writes no row. Loyalty, Action Points and the account's bank money of its first character are no carried gold and no item, so the gift writes no row for them.

## 11. The market and the clans (Phase 6 Task 3; no schema change)

New members of the server enums (`catalog/enums/server/economy.toml`). `amount` and `gold_delta` stay what they are, changes of what a character **carries**: goods on sale and in the My Orders box are not carried, as pieces in the bank are not.

| Step | Rows, all in the name of who acts |
|---|---|
| goods go on sale | item `-n`, `ServerEconomyReason::MarketListed` (1020) |
| gold goes into a buy order | gold `-price × n`, `EGoldLossType::Pazar` (4) |
| a purchase in the marketplace | gold `-price × n`, `Pazar`; the item's row comes when it is taken out of the box |
| a purchase at a hired merchant | the same, and item `+n`, `EGiveItemType::AuctionHouse` (20) |
| goods given to a buy order | item `-n`, `MarketListed` |
| bought goods taken out of the box | item `+n`, `EGiveItemType::AuctionHouse` |
| goods or gold that came back | item `+n` or gold `+`, `MarketReturned` (1021) |
| gold of a sale taken out of the box | two rows: gold `+price × n`, `Pazar`, and gold `-tax`, `MarketTax` (1022) |
| goods whose time ends in the market | item `+n`, `MarketReturned`, and `-n`, `DeleteOperationExpirationItemTimeOut` (14), by the server |
| a clan is founded, gold is donated | gold `-`, `EGoldLossType::Clan` (18) |
| Rise Cash or action points are donated | kind 3 or 4, `Clan`; battle points have no kind, `game.clan_log` names them |
| material is donated | item `-n`, `ClanMaterialDonated` (1023) |
| an item goes into the Clan Bank or comes out of it | item `-n`, `ClanBankDeposit` (1024), or `+n`, `ClanBankWithdrawal` (1025) |
| the refund of a removed member | kinds 3 and 4 at once, gold when it is taken out of the box: `EGoldLossType::ClanRefund` (29) |
| castle tax the owner clan's leader took in the castle tax window (P11-104) | gold `+`, `CastleTaxWithdrawn` (1028), when it is taken out of the box |

The counterpart is `EconomyCounterpartKind::Market` (20) with the listing's number or `Clan` (21) with the clan's; a sale at a stall the player stands behind is a trade between two players and keeps `Merchant` (6).

Over all characters, the sum of the gold rows plus the gold in deposits and boxes changes by the tax alone.
