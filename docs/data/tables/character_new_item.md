# `content.character_new_item` — start items of a new character per nation and class (start template, K98 O-2)

One row per item a new character of a nation and class is given, with the container and slot it lands in. Character creation reads the rows of the request's nation and class and creates one `game.item_instance` + `game.inventory_slot` per row inside the K68 creation transaction. Companion of `content.character_new_value`. Mapping: `docs/data/mapping/character_new_item.toml`; migration `migrations/content/0013_character_new.sql`.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 1 Task 20 (K98 O-2, K101) |
| Table status | guessed (server-owned; every column is `server: new` or HDKO-inspired) |
| Approval | 2026-12-08, K101 (`docs/data/tables/_approvals.md`) |
| Extractor | none (not imported) |
| Rows | 20, seeded by migration `0179_character_new_gift.sql` (K284, guessed): the class weapons of section 7 for both nations; an operator's own rows stay |

## 1. Sources

### 1a. Base sources (Rise)

No Rise source names start items: of the four captured level-1 characters one wears nothing and the others wear only event or costume items (`class_start.md` open question 2, `character-values.md` §3c). Rise defines the **targets** only:

| Source | Location | What it gives | Status |
|---|---|---|---|
| Approved table | `game.item_instance` (`item_instance.md`): `item_id`, `amount`, `duration`, `expires_at`, `item_flag` | what an item instance holds; the start item fills these | verified |
| Approved table | `game.inventory_slot` (`inventory_slot.md`): `container` (ELogTimingProcessSourceType 2 Inventory, 3 Equipment, 4 Bag, 5 Bank), `slot_number` (below 32, 40, 100, 160) | where the item lands; the slot ranges of the client | verified |
| Imported table | `content.item` (`item.md`): `item_id`, `duration` (maximum), `countable` (0 single, 1 stackable, 2 currency pseudo item) | item existence, full duration, stackability | verified |
| Enum | `catalog/enums/rise/item.toml`: `ItemFlag`; `catalog/enums/rise/system.toml`: `ELogTimingProcessSourceType` | flag and container values | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `create_new_char_set` (`docs/sql/catalog.md` "create_new_character_sets": `class_type`, `slot_id`, `item_id`, `item_duration`, `item_count`, `item_flag`, `item_expire_time`; applied in `core/db/odbc/OdbcRepository_Char.cpp:2151-2190` inside the creation transaction) | per-class item rows with slot, item, durability, count, flag, expiry | HDKO keys by class family only and has one flat inventory blob (`slot_id` 0-based over all of it); Rise has containers (inventory, equipment, bag), so the slot is `(container, slot_number)`. HDKO skips a bad row silently; here the loader refuses it (decision 4). HDKO's surrogate `id` is not taken: the natural key is unique | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `nation` | — | integer | part of the primary key: nation of the new character | — | Nation | no | guessed | server: new; as `content.character_new_value` |
| `character_class` | — | integer | part of the primary key: class as the client sends it (0–3) | — | CharacterClass | no | guessed | server: new; as `content.character_new_value` |
| `container` | — | smallint | part of the primary key: where the item lands: 2 Inventory, 3 Equipment, 4 Bag | — | ELogTimingProcessSourceType | no | guessed | server: new; same type as `game.inventory_slot.container`; 5 Bank excluded (decision 3) |
| `slot_number` | — | integer | part of the primary key: index inside the container, from 0 | — | — | no | guessed | HDKO: `slot_id`; same type and range as `game.inventory_slot.slot_number` |
| `item_id` | — | integer | the item, `content.item.item_id` | — | — | no | guessed | HDKO: `item_id` |
| `amount` | — | integer | stack count; 1 for a single item | — | — | no | guessed | HDKO: `item_count`; same type as `game.item_instance.amount` |
| `duration` | — | integer | durability, uses or hours left, as `game.item_instance.duration`; NULL = the item's full `content.item.duration` | unresolved | — | yes | guessed | HDKO: `item_duration`; the unit depends on the item kind, as in the target (`item_instance.md`) |
| `item_flag` | — | smallint | binding, trade and seal state of the given item, as `game.item_instance.item_flag`; 0 = none | — | ItemFlag | no | guessed | HDKO: `item_flag`; default 0 |
| `expiration_hours` | — | integer | lifetime of the given item from the moment of creation; NULL = never expires | hours | — | yes | guessed | HDKO: `item_expire_time`; `game.item_instance.expires_at` = creation time + hours |

### 2a. Guessed columns

