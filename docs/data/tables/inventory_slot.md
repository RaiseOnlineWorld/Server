# `game.inventory_slot` — where each item is

Mapping: `docs/data/mapping/inventory_slot.toml`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14b |
| Table status | guessed (column `account_id`) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | none at start; one per `game.item_instance` |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `MMO_Native_Player`: `InventoryArray`, `EquipmentArray`, `BagsArray`, `BankaArray`; `InventorySlotInfo.SlotNumber` | the containers | verified |
| Client code | function 0x1457A6F50 creates the arrays with 32, 40, 100 and 160 elements | slot ranges | verified |
| Wire layouts | TCP 0x31 sends bags, inventory and bank; TCP 0x03 the equipment; 0x34 addresses a slot as container and index | same containers | verified |
| Enum | `ELogTimingProcessSourceType`: Animals 1, Inventory 2, Equipment 3, Bag 4, Bank 5; `EquipmentType` for equipment slots | container numbers, slot meaning | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `warehouses.account_id` | the bank belongs to the account | HDKO stores the bank as one binary block | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `item_serial` | `SerialNum` | bigint | the item; primary key, so an item is in at most one place | — | — | no | verified |  |
| `container` | `ELogTimingProcessSourceType` | smallint | 2 Inventory, 3 Equipment, 4 Bag, 5 Bank; 0 None and 1 Animals are not used here | — | ELogTimingProcessSourceType | no | verified |  |
| `character_id` | — | bigint | owner of inventory, equipment and bags; NULL for the bank | — | — | yes | verified |  |
| `account_id` | — | bigint | owner of the bank; NULL otherwise | — | — | yes | guessed | user decision K57 (2026-12-07): the bank belongs to the account and is shared by its characters, as in KO/HDKO:warehouses; still to be confirmed by observation on the official server (the captures show one character only) |
| `slot_number` | `SlotNumber` | integer | index inside the container, from 0 | — | — | no | verified |  |
| `clan_id` | — | integer | owner of the Clan Bank (container 103); NULL otherwise | — | — | yes | guessed | K227 (2); migration game/0510, approved K240 (1) (section 8) |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `account_id` | guessed | bank per account: user decision K57, to be confirmed by observation (open question 1) |
| `clan_id` | guessed | ours: the client has no such field (Phase 6 Task 12c) |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `inventory_slot_pkey` | `(item_serial)` | an item is in at most one place |
| Foreign key | `inventory_slot_item_serial_fkey` | → `game.item_instance(item_serial)` `ON DELETE RESTRICT` | no place without an item |
| Foreign key | `inventory_slot_character_id_fkey` | → `game.character(character_id)` `ON DELETE RESTRICT` | table of 14a; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | `inventory_slot_account_id_fkey` | → `game.account(account_id)` `ON DELETE RESTRICT` | table of 14a; created by the cross-group migration game 0010 (ruling P64) |
| Unique | `inventory_slot_character_id_container_slot_number_key` | `(character_id, container, slot_number)` `DEFERRABLE INITIALLY IMMEDIATE` | one item per slot; deferrable so that two items can change places. Also serves loading a character |
| Unique | `inventory_slot_account_id_container_slot_number_key` | `(account_id, container, slot_number)` `DEFERRABLE INITIALLY IMMEDIATE` | the same for the bank |
| Check | `inventory_slot_owner_check` | `container = 5`: `account_id` set and `character_id` NULL; otherwise the reverse | exactly one owner |
| Check | `inventory_slot_slot_number_check` | at least 0 and below 32 (container 2), 40 (3), 100 (4), 160 (5); no slot is valid for another container | the array sizes of the client; also rejects unknown containers |

Deleting an item: delete its slot row, then its instance, in one transaction. Moving an item: one conditional `UPDATE` (rules in `item_instance.md` §4). A deferrable unique key cannot be the target of `INSERT … ON CONFLICT`; upserts may use only the primary key `(item_serial)`, which is not deferrable.

## 4. Decisions

**Containers**

| Container | Slots | Notes |
|---|---|---|
| 2 Inventory | 0..31 | highest observed 26; deathmatch presets use 31 |
| 3 Equipment | 0..39 | the slot number is the `EquipmentType` value (39 = PIERCING) |
| 4 Bag | 0..99 | one array for all worn bags (equipment slots 19, 20, 23, 36); how bag and slot give the index is open |
| 5 Bank | 0..159 | the client searches it in pages of 32, so 5 pages; highest observed 85 |

**Other places the client knows, not stored here in Phase 0**

| Place | Client name | Plan |
|---|---|---|
| Trade window | `TradeItemler` | memory only; the items stay in the inventory and are locked |
| Market stall, also offline | `PazarItemler`, `PazarBackupDb` | Phase 6 |
| Goods waiting to be picked up | `OfflineInventorySlot` with `ShopType`, time and text | Phase 6 |
| Auction house | `AuctionHouse_*` calls, own service | Phase 6 |
| Clan warehouse | only a widget (`ClanWareHouseDestory`) and the bonus `ClanBuildingItemSlot`; no item array was found | Phase 6, needs observation |
| Mail with items | no struct or call was found | none |
| Loot boxes | `BoxInventory` | memory only |
| Mounts and pets | `CharacterAnimals` (container 1) | not an `InventorySlotInfo`; own table later |

