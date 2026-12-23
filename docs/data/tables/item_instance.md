# `game.item_instance` — one row per existing item or stack

Mapping: `docs/data/mapping/item_instance.toml`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14b |
| Table status | observed (times, flag) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | none at start; written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `InventorySlotInfo`, `ItemRuinSlot`, `RuinSlotDetails` | all members that belong to an item | verified |
| pcap | TCP 0x31 (46 own items) and 0x03 (334 worn items of others) | values, time format, flags | observed |
| Wire layouts | TCP 0x31, 0x03, 0x29: the 104-byte struct as it lies in memory; TCP 0x30: packed, other order, rune value as one byte | both layouts carry the same members | verified |
| Enum | `ItemFlag`, `ERuinType`, `ERuinLimitedSlotType`, `ERuinFlagType` | discrete values | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `user_items.item_serial`, `ItemSerialAllocator` | serials are made by the server, 0 means no serial | HDKO builds them from the date and a 16-bit counter that wraps; here random numbers from a CSPRNG (K58) | no value taken |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `item_serial` | `SerialNum` | bigint | identity of the item: a random number 1 .. 2^63 - 1 drawn by the server from a CSPRNG (K58), never 0. Sent as SerialNum, except that plain stacks are sent as 0 (section 4) | — | — | no | verified |  |
| `item_id` | `ItemNum` | integer | concrete item, content.item | — | — | no | verified |  |
| `amount` | `Amount` | integer | stack count, 1 for single items | — | — | no | verified |  |
| `duration` | `Duration` | integer | what is left of item.duration: durability, uses or hours, depending on the item; 0 on stacks except 2 observed records | unresolved | — | no | verified |  |
| `remaining_rental_time` | `RemainingRentalTime` | integer | the end of the binding of a bound web shop piece in Unix seconds (UTC; the wire carries the server's local time, `docs/phase-4/wire-times.md`), 0 = none (section 7; official pieces: 7 days after the delivery); 0 on all ordinary items | s | — | no | observed | 0 in 375 of 380 observed records; the 5 others are consecutive integers on different items (1960290418, 419, 420 on two potion packs and an experience boost; 2102221188, 189 on an earring and a pendant) with flags 5 BOUND and 12 SOULBOUND, never 1 RENTED; neither a duration nor a plausible time |
| `expires_at` | `ExpirationTime` | timestamptz | time the item disappears; NULL = never, sent as 0, otherwise as unix seconds | — | — | yes | observed | 67 observed values are unix seconds shortly after the capture; the client computes now + duration x 3600 for bags (function 0x1457B5600) |
| `item_flag` | `bFlag` | smallint | binding, trade, seal and rental state in one value; 100 and above = the same state, sealed; values 2, 18 and 19 have persistence rules (section 4) | — | ItemFlag | no | observed | 12 distinct values in 380 observed records, all members of ItemFlag; the SDK member is a plain byte |
| `is_test_shop_item` | — | boolean | true when the open test shop (selling list 1000) gave the item; NPC selling, trade, player market, mail and auction are refused for it and each attempt is recorded (R-SEC-3); default false; COMMENT server: new | — | — | no | guessed | server rule of group 14e (K59; npc_shop_item.md 2d.5 on branch phase-0/task-14e); no Rise counterpart |
| `is_rune1_slot_empty` | `Ruin.Slot1.isSlotEmpty` | boolean | socket 1: flag as sent; true in every observed open socket, with or without a rune (open question) | — | — | no | verified |  |
| `is_rune1_slot_open` | `Ruin.Slot1.isSlotOpen` | boolean | socket 1 is open | — | — | no | verified |  |
| `rune1_type` | `Ruin.Slot1.SlotType` | smallint | 0 = locked, 1 = open without rune, 2 and above = bonus type | — | ERuinType | no | verified |  |
| `rune1_value` | `Ruin.Slot1.SlotValue` | integer | bonus amount; 0x30 sends only the low byte | — | — | no | verified |  |
| `rune1_limited_slot` | `Ruin.Slot1.LimitedSlot` | smallint | equipment position the rune is limited to; 0 = none | — | ERuinLimitedSlotType | no | verified |  |
| `rune1_flag` | `Ruin.Slot1.RuinFlag` | smallint | 0 none, 1 with end time, 2 reforgable | — | ERuinFlagType | no | verified |  |
| `rune1_expires_at` | `Ruin.Slot1.RuinExpirationTime` | timestamptz | end of the rune bonus; NULL = never, sent as 0 | — | — | yes | guessed | no value other than 0 observed; unix seconds assumed as for ExpirationTime |
| `is_rune2_slot_empty` | `Ruin.Slot2.isSlotEmpty` | boolean | socket 2: flag as sent; true in every observed open socket, with or without a rune (open question) | — | — | no | verified |  |
| `is_rune2_slot_open` | `Ruin.Slot2.isSlotOpen` | boolean | socket 2 is open | — | — | no | verified |  |
| `rune2_type` | `Ruin.Slot2.SlotType` | smallint | 0 = locked, 1 = open without rune, 2 and above = bonus type | — | ERuinType | no | verified |  |
| `rune2_value` | `Ruin.Slot2.SlotValue` | integer | bonus amount; 0x30 sends only the low byte | — | — | no | verified |  |
| `rune2_limited_slot` | `Ruin.Slot2.LimitedSlot` | smallint | equipment position the rune is limited to; 0 = none | — | ERuinLimitedSlotType | no | verified |  |
| `rune2_flag` | `Ruin.Slot2.RuinFlag` | smallint | 0 none, 1 with end time, 2 reforgable | — | ERuinFlagType | no | verified |  |
| `rune2_expires_at` | `Ruin.Slot2.RuinExpirationTime` | timestamptz | end of the rune bonus; NULL = never, sent as 0 | — | — | yes | guessed | no value other than 0 observed; unix seconds assumed as for ExpirationTime |
| `is_rune3_slot_empty` | `Ruin.Slot3.isSlotEmpty` | boolean | socket 3: flag as sent; true in every observed open socket, with or without a rune (open question) | — | — | no | verified |  |
| `is_rune3_slot_open` | `Ruin.Slot3.isSlotOpen` | boolean | socket 3 is open | — | — | no | verified |  |
| `rune3_type` | `Ruin.Slot3.SlotType` | smallint | 0 = locked, 1 = open without rune, 2 and above = bonus type | — | ERuinType | no | verified |  |
| `rune3_value` | `Ruin.Slot3.SlotValue` | integer | bonus amount; 0x30 sends only the low byte | — | — | no | verified |  |
| `rune3_limited_slot` | `Ruin.Slot3.LimitedSlot` | smallint | equipment position the rune is limited to; 0 = none | — | ERuinLimitedSlotType | no | verified |  |
| `rune3_flag` | `Ruin.Slot3.RuinFlag` | smallint | 0 none, 1 with end time, 2 reforgable | — | ERuinFlagType | no | verified |  |
| `rune3_expires_at` | `Ruin.Slot3.RuinExpirationTime` | timestamptz | end of the rune bonus; NULL = never, sent as 0 | — | — | yes | guessed | no value other than 0 observed; unix seconds assumed as for ExpirationTime |
| `is_rune4_slot_empty` | `Ruin.Slot4.isSlotEmpty` | boolean | socket 4: flag as sent; true in every observed open socket, with or without a rune (open question) | — | — | no | verified |  |
| `is_rune4_slot_open` | `Ruin.Slot4.isSlotOpen` | boolean | socket 4 is open | — | — | no | verified |  |
| `rune4_type` | `Ruin.Slot4.SlotType` | smallint | 0 = locked, 1 = open without rune, 2 and above = bonus type | — | ERuinType | no | verified |  |
| `rune4_value` | `Ruin.Slot4.SlotValue` | integer | bonus amount; 0x30 sends only the low byte | — | — | no | verified |  |
| `rune4_limited_slot` | `Ruin.Slot4.LimitedSlot` | smallint | equipment position the rune is limited to; 0 = none | — | ERuinLimitedSlotType | no | verified |  |
| `rune4_flag` | `Ruin.Slot4.RuinFlag` | smallint | 0 none, 1 with end time, 2 reforgable | — | ERuinFlagType | no | verified |  |
| `rune4_expires_at` | `Ruin.Slot4.RuinExpirationTime` | timestamptz | end of the rune bonus; NULL = never, sent as 0 | — | — | yes | guessed | no value other than 0 observed; unix seconds assumed as for ExpirationTime |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `is_test_shop_item` | guessed | server rule of 14e (K59), no Rise counterpart |
| `remaining_rental_time` | observed | 5 + 4 non-zero values; an end time (question 3) |
| `expires_at` | observed | 67 values |
| `item_flag` | observed | 12 distinct values in 380 records |
| `rune1_expires_at … rune4_expires_at` | observed | 1 value |

### 2b. Source columns not imported

| Source member | Reason |
|---|---|
| `SlotNumber` | in `game.inventory_slot` |
| padding bytes | never read by the client (`tcp-field-matrix`) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_instance_pkey` | `(item_serial)`, plain `bigint`, no default, no identity, no sequence | a serial exists at most once; the server draws it (rule below) |
| Check | `item_instance_item_serial_check` | `item_serial > 0` | 0 means "no serial" on the wire; negative values are never drawn |
| Foreign key | `item_instance_item_id_fkey` | `(item_id)` → `content.item(item_id)` `ON DELETE RESTRICT` | an item in use blocks the deletion of its content row by a re-import |
| Foreign key | `item_instance_item_serial_fkey` | `(item_serial)` → `game.inventory_slot(item_serial)` `DEFERRABLE INITIALLY DEFERRED` | at commit every item has a place |
| Check | `item_instance_amount_check` | `amount > 0` | an empty stack is deleted, not kept |
| Check | `item_instance_duration_check` | `duration >= 0` | durability cannot be negative |
| Index | `item_instance_item_id_idx` | `(item_id)` | foreign key column (N-28) |
| Index | `item_instance_expires_at_idx` | `(expires_at) WHERE expires_at IS NOT NULL` | the expiry sweep for offline owners |

Defaults: `duration` 0, `remaining_rental_time` 0, `item_flag` 0, `is_test_shop_item` false, every rune column 0, false or NULL. The foreign key to `inventory_slot` is added after both tables exist.

**Serial rule (user decision K58: random-looking 64-bit serials):**

- **Wire type and range.** `SerialNum` is `int64_t` in the SDK and `i64` in TCP 0x31, 0x03, 0x29 and 0x30, so it is signed. The server draws serials in **1 .. 2^63 - 1**: never 0 (0 = no serial), never negative, and every value fits `bigint`. The 364 non-zero serials observed from the official server are all positive and below 2^62.
- **Source.** The item repository draws 63 random bits from the operating system's CSPRNG (in Rust `getrandom`, behind the injected RNG provider, R-ARCH-8) and rejects 0. There is no sequence, no identity and no counter, so no state needs restoring after a restart or a backup restore.
- **Uniqueness.** It is enforced by the primary key. Creating an item is a transaction that is applied after its commit (spec §11.4), so the client never sees a serial before it is final.
  - If the insert of a new item fails on `item_instance_pkey`, the database refuses the whole transaction (`SerialTaken`); the instance draws a new serial and runs the exchange **once more** (Phase 3 Task 15).
  - Every collision is logged at `warn` with the taken serial: at 2^63 values a collision is practically impossible, so one points to a broken random source.
  - A second collision refuses the action. A new stack made by a split (a Rearrange, applied in memory before its write) is not drawn again: the refusal disconnects the player, who loads the stored state next.
  - An item inserted again with its own serial (a ground item picked up, section 4) is never drawn again: a taken serial is a dupe attempt, refused and logged at `error`.
- **Never reused after deletion.** The design relies on the size of the space, not on a record of deleted serials. Even after 10^10 items have ever existed, the chance that a new serial equals any old one is about 10^10 / 2^63 ≈ 10^-9. A reused serial could only matter if a stale write still names it, and every write is conditional on the expected owner and slot (rules below). A table of deleted serials would grow with every consumed potion stack for no measurable gain.
- **Duplicate detection.** Within the database the primary key makes a second copy impossible. The server still checks two in-memory cases:
  - When a character is loaded, and whenever items enter an instance (handover, trade, bank), every serial goes into the instance registry (`ro_game::item::registry`, Phase 4 Task 9). A serial seen twice is a dupe signal.
  - The first holder keeps its item. A second holder is refused and a violation is recorded (R-SEC-3): the character does not enter, the item is not received, and a player for whom the database committed it is disconnected and loads what is stored. (Until Phase 4 Task 9 this line proposed to mark every further copy with `item_flag` 2; the server marks none.)
  - Plain stacks are part of it: the client gets serial 0 for them, but the server and the database know their serials.

## 4. Decisions

**What prevents duplication (database).** Rule, and where it is enforced:

| Rule | Enforced by |
|---|---|
| A serial exists once | primary key of this table |
| An item is in at most one place | primary key of `inventory_slot` is the serial |
| An item is in at least one place | deferred foreign key to `inventory_slot`, checked at commit |
| A place holds at most one item | unique keys of `inventory_slot` |
| A place without an item does not exist | foreign key of `inventory_slot` |
| A bank item belongs to an account, all others to a character | check in `inventory_slot` |
| The slot exists | check in `inventory_slot` |
| Single items have amount 1, stacks stay below the maximum | server: depends on `content.item`; not possible as a plain constraint |
| Splitting and merging keeps the total | server, in one transaction |
| Lock first, apply after commit; write order per character | server (R-ARCH-7) |

The constraints were tried in PostgreSQL 19 with temporary tables. Create, swap, move to the bank and delete work. Refused as intended: no place at commit, a second place, an occupied slot, a wrong owner, a slot out of range, an unknown container, amount 0, an unknown item and the deletion of a used content row.

**What prevents duplication (server, Phase 4 rules).** The constraints only catch impossible states. These rules are part of the design and bind the item repository:

| Rule | Why |
|---|---|
| Every move, trade, bank or bag write is conditional: `UPDATE … WHERE item_serial = $1 AND character_id/account_id, container, slot_number = expected values`; 0 rows changed = conflict, the transaction rolls back and the instance reloads the item | a stale write-behind snapshot must never move an item back after a trade or a handover |
| Stack amounts are written relative to the read value (`amount = amount - $n` with `amount > 0` checked) or conditional on the expected amount, never as an absolute value from a stale state | two writers of one stack cannot add up to more than existed |
| Item and money changes of one action are one transaction: NPC buy and sell, trade with gold, bank gold, repair, upgrade cost | an item without its payment, or a payment without the item, is a dupe or a loss |
| `given_item_flag`/`item_flag` 2 ITEM_FLAG_DUPLICATE: the server never sets it; a row that carries it is loaded as it is and logged (meaning from the name only, guessed) | official data may contain marked duplicates |
| Flag 18 ITEM_FLAG_WAITINGPROCESS is never written to the database; the lock it shows lives in memory only (R-ARCH-7). A stored 18 therefore means a bug or a manual edit. User decision K59: at character load the server clears it (back to 0, written in the load transaction) and the character enters at once. The event is logged at `warn` with character_id, item_serial and item_id only (no account name, no secrets) | a crash must not leave an item locked forever |
| Flag 19 ITEM_FLAG_NOSAVEITEM: such an item exists in memory only; no `item_instance` or `inventory_slot` row is written | that is what the flag says; event and preview items vanish at logout |
| A character is deleted only after its slots and instances are deleted in the same transaction (or it stays as a soft-deleted row, group 14a); `ON DELETE RESTRICT` turns a forgotten item into an error, never a silent loss | no item without an owner |
| An item dropped on the ground leaves the database in the transaction that removes it from the inventory; it lives in instance memory with its serial; picking it up inserts the rows again with the same serial. A crash loses ground items (guessed: as in KO) | the deferred foreign key forbids an item without a place |
| Items with `is_test_shop_item` (given by the open test shop, list 1000) can be received as usual, but NPC selling, trade, player market, mail and auction refuse them and record each attempt; they also carry `item_flag` 10 NOT_TRADEMERCHANT for the client display. Rule owner: group 14e, `npc_shop_item.md` 2d.5 (K59) | test items must not reach the economy |
| An expiry sweep deletes items whose `expires_at` has passed. Built for everything a character holds (K191, Phase 4 Task 7b, `ro_game::item::expiry`): from memory once per second (K171), through one logged transaction, then the client update; an offline owner's items go after the next entry. The bank follows in Task 8 | expired items must not come back at the next login |

**Pseudo items are never stored (Phase 3 Task 15).** The 12 `content.item` rows with `countable` = 2 (Coin 900000000, EXP, Battle Point, Battle Point (Right), Action Point, Skinning EXP, two Kill Count rows, Level Up, Health, Mana, Health and Mana) name a value of the character in reward, requirement and drop lists; they are not items a slot holds. Evidence: every one has weight 0 and `BuyPrice` 1; `awake_level_required_item` asks for 50,000,000 of Coin, far above the stack maximum 9999; the client's drop list shows Coin as the gold of a drop. The item transaction core refuses to create an instance of such a row; Coin is received as gold. That the official server never places one in a slot is inferred, not observed (register row in `docs/phase-3/guessed-values.md`). The client's stacking gate (`Countable != 0`) is unaffected.

**Every item and every stack has a serial in the database.** On the wire Rise sends `SerialNum` 0 for plain stacks. In 379 of 380 observed records it is 0 exactly when the item is stackable and `item_flag` is 0. The exception is a "Broken Sword (+1)" with flag 16 and serial 0. The packet writer applies this rule; its status is `observed`.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The four rune sockets are columns, not a table | the struct has exactly four; an item stays one row that is written in one statement | SDK `ItemRuinSlot` |
| 2 | `RemainingRentalTime` stays an integer as sent (`remaining_rental_time`) | its 5 non-zero observed values are consecutive integers on bound items, not times and not durations (open question 3) | pcap |
| 3 | 0 ↔ NULL for `expires_at` and the rune expiry times, conversion in the repository | 0 means "no end" in the struct | N-12 |
| 4 | `Ruin` → `rune` | the SDK uses both spellings for the same thing (`ERuinType`, `RuneTypeInfoDT`) | N-23 |
| 5 | No name of the maker, creation time or origin | not in the struct; logs are a later phase | design contract |
| 6 | Serials are random 63-bit numbers from a CSPRNG | user decision K58: they cannot be guessed or counted, which hardens against duplication tricks; the official numbers look random as well | K58 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `isSlotEmpty` is true in all 81 observed open sockets, 77 of them with a rune. Is the name misleading, or is the value meaningless? | rune sockets (Phase 4) | observation of a fresh socket; until then the value is written as observed |
| 2 | When does Rise give a stackable item a serial (item 508150102, flag 10, two records) or a single item none? | stacking (Phase 4) | observation |
| 3 | **Answered in part (official recording of 2026-12-22):** `RemainingRentalTime` is an **end time** in Unix seconds, not a rest: four bound pieces (flag 5) of a shop delivery carry exactly their delivery second + 7 days (in the server's local clock, `docs/phase-4/wire-times.md`), which explains the consecutive numbers. By K249 the piece is free from then on; what the official server does is open | section 7 | a bound shop piece looked at after its 7 days |
| 4 | Does ItemFlag 10 NOT_TRADEMERCHANT make the client show test shop items as not tradeable? Taken from the enum name only (guessed) | display of test shop items | observation in the client |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one positive and one negative test for every rule of section 4 that a constraint enforces.
- **Round trip (Phase 4, needs the encoder):** the 46 items of the captured 0x31 packet can be stored and written back.

## 7. The binding of web shop pieces and its end (K249, built)

**What the client does with the value:** the tooltip prints it as a date ("Expires on ..."); wearing a flag 12 or 13 item asks no "will be bound" question while it is above 0 (`docs/phase-4/RE-queue.md`); the sell check refuses a flag 12 item with a value above 0 (`docs/phase-3/formulas-progression-loot.md` 6.2), and flag 5 always. No reader compares it with a clock, so in the client it is a display and a mark, not a timer.

**The rule.** `content.cash_shop_product_item.bound_hours` says how long a delivered piece stays bound; 0 = not bound. A piece with hours is delivered with `item_flag` 5 (BOUND) and `remaining_rental_time` = the delivery's second + the hours, in real UTC seconds; only the record adds the 3 hours of the server's local time (`docs/phase-4/wire-times.md`). From that second on the piece is **free**: flag 0, no end; a protected one (105) becomes 100. It is never deleted for it.

| Point | How |
|---|---|
| Who frees it | the server in memory (`ro_game::item::bound`), so every check of a flag and every record sees the free piece; at the entry before the first list. The inventory remembers its earliest end, so the look is one comparison a second and walks the items only when an end has come |
| The row | is not written: it keeps the flag 5 and the end. **Every other reader of the table must judge the end** (`bound::has_ended`): Phase 6's market and mail, any tool |
| A protection of a freed piece | `SetFlag` from 0 also meets a row with 5 and an end (from 100 one with 105, from 6 one with 10, from 106 one with 110), and clears the end |
| A slot a pending exchange holds | is freed after the exchange |
| The client | gets no record at that moment (guessed); it sees the open flag with the piece's next record or at the next login |

**A piece that is never traded** (`is_tradable` false, K252 (1)) starts with flag 10 (NOT_TRADEMERCHANT) instead of 5 and has flag 6 (NOT_TRADE) after its end (110 and 106 when protected). Flag 6 is refused in every trade; a stall (Phase 6) must take it and refuse 7, 10, 16, 21 and 22 beside 5.

**A piece that is never sold** (K255 (1)) has flag 10 for good, or 21 (NOT_TRADEMERCHANTBANK) when the bank refuses it as well; `remaining_rental_time` stays 0, so no end ever opens it.

**Where a bound piece is refused** (flag 5): the trade (`trade::offer::may_not_be_traded`), the sale to an NPC (`shop::sell`), the upgrade (`upgrade`), the combine (its end above 0; `item::service::combine`). The player market and the mail are not built yet: they must ask the same. The account's bank takes it (K195 (1)), so another character of the same account may take it out. A dismantling takes it, as the official body does (its list has no flag 5).

**What happens to the value:** a gift's hours start at the recipient's delivery, not at the purchase. Two pieces with different ends do not share a stack (`ItemInstance::stacks_with`); freed pieces stack with plain ones.
