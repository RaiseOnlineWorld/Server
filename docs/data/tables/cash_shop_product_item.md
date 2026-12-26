# `content.cash_shop_product_item` — the items a purchase gives

Mapping: [`../mapping/cash_shop_product_item.toml`](../mapping/cash_shop_product_item.toml). Parent: [`cash_shop_product`](cash_shop_product.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 25 |
| Table status | guessed (22 of 543 rows; `row_status`) |
| Approval | approved 2026-12-20 (K196; `use_count` K199; `_approvals.md`); migrations content 0054 and 0055 (K200); `bound_hours` 2026-12-23 (K249), migration content 0103; `is_tradable` and the times of 46 products 2026-12-23 (K252), migration content 0104; `is_sellable`, `is_bankable` and nine products 2026-12-23 (K255), migration content 0105; the 720 hours of product 287 2026-12-23 (K257 (1)), migration content 0106 |
| Extractor | none |
| Rows | 543, of 368 products: 398 verified, 123 observed, 22 guessed (21 of them decided by the user in K200 and on sale); the 542 of content 0054 and 0055 and the Watcher's of content 0292 (G-P8-71) |

The shop never names an item number. Each row is a conclusion, says how it was reached (`row_basis`) and how sure it is (`row_status`).

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official web shop | name, details, price, picture (2026-12-20) | what the product promises | observed |
| Client items | `content.item`, `content.item_set` (build 2026-12-04) | names, texts, race, slot, uses, and the bonuses of an item: its own columns plus the `item_set` row with the item's number | verified |
| Client exchange groups | `content.item_cross_exchange(_item)` | the client's own lists of shop costumes, wings, cloaks and mattas | verified |
| Client mount and pet tables | `content.mount`, `DT_PetInfoDB` with its pictures | which of several items with one name the client can use | verified |
| Fan guide | `docs/research/riserehberi/` | the Rise Cash price of five products, and for three of them the number of pieces | observed |
| Search summaries of 2026-12-19 | text a search tool gave about shop pages that were not opened | uses of two scrolls | weak: never more than guessed |

HDKO: none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `cash_shop_product_id` | — | integer | the product | — | — | no | observed |
| `item_id` | — | integer | the item, a `content.item` row | — | — | no | `row_status` |
| `item_count` | — | integer | how many of it | — | — | no | `row_status` |
| `use_count` | — | integer | uses **each** item holds when it is given; NULL = the item's own number (`item.duration`) | — | — | yes | `row_status` |
| `duration_hours` | — | integer | time limit of the item, from the purchase on; NULL = none | hours | — | yes | `row_status` |
| `bound_hours` | — | integer | how long the delivered piece stays bound to its character, from the delivery on; 0 = not bound (K249) | hours | — | no | section 2e |
| `is_tradable` | — | boolean | whether the piece may be traded between two players once it is not bound; false = never (K252) | — | — | no | section 2e |
| `is_sellable` | — | boolean | whether the piece may ever be sold, by a player's stall or to an NPC; false only with `is_tradable` false and no `bound_hours` (K255) | — | — | no | section 2f |
| `is_bankable` | — | boolean | whether the piece may lie in the account's bank; false only with `is_sellable` false (K255) | — | — | no | section 2f |
| `row_status` | — | text | section 2b | — | — | no | — |
| `row_basis` | — | text | how the item was found | — | — | no | — |

### 2a. What `use_count` is for

The client's table gives an item one number of uses; the shop sells others: Eternal Heritage 30 (the item: 50), HP Scroll 50 (30), the Plus potions 5000 (1000). K199 (2) therefore keeps the shop's number. It can be higher than the item's own.

### 2b. The three words

| `row_status` | Meaning |
|---|---|
| `verified` | exactly one item of the client fits, and everything that can be compared agrees |
| `observed` | exactly one item fits, but one detail differs, could not be compared, or comes from the fan guide or the shop's picture |
| `guessed` | several items fit, sources contradict each other, or the number of uses is not known. **The product is not on sale** (K196 (2)), unless the user decided the row (K200; its basis starts "K200 (user)") |

### 2c. How the links were found

| Group | Products | Link | Status |
|---|---:|---|---|
| Costumes | 155 | 2 items each: helmet and body | 244 rows verified, 64 observed, 2 guessed (K200) |
| Wings with a variant | 38 | 1 item | 19 verified (HP), 19 observed (Defense) |
| Wings for Coin | 16 | 1 item | verified |
| Capes, cloaks | 28 | 1 item | verified |
| Mattas | 14 | 1 item | verified |
| Regalias | 7 | 1 item | 5 verified, 2 observed |
| Emotes | 22 | 1 item | verified |
| Mounts | 15 | 1 item | verified |
| Pets | 7 | 1 item | 6 verified, 1 guessed (K200) |
| Scrolls, potions, services | 60 | 1 item | 17 decided by the user (K200), 3 without item: section 2d |
| Rewards of premiums | 8 of 11 | 1 to 5 items | observed |

- **Costumes.** The client has exchange groups named `1000Helmet`, `1000Pauldron`, `1300…`, `1600…`, `2000…`: **the number is the shop's price in Rise Cash.** Inside a group, the race (`item.race` = nation, class and gender), the variant (number ending in 0 = HP, 1 = Defense) and the name leave exactly one helmet and one body for every product. The shop's "HP 300" is 150 + 150, "Defense 50" is 25 + 25. All 155 pairs are different.
  - The groups also settle the eight oldest families (Courage, Cat, Bee, Oath, Bull, Beast, Predator, Rhino), which exist twice with one name: 8023…8026 and 8070…8073. The group holds the second range; in the first some races contradict the names.
  - The 32 costumes for 1600 give 3 % experience in the client and 2 % in the official shop's text: observed. Our shop's text says 3 % (G-P4-78, Phase 8 Task 29).
- **Wings, capes, cloaks, mattas.** The client's other exchange groups hold exactly the shop's goods: `WingExchange` 38 = 38, `WingExchangeNews` 16 = 16, `CloakExchange` 8 = 8, `MattaExchange` 14 = 14, `CloakExchangeNew` 21 = 20 and the Red Ribbon Cloak. The bonuses agree line by line.
  - The 19 Defense wings lack the "battle points +2" of the shop's text: their `item_set` row does not exist in the client, only the HP wings have one. Observed. Our shop's text leaves the line out (G-P4-78, Phase 8 Task 29).
- **Regalias.** Apex Predator and Peace exist twice, with slot code 120 and 121. "(Left Item Slot)" is 121: Awakening and Spirit carry the same words and exist only there. Regalia of Spirit gives 200 weight in the client and 150 in the official shop's text: observed. Our shop's text says 200 (G-P4-78, Phase 8 Task 29).
- **Mounts.** Every name exists twice (8004… and 8005…); only the first range is in `content.mount`. "Movement speed 90" is its speed 900. **Chubby** is item 800450010, named "Armored beast": the mount table calls it Chubby, and its picture is the shop's.
- **Pets.** Same rule with the pet table (508149…). The pictures of the pet window were compared with the shop's: six show the same animal.
- **One piece.** An item of one use whose text names no number is taken as one piece.

### 2d. Products not on sale, and the products the user decided (K200)

**Not on sale: 2.** 320, 322 Spin Coin Key: for the shop's own wheel. 548 Watcher was the third until the switch to client build 2026-12-17: nothing in the client of build 2026-12-04 has this name or text. The reasons are in `data/cash-shop/products.json` (`not_on_sale_reason`).

**548 Watcher from client build 2026-12-17 on (G-P8-71):** the item is 508220001 of that build (`dump_ram_ITEMEXT_22`: name "Watcher", text "Inspects the items of a player.", `Kind` 100, `Slot` 17, `Countable` 1; the only item with this name and the only one with this text). The product's text is the item's and "10x": ten pieces, `verified`. `migrations/content/0292_watcher_on_sale.sql` adds the row and puts the product on sale; it moved there from `migrations/build-2026-12-17/content` with the switch to that build. This table has 543 rows since, and 371 products are on sale; `data/cash-shop/products.json` (the source of content/0054, linked against build 2026-12-04) is not changed. The item is the scroll one look of `/playerinfo` uses up (K258 (3)).

**Decided by the user in K200 and on sale, the rows `guessed`** (an approved exception to K196 (2); migration content 0055):

| Products | Why Task 25 left them off sale | K200 |
|---|---|---|
| 276 Great HP Scroll, 278 Great Defense Scroll (110 Rise Cash), 165 Attack Scroll (50) | the shop names no number of uses | 10 uses |
| 277, 279 the same for 495, 166 Attack Scroll (200), 169 Speed Scroll | the same | 50 uses |
| 162 Defense Scroll | the same | 30 uses |
| 284, 498 Heroism Scroll | the same | 20 uses |
| 331, 478 Scroll of Valor | the same | 10 uses |
| 182, 183, 184, 275, 290 XP Boost Scroll | the same | 1 use |

The texts of 184, 275 and 290 follow the item data of client build 2026-12-17 since content 0176 (K272): 50 % Lv 1-70, 40 % Lv 1-75 (named `XP Boost Scroll (Lv1-75)`, required level 1), 30 % Lv 1-85. `tools/cash-shop/generate.py` would write the older shop texts of `data/cash-shop/products.json` again: refresh the copy before it runs.

| 329, 507 Craft Premium | "Mount (30 days)" without a name | the mount Tekir (800450220) for 720 hours, beside the premium and the material bag |
| 54 Kitty (Siamese) | item 508149200 has the name, 508149190 the picture and the name in the pet window | 508149200, the item with the name |
| 427 Rhino Armor (Male) (Defense) | the name says Defense, the text "Hp Bonus : 300" | Defense (807250001, 807260001); its text is the one of 428 Rhino Armor (Female) (Defense) |

K200 says "Defense and HP 30"; of the 17 products only the Defense Scroll is meant: the HP Scroll (161) was already on sale with the 50 uses of its picture, and the Great HP Scrolls have 10 and 50.

Why the scrolls are not simply sold with the item's own number: Attack Scroll, Great HP Scroll and Great Defense Scroll are each sold at two prices with one text, so the shop does sell packs it does not describe, and the one pack it shows (HP Scroll, 50 on the picture) is not the item's number (30).

### 2e. Bound pieces (K249)

What a bound piece may do and what happens at its end: [`item_instance.md`](item_instance.md) section 7. The value belongs to a delivery: changing it changes later deliveries only. A value so large that the end passes 19 January 2038 delivers nothing; the order waits. On a mount or pet it means nothing (the P list is no item).

| Rows | `bound_hours` | Status | Basis |
|---|---|---|---|
| 306 and 506 XP Premium: Mega health potion, Mega mana potion, Magic Puppet, Repair Hammer | 168 | observed | official recording of 2026-12-22: after the purchase of an XP Premium these four pieces lay in the bag with flag 5 and an end exactly 7 days after the delivery second of each. That they came from this package is concluded from its contents; that the package for Action Points (506) is the same, from its equal text |
| mounts: 10 Ariel, 12 Bulba, 14 Tekir, 21 Noir, 22 Zaccur, 23 Dino, 24 Lobo, 25 Rori, 26 Chubby, 28 Ospi, 29 Capri, 30 Scar, 32 Tricera, 37 Ayalon | 48 | observed | the product's text: "Trade available after 48h." |
| pets: 41 Beavae, 42 Puppy (Domino), 44 Otto, 46 Gray Wolf, 47 Dalmatian, 54 Kitty (Siamese), 205 Kitty (Burmilla) | 48 | observed | the same text |
| 161 HP Scroll, 162 Defense Scroll, 165 Attack Scroll, 166 Attack Scroll, 169 Speed Scroll, 170 Name Change Scroll, 182 XP Boost Scroll (Lv1-50), 183 XP Boost Scroll (Lv1-60), 184 XP Boost Scroll (Lv1-70), 262 Gender Change, 275 XP Boost Scroll (Lv70-75), 276 Great HP Scroll, 277 Great HP Scroll, 278 Great Defense Scroll, 279 Great Defense Scroll, 284 Heroism Scroll, 290 XP Boost Scroll (Lv1-85), 498 Heroism Scroll, 501 Gender Change | 48 | observed | the same text |
| 265, 509 Magic Puppet | 168 | observed | the product's text: "Trade available after 168h." |
| 325, 481 Mega mana potion 1000x; 326, 480 Mega health potion 1000x | 168, `is_tradable` false | observed | the product's text: "Cannot be traded." and "Merchant available after 168h." |
| every other row | 0 | no text and no recording | the Bag Expansion delivered in the recording was not bound |

The texts are `content.cash_shop_product.description`, read from the official pages of 2026-12-20 and entered by K252 (1). Our server puts a mount or pet into the P list without an item (K204 (4)), so its 48 hours have no effect: nothing leaves that list.

**"Merchant" is a player's stall, not an NPC.** The client's enums name the stall so (`MerchantState` SELLING and BUYING, `EMerchantStatementOpcodes::SellMerchantCreate`) and keep the sale to an NPC apart (`ItemFlag` 7 NOT_MERCHANT beside 8 NOT_SELLING). An NPC never buys these potions in any case: they are `Kind` 255, which the official sale check refuses (`docs/phase-3/formulas-progression-loot.md` 6.2). So after 168 hours the stall opens for them, once it is built (Phase 6).

**`is_tradable`.** The client's item rows have no column for it (`ITEMBASE`, `ITEMEXT_22`); the client knows it as an item's flag. A piece with `is_tradable` false is delivered with flag 10 (NOT_TRADEMERCHANT: no trade, no stall) and has flag 6 (NOT_TRADE) after its time; without hours it has flag 6 at once.

The package's Power Up Scroll was not in the bag any more at the next login, so nothing is known about it: 0.

`tools/cash-shop/generate.py` does not know the column: rows it writes again start at 0.

### 2f. Products that are never traded (K255 (1))

| Products | The official text | Columns | The piece's flag |
|---|---|---|---|
| 173, 503 Faction Change Scroll | "Non-tradable." | `is_tradable` false | 6 NOT_TRADE |
| 309, 490 Mega health potion (Plus); 310, 489 Mega mana potion (Plus); 312, 487 Eternal Heritage | "Cannot be traded or sold." | and `is_sellable` false | 10 NOT_TRADEMERCHANT |
| 287 Quiver of Eternity | "Cannot be traded or sold or stored in the bank." | and `is_bankable` false; `duration_hours` 720 (K257 (1)) | 21 NOT_TRADEMERCHANTBANK |

The client has one flag for each step, so the texts need nothing of our own; the columns say which one a delivery gets, and the check refuses a row no flag stands for. The sale to an NPC refuses 10 and 21 by the official body, and all nine items by their `Kind` 255 as well. Using the piece asks for no flag: the Quiver keeps the arrows from the bag as before.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_product_item_pkey` | `(cash_shop_product_id, item_id)` | N-6 |
| Foreign key | `cash_shop_product_item_cash_shop_product_id_fkey` | → `content.cash_shop_product` `ON DELETE RESTRICT` | |
| Checked reference (no key) | none on the item number | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when the migration seeds these rows; the import report counts the reference |
| Check | `cash_shop_product_item_item_count_check` | `item_count > 0` | |
| Check | `cash_shop_product_item_use_count_check` | `use_count > 0` | |
| Check | `cash_shop_product_item_duration_hours_check` | `duration_hours > 0` | no limit is NULL |
| Check | `cash_shop_product_item_bound_hours_check` | `bound_hours >= 0` | not bound is 0 |
| Check | `cash_shop_product_item_limits_check` | `(is_sellable OR (NOT is_tradable AND bound_hours = 0)) AND (is_bankable OR NOT is_sellable)` | only what a flag of the client can say |
| Check | `cash_shop_product_item_row_status_check`, `cash_shop_product_item_row_basis_check` | the three words; not blank | no value without a source (R-PROTO-10) |

That nothing guessed is on sale but the rows of K200 spans two tables, so a test checks it, not the database.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Hours, not days | the client counts timed items in hours (bags, pets, mounts: `item.duration` 720), and the product's "30 days" is 720 for every item | item.md |
| 2 | Wings have `item.duration` 4200 and mattas 7200; the shop's 30 days win | the shop's text is the promise | — |
| 3 | "Repair Hammer 10x" of the premiums is 10 uses, not 10 packs | the same list counts potions by uses ("1000x", one pack); the shop sells a pack of 20 uses for 94 Rise Cash | reading, observed |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | The uses of the 17 scroll products: K200 set them, `guessed` | nothing; correct them after an official purchase | one look at a bought pack |
| 2 | Kitty (Siamese) and Rhino Armor (Male) (Defense): decided by K200, `guessed` | nothing | an official purchase |
| 3 | **Answered (K257 (1)):** the Quiver of Eternity lasts 30 days from its delivery: the user bought one in the official shop, and the recording of 2026-12-22 shows its end 720 hours after the delivery (migration content 0106) | – | – |
| 4 | Do the Defense wings give battle points on the official server? Ours give what the client's data has | nothing here (item bonuses) | observation |
| 5 | Can an item hold more uses than `item.duration` on the wire and in the client's window? The shop sells such packs | delivery | the web shop's task |
| 6 | **Answered (K255 (1)):** nine products that are never traded, section 2f. The other 257 products with such a text last 30 days, and a timed item is refused in a trade | – | – |

## 6. Verification

As [`cash_shop_product.md`](cash_shop_product.md) section 6.