A later place becomes a further container number here, with its details in a side table that references `item_serial`. Then the rule "exactly one place" keeps holding.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Two tables instead of one | as planned; moves touch only this small row, wear touches only the item row | plan 14b |
| 2 | Container numbers from `ELogTimingProcessSourceType` | a client enum that names all four containers with distinct values (`EItemDeleteType` gives 2 to both Equip and Bag) | client enum |
| 3 | Empty slots have no row | the packets list filled slots only | pcap 0x31 |
| 4 | A check on container and slot range: the recorded exception to "no CHECK on enum columns" (N-19) | user decision K58. N-19 protects imports from new client values; this table is written by the server only, and the check stops items from reaching slots that no client can show. A patch that enlarges a container needs a migration | K58, R-ARCH-7 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | (Served since Phase 4 Task 8 as the account's, `docs/phase-4/re-bank.md`.) Confirm on the official server that the bank is shared by all characters of an account (user decision K57 takes it as shared) | nothing; the design follows K57 | observation with a second character on the official server; if it is per character, only the owner check changes |
| 2 | How do bag and slot number give the index 0..99 (4 x 25 is likely)? Partly answered (blockers.md R3-01, live read): on the wire a bag slot is a tab (`SourceBagTab`) and a 0-based index within it, so the client maps its UI slot to (tab, index); since then (blockers.md "Bag tab → inventory index", static): 25 slots per bag, 4 bags (tabs 0..3), `absoluteSlot = (tab + 1) × 25 + local`; open is the base of tab 0 (25 does not fit the 100 elements of `BagsArray`, so either another array or base 0) | bags (Phase 3 since K129, pre-flight m20): `ServerBagProcess` and `RobBagExpansionSlots` are decoded and not served until this is resolved (Phase 3 Task 19, gap row G-P3-41) | observation of `ServerBagProcess` with two bags, or the `InventoryBags` widget's `BaseIndex` bytecode |
| 3 | ~~Bank money (`BankaMoneyDb`, sent in 0x31) has no column in the current 14a design~~ **Resolved:** the column is `game.account.bank_money` (14a; the bank belongs to the account, K57) | nothing | closed |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** a positive and a negative test per constraint, including a swap in one statement and the deferred check at commit.

## 7. Two places of the market (Phase 6 Task 3; approved 2026-12-22, K231 (3))

Migration `game/0234_inventory_slot_market.sql`, on its own: it is the one change of the phase that is not purely additive. Only `inventory_slot_slot_number_check` is replaced. It accepts everything it accepted before, so every stored row stays valid; `inventory_slot_owner_check` already fits, because both places belong to a character.

| Container | Slots | Holds | Its row beside the slot |
|---|---|---|---|
| 100 `ServerContainer::MarketEscrow` | 0..127 | goods on sale: up to 20 orders (Craft) and the lines of one hired merchant (the client's buying window has 20; the selling window's number is not read yet) | `game.market_listing` |
| 101 `ServerContainer::MarketClaim` | 0..255 | the My Orders box (256 is guessed) | `game.market_claim` |

102 is kept for the event stakes of Phase 7 and not allowed here; 103 is the Clan Bank (section 8).

| # | Decision | Reason |
|---|---|---|
| 1 | The numbers start at 100 and are a server enum | they are no values of the client's `ELogTimingProcessSourceType`, whose range stays free |
| 2 | A character's load skips containers from 100 on, and so do the durations and rune flags of a save | the player does not hold these items; a late save must not change goods on sale |
| 3 | An item transaction that names one of these places is refused (`ItemTxnRecord::touches_server_places`) | only a market record, which writes the listing or entry too, moves items there |
| 4 | An item there always has its listing or entry; both reference `item_serial` | `MarketRepo::load_all` reports any item without one (`strays`), and never moves it by itself |

Tests: `ro-db::market_repo` `escrowed_item_has_one_place`, `bank_and_bag_slot_checks_are_unchanged`, `a_sale_moves_goods_and_gold_once` (a load does not see the goods).

## 8. The Clan Bank (Phase 6 Task 12c; approved 2026-12-22, K240 (1))

Migration `game/0510_inventory_slot_clan_bank.sql`. In plain words: an item can now also belong to a clan. The table gets one column, `clan_id`, which is empty for every stored row, a key "one item per slot of a clan", and the two checks are replaced by wider ones that accept everything they accepted before.

| Container | Slots | Holds | Owner |
|---|---|---|---|
| 103 `ServerContainer::ClanBank` | 0..255; how many a clan uses is a setting, 160: 5 pages of 32 (PN 17.0.0) | items of the members | `clan_id` |

| # | Decision | Reason |
|---|---|---|
| 1 | The owner is a column here, not a table of its own | "an item is in at most one place" stays the primary key of this table |
| 2 | Only a clan record moves items there (`ItemTxnRecord::touches_server_places` refuses the others) | the clan's row is locked, its rank and premium are checked in the same transaction |
| 3 | A whole stack keeps its row and serial, a part gets a new one; pieces that join a stack end their row. Before a deposit the duration the server knows in memory is written | else a partly used pack would come back as full as its last save |
| 4 | A clan with an item in its bank cannot be disbanded | an item is never lost with its clan (guessed) |

Tests: `ro-db::clan_repo` `the_clan_bank_moves_whole_stacks_once`, `the_clan_bank_in_memory_follows_the_same_steps`, `two_withdrawals_give_one_item`, `the_clan_bank_moves_parts_and_coins`, `parts_and_coins_in_memory_follow_the_same_steps`; `ro-game::social` `bank.rs`.
