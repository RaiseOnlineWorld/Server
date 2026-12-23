# `content.npc_shop_item` — which items each NPC shop list offers

Mapping: [`../mapping/npc_shop_item.toml`](../mapping/npc_shop_item.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 615 source rows → 613 (2 exact duplicates: items 136120049 and 136130049 in group 1000) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `SELLINGITEM` | declared columns and types | verified |
| Client memory | `dump_ram_SELLINGITEM.jsonl` (615 rows) | row data | verified |
| SDK struct | `SELLINGITEM : TableRowBase` (4 x int32) | shape | verified |
| Client code | `IsBuyingSucces`, `GetShopGold`, `NpcSellTablo`, `ShopItem` ([economy-client-evidence.md](../economy-client-evidence.md) E-5, E-6) | which columns are used and how the price is formed | verified |
| pcap | `InitNpcClinet.SellingGrup`, Dorion | NPC → list | observed |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `selling_group_id` | `SellingGroup` | integer | List of goods. An NPC sells the list whose number equals its NpcTable.m_iSellingGroup; group 1000 is the test shop, not an NPC list | — | — | no | verified |
| `item_id` | `ItemNum` | integer | Full item number (ITEMEXT.Num), for example 201002001 | — | — | no | verified |
| `buy_price` | `BuyPrice` | bigint | Not the price a player pays: the client never reads it for NPC lists. Group 1000: category tab 1..9 of the test shop. Lists 201, 254, 255 hold one constant (6 or 1); lists 202 and 253 hold varying values (156..4,050 and 1..8,880) whose meaning is unresolved | — | — | no | guessed |
| `sell_price` | `SellPrice` | bigint | NPC lists: 0 in all 201 rows, never read. Group 1000: number of pieces handed out (0 = default) | — | — | no | verified |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `buy_price` | the client never reads it for NPC lists; the varying values of lists 202 and 253 have no known meaning (open question 3) |

### 2b. Source columns not imported

None.

### 2c. Figures

| Group | Rows | Goods | `BuyPrice` here | Item price (`ITEMEXT.BuyPrice`) | NPCs seen with it (pcap, Dorion) |
|---|---:|---|---|---|---|
| 201 | 42 | basic weapons, shields | 6 in every row | 600..33,600 | Adrian, Groth (weapon merchants); the banks Gordo and Shiva also carry 201 |
| 202 | 40 | basic armor | 156..4,050 | 480..4,000 | Marcus, Draga |
| 253 | 13 | potions | 1..8,880 | 100..50,000 | Althea, Grishka |
| 254 | 36 | upgrade scrolls | 1 in every row | 10,000..20,000,000 | Shael |
| 255 | 70 | supplies, gathering tools, flags | 1 in every row | 2..100,000,000 | Sylas, Ruknar, Jaden |
| 1000 | 414 | +9 equipment, costumes, premium | 1..9 (tab) | 1..7,245,000 | none: widget `ShopItem` (test shop) |

`SELLINGITEM.BuyPrice` equals the item price in 0 of 615 rows.

**How a purchase works in the client (E-5, E-6).** The item must be in the NPC's list; 1..9,999 pieces; item `BuyPrice` not 0; several pieces only of countable items; total at most 2,100,000,000; then weight, gold and free slots. The client shows and checks the price item `BuyPrice` x pieces; what the official server deducts has not been observed. No shop-specific price, no stock or daily limit, no currency other than gold and no nation tax occur in this path. Selling to an NPC pays item `BuyPrice` / 5, plus `premium_type.item_sell_percent` percent of it; items with `ITEMEXT.SellPrice` = 1 pay the full `BuyPrice`.

### 2d. Money safety (server rules, R-RUST-3)

1. **No item may be sold to an NPC for more than it costs.** Content-loader invariant over every NPC list (all groups except 1000): for each item, the highest price an NPC pays back must not exceed what the shop charges. The pay-back is `BuyPrice` / 5 x (100 + `item_sell_percent`) / 100 for the highest `item_sell_percent` of all premium kinds, overrides included, or `BuyPrice` itself if the item has `ITEMEXT.SellPrice` = 1. The invariant holds exactly while `item_sell_percent` <= 400; the imported maximum is 15. A violation stops the server start.
2. Three items of list 255 have `SellPrice` = 1 and are bought back at their full price: 379107000 Bronze Bar (1,000,000), 379067000 Silver Bar (10,000,000), 379068000 Golden Bar (100,000,000). Buying and selling them is a zero-sum exchange; any price override must keep buy and sell price equal for these items.
3. **Arithmetic.** The client multiplies price x pieces in 32-bit integers before it checks the 2,100,000,000 limit. For 24 countable items of the NPC lists, 9,999 pieces overflow, and some counts wrap back to a small positive total (Epic Upgrade Scroll, 1,400,000 x 3,068 → 232,704). The server computes every price in `i64` with checked arithmetic and refuses an overflow (R-RUST-3); it never trusts the client's total.
4. **Test shop (group 1000): imported and open (user decision K55).** The server answers `Server_GetFreeShop` with `Client_GetFreeShop(isAvailable)`, where `isAvailable` is the server setting `test_shop_open` in `game.server_settings` (K21), default `true` (seeded by game migration 0006; a missing `test_shop_open` row means the default, `true`); setting it to `false` closes the shop without a restart of the import. Every `Server_TestShopGiveRewardItem(ItemId, iRewardCount)` is still checked: the item must be a row of list 1000, the count must be 1 or more and at most the row's piece count (`sell_price`; 1 when it is 0); anything else is refused and recorded (R-SEC-3). No item outside list 1000 is ever given free. While `test_shop_open` is `false`, every `Server_TestShopGiveRewardItem` is refused and recorded as well, whatever its content. A granted request follows the normal give-item rules: free inventory slots and weight are checked, and nothing is given if they do not suffice. Ordinary NPC purchases are charged item `BuyPrice` x pieces as in point 3.
5. **Test-shop items cannot be sold to an NPC or traded (user decision K59).** No single value of the Rise enum `ItemFlag` means exactly this: `ITEM_FLAG_NOT_SELLING` (8) names only NPC selling, `ITEM_FLAG_NOT_TRADEMERCHANT` (10) only trade and merchant, and the meaning of `ITEM_FLAG_SOULBOUND` (12) and `ITEM_FLAG_LOCKALL` (17) is not resolved; an item holds one flag. The rule is therefore carried by a **server-side marker** on the item instance, the column `game.item_instance.is_test_shop_item boolean NOT NULL DEFAULT false` (table of group 14b), set when the test shop gives the item. The server refuses NPC selling, trade, player market, mail and auction for marked items and records the attempt (R-SEC-3). Toward the client the item carries `ITEM_FLAG_NOT_TRADEMERCHANT` (10) so that it is shown as not tradeable (guessed: meaning from the enum name). Normal receive rules apply (free slots, weight).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_shop_item_pkey` | `(selling_group_id, item_id)` | 615 rows, 613 distinct pairs; the 2 repeated pairs are equal in every key, so `collapse_identical` loses nothing |
| Foreign key | `npc_shop_item_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 615 rows violate it. Against `ITEMBASE.Num` 468 of 615 rows (466 distinct ids) would violate it: see decision 2 |
| Index | `npc_shop_item_item_id_idx` | `(item_id)` | "which shops sell this item"; foreign key column that is not first in the key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Both price columns are imported although the shop does not use them | 1:1 import, no silent loss (K33). Their comments say "not the price paid". A server that charged them would sell a 20,000,000 gold scroll for 1 gold | E-5; figures 2c |
| 2 | Column `item_id`, foreign key to the full item number, not to `ITEMBASE` | The client resolves an item as `ITEMBASE[n / 1000 * 1000].Ext` → `ITEMEXT_<Ext>[n]` (E-2). The shared name `item_id` replaces the `item_template_id` of the `_format.md` example, whose foreign key would fail in 468 rows | E-2; data |
| 3 | Prices `bigint` | N-16 (a) | naming standard |
| 4 | Group 1000 is imported and open | The user tests with it (K55). Closing it is the server setting `test_shop_open` | _approvals.md |
| 5 | Test-shop items: server marker `is_test_shop_item` on the item instance | User decision K59; no Rise flag value means "not sellable and not tradeable" | K59; enum ItemFlag |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which price does the official server deduct? The client shows and checks item `BuyPrice` x pieces | answered for list 255 (official session 2026-12-12: 1 and 100 arrows at 2 deducted 2 and 200, `official-session-mining.md` §11); Phase 3 Task 23 charges the client's price | session B `#b2` confirms the other lists |
| 2 | NPC → list for NPCs outside Dorion | Phase 4 | **answered** for every placed NPC: `npc_stat.selling_group`, `npc_init_seed.md` section 7 (K187); observed but for the Protean merchants (guessed) |
| 3 | Meaning of `BuyPrice` in lists 202 and 253 (values differ from the item price, for example 1,120 against 800) | nothing (the server does not use it) | observation; maybe an old price list |
| 4 | Does the official server open the test shop? (`Client_GetFreeShop` was not observed) | nothing (our server opens it on purpose) | observation |
| 5 | Does the client show `ITEM_FLAG_NOT_TRADEMERCHANT` on a test-shop item as intended, and what do `ITEM_FLAG_SOULBOUND` / `ITEM_FLAG_LOCKALL` mean? | Phase 4 NPC shop | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** (253, 389017000) equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