All nine: the table is server-owned and has no Rise counterpart. The rows are the operator's choice; the default (no row) is the user's decision (K98 O-2).

### 2b. Source columns not imported

Not an imported table. HDKO `id` (surrogate) not taken (decision 1). Rune sockets (`game.item_instance.rune1_*` … `rune4_*`) and `remaining_rental_time` are not template columns: a start item gets them as every newly made item does (decision 5).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_new_item_pkey` | `(nation, character_class, container, slot_number)` | one item per slot, as in `game.inventory_slot` |
| Check | `character_new_item_slot_number_check` | `slot_number >= 0` | an index |
| Check | `character_new_item_amount_check` | `amount >= 1` | an empty slot has no row |
| Check | `character_new_item_duration_check` | `duration IS NULL OR duration >= 0` | a remaining amount |
| Check | `character_new_item_expiration_hours_check` | `expiration_hours IS NULL OR expiration_hours > 0` | 0 would create an item that is already gone |

No foreign key to `content.item`: a server-owned table never ties the import (K52, K69). No CHECK on the enum columns (N-19); the container and slot range CHECK of `game.inventory_slot` (K58) is reproduced by the loader instead. The content loader checks at server start and refuses to start on a failure:

- `container` is 2, 3 or 4, and `slot_number` is below the container's size (32, 40, 100: the `inventory_slot_slot_number_check` limits). The client trusts the slots the server sends and uses `SlotNumber` as a raw array index, so a slot outside the container is a client bounds risk and is refused even for equipment rows (peer RE `.superpowers/sdd/phase-1/peer-re-items.md` section (c), outside git). Equipment 0..=39 is **verified** (`EquipmentArray`, 40 entries = `EquipmentType` 0–39). The backpack and bag sizes are **guessed**: the client has no fixed backpack constant (pages of a runtime `SlotCount`, KO lineage 4 × 28 = 112), and bags grow at runtime; the limits of the approved `game.inventory_slot` check are used (K58; `docs/phase-1/guessed-values.md`);
- `item_id` exists in `content.item`; `amount = 1` when its `countable` is 0; no currency pseudo item (`countable` 2: gold is `character_new_value.gold`);
- `duration`, when set, is at most the item's `content.item.duration`;
- `item_flag` is a value of `ItemFlag`, and not 2 DUPLICATE, 18 WAITINGPROCESS or 19 NOSAVEITEM (states with persistence rules, `item_instance.md` §4).

Equipment rows (container 3) are **accepted unchecked** (K101): whether an item fits the equipment slot it is put in (kind, class, level) is checked when the equipment rules exist. Those rules (which item fits which slot, class and level) are being reverse engineered from the client Blueprints and inventory code by the peer; HDKO's equip checks are inspiration only. The slot range check above stays. A row of a pair that is not creatable is never read and is **not checked** (since K284): the seed names items of the import, and before the first import no pair is creatable (`content.class_start` and `content.item` are imported together), so a migrated database without an import still loads.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Natural key `(nation, character_class, container, slot_number)`, no surrogate key | naming standard section 3: a surrogate key exists only in `game` tables; the slot is unique by itself | naming standard |
| 2 | The slot is `(container, slot_number)` like `game.inventory_slot`, not one flat index as HDKO | Rise has separate containers | `inventory_slot.md` |
| 3 | The bank (container 5) is not a start container | the bank is account-wide (K57); its start money is `character_new_value.bank_money`, granted on the first character only (K101) | K57, K101 |
| 4 | A bad row stops the server at load; HDKO skips it silently | fail loud; never a character with silently missing items | R-PROTO-10 spirit |
| 5 | Each row becomes a new item instance with a fresh CSPRNG serial (K58) and `is_test_shop_item` false; rune state and rental time as for every newly made item | one rule for making items | K58, K59 |
| 6 | Duration and expiry may be given; NULL means "the item's normal value" | the operator names only what differs | HDKO `item_duration`, `item_expire_time` |

## 5. Open questions

none. Resolved by the approval (K101): equipment rows are accepted unchecked until the equipment rules exist (section 3).

## 6. Verification

- **Seed:** after the migrations the table holds exactly the 20 rows of section 7 (db test `the_seed_is_the_k284_gift_of_every_nation_and_class`).
- **K284:** with the real content every creatable race gets exactly its class's items in the inventory, single items with their full durability, no flag, no expiry, a serial each; two loads of the stored character show the same items (db test `every_new_character_gets_the_k284_gift_once_as_valid_items`). A row of a pair that is not creatable is not checked, the same row of a creatable pair is (`an_item_row_of_a_pair_that_cannot_be_created_is_not_checked`).
- **Loader:** one test per loader check, with a vacuum guard (R-TEST-3).
- **Creation:** a character created for a pair with rows gets exactly those items in those slots, each with a distinct non-zero serial; a pair without rows gets none (in-memory repository; db test of the K68 transaction).
- **Constraints:** a positive and a negative test per CHECK.

## 7. K284 rows (the gift of a new character)

K284 (user, 2026-12-23): every new character gets once, at its creation, weapons only (no armour), the lowest of its class. Status **guessed**: the official game gives a gift, but no recording of a new character shows the official set; the rows stay guessed until one does. Migration `migrations/content/0179_character_new_gift.sql`, the same rows for nation 1 (Karus) and 2 (El Morad); container 2 (Inventory: K284 says "given", not "worn"), `amount` 1, `duration` NULL (the item's full durability), `item_flag` 0, `expiration_hours` NULL.

Choice: from the item data of client 17.0.0 (`data/builds/2026-12-17`, `dump_ram_ITEMEXT_*.jsonl`; every row also exists in build 2026-12-04), per weapon kind the "(+1)" row of the common (`ItemClass` 1) family with the lowest stat requirement, leaving out one-off quest, event and test items. Weapons have no level requirement (`ReqLevel` 0 on every candidate): the requirement that orders them is the stat one. The "(+0)" numbers (`…0000`) are only `ITEMBASE` rows, not items. Every chosen row has `Race` 0 and `Class` 0 or the class's `ClassType`.

| Class (request) | Slot | `item_id` | Name | Kind (`EItemClass`) | Class | Req. level | Requirement | Level-1 stat (`class_start.md`) | Reason |
|---|---|---|---|---|---|---|---|---|---|
| 0 Warrior | 0 | 120110041 | Training Sword (+1) | 21 sword | 0 | 0 | STR 56 | STR 70 | lowest STR of the swords (Knight Sword 64, Icebrand 72) |
| 0 Warrior | 1 | 170110501 | Small Shield (+1) | 60 shield | 0 | 0 | STR 56 | STR 70 | lowest STR of the shields (Wooden Shield 58, Training Shield 60) |
| 1 Rogue | 0 | 160100041 | Training Bow (+1) | 70 bow | 2 | 0 | DEX 56 | DEX 70 | lowest DEX of the bows (Hunter Bow 65, Shortbow 68); crossbows start at 78 |
| 1 Rogue | 1, 2 | 110010041 | Basic Knife (+1) | 11 dagger | 2 | 0 | DEX 56 | DEX 70 | lowest DEX of the daggers (Sting 64); two of them (K284) |
| 2 Mage | 0 | 180310041 | Wooden Rod (+1) | 110 staff | 3 | 0 | INT 64, CHA 64 | INT 75, CHA 75 | lightning: `LightningDamage` 5, no fire or ice damage |
| 2 Mage | 1 | 180310501 | Wooden Rod (+1) | 110 staff | 3 | 0 | INT 64, CHA 64 | INT 75, CHA 75 | fire: `FireDamage` 5 |
| 2 Mage | 2 | 180310511 | Wooden Rod (+1) | 110 staff | 3 | 0 | INT 64, CHA 64 | INT 75, CHA 75 | ice: `IceDamage` 5 |
| 3 Priest | 0 | 140450041 | Cyclops Mace (+1) | 181 priest mace (`ITEM_CLASS_MACE2`) | 4 | 0 | INT 60 | INT 75 | the priest-only maces: lowest damage and price (14, 2,520); Frozen Circle asks less (INT 50) but is a stronger ice weapon (30 damage, ice 26, 28,800), not a beginner's one. The class-0 kind-41 maces (Hardwood Hammer STR 54) are warrior clubs |
| 3 Priest | 1 | 170110501 | Small Shield (+1) | 60 shield | 0 | 0 | STR 56 | STR 50 + 10 free points | the lowest shield; a level-1 priest must put 6 of its 10 free points into STR to wear it (no shield asks less) |

A staff's element is its elemental damage column: each staff family has three "(+1)" rows that differ only in which of `LightningDamage` (suffix 041), `FireDamage` (501) and `IceDamage` (511) is non-zero. Wooden Rod is the staff with the lowest requirement (INT 64 / CHA 64; Branch 68, Scepter 72).
