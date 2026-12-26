# Anti-dupe proof (Phase 3 Task 33)

Every rule of spec §11.4 ("Anti-dupe") and of `docs/data/tables/item_instance.md` §4 ("What
prevents duplication"), and the test that proves it. The proof suite of this task is
`crates/ro-game/tests/anti_dupe.rs` (quick) with its simulation `anti_dupe/sim.rs`, and
`crates/ro-game/tests/anti_dupe_db.rs` (db). The owning tasks' own tests are named next to it where
they prove a rule more narrowly; this suite is the cross-system proof.

Decisions this map relies on: K58 (random 63-bit serials), K59 (flag 18 cleared at load), K133
(economy log), K145 (a refused write-behind change or an unknown commit outcome disconnects; no
retry, no reload, no timeout of a pending Exchange), D-1 (commit classes), D-2 (ground items), D-8
(the economy log row in the change's transaction), K171 (1), K173 (1) and K176 (durability wear
and every used item kept in memory and written with the saves; section 7).

## 1. The suite

### 1.1 `AntiDupeSim` (`ro-game::anti_dupe`, quick)

- **What runs.** One or two hand-ticked channels of Dorion (players without a connection), the
  in-memory database `ro_db::MemCharacterRepo`, and a persistence stub that plays the writer: one
  FIFO per character (the writer's order), the commits into the in-memory database, the answers.
- **Faults**, one per item transaction job: `Refuse` (the repository's `TxnFault::Refuse`: refused
  before the commit, nothing written), `Delay { ticks }` (the commit comes late; the character's
  later jobs wait behind it), `CrashBeforeReply` (the repository's `TxnFault::LoseAnswer`: the
  transaction commits and its answer is lost; the writer answers `OutcomeUnknown`, or ends without
  an answer, `Lost`), `Reorder` (the answer arrives one tick late, after the answers of later jobs;
  the instance reads a player's answers oldest first, so for it this is a one-tick delay of that
  answer and of the player's later ones). The stub writes a character save in its character's
  order, behind the item transactions queued before it, as the writer does: a save carries the
  pieces used in memory (K173 (1)); faults are injected into item transactions only. The sim's
  players have no connection, so the instance itself queues no save for them; the sim queues the
  periodic save as a step (`Instance::queue_save`, test support) and the save of each leave right
  before the leave, as a connected player's final save. A K145 disconnect gets no save: the uses not
  carried yet are dropped, the rollback K173 (1) accepts, which the invariant meets after the next
  entry.
- **Where the requests enter.** Where a client's would:
  - the inventory move and the equip as zone TCP inputs (c2s 0x30, 0x29/0x01, 0x29/0x00);
  - the shop through its handlers (`shop::buy::buy_request`, `shop::sell::sell_request`), as the
    inbound seam calls them;
  - the loot through `Instance::loot_request` (`TryToLootBox`, `LootItem`) after a kill
    (`Effect::Damage`);
  - a split, a destroy, a sort, an item use, the ammunition use, a gate's cost and a player's ground
    drop or pick-up as `Effect::ItemTxn`, the item core's own seam: their client requests ride a UDP
    session the sim's players do not have, or have no carrier yet (a player's drop, R3-04); the item
    use and the ammunition use there are queued Consumes, as a revive stone's or a reset item's;
  - a potion's use and an arrow release as the landing of a cast with its item
    (`Effect::CastLanding`, a magic the sim's content does not hold, so the landing's apply judges
    and consumes the item alone): kept in memory, K173 (1);
  - an upgrade attempt through `Instance::upgrade_request` (Phase 4 Task 11b), its roll drawn from the
    channel's own generator;
  - a leave as `InstanceInput::PlayerLeave`.
- **The handover barrier.** A character that left (or was disconnected) enters a channel again only
  once the database answered every job of it, from what the database holds: World's barrier with the
  writer's order (its final save is queued behind those jobs). World's own side is proven in
  `transfer.rs` (`arrival_waits_for_the_old_final_save`).
- **The invariant**, checked after every tick and every request (`AntiDupeSim::check`):
  1. the database stores every serial once, and every stored slot holds one item;
  2. memory holds every serial once, holds no serial the database stores for another character,
     keeps every slot within its stack maximum (a single item one piece), and holds every character
     in one channel at most;
  3. per character in a channel, memory equals the database plus the write-behind changes not yet
     committed, minus the committed Exchanges whose answer the instance has not read yet (gold and
     the pieces of every item), minus the pieces used in memory that no job carries yet (the
     player's ledger, K173 (1)) and those a job carries until it commits (or, for an Exchange, until
     its refusal, which gives them back, is read): no Exchange is applied before its commit, none
     twice, and no use is written twice or taken from another stack;
  4. the stored items and gold equal the start plus the economy log rows, the items less what a
     write-behind change, a carried use or a save destroyed without a row. Per commit, a record
     moves gold only by its gold rows and items only by its item rows and the uses it carries;
     without an item row, items only go down; a save takes exactly the pieces of its decrements
     (unless a write-behind change of the same entry did not commit: then it takes no more) and no
     gold; memory also lacks the uses a save of the entry took and has not written yet;
  5. per loot entry (each pick-up job is tied to its box and slot when it is queued): at most one
     committed pick-up, of the entry's own item and pieces; an entry offered again (`Available`)
     has no committed pick-up; a taken entry has its committed pick-up, or one whose outcome is
     unknown and did not commit (K145), or it was gold of 0 pieces.

  When nothing waits (`AntiDupeSim::settle`), memory plus the player's ledger of uses not written
  yet and the database agree slot by slot (an emptied stack keeps its stored row until a write
  carries it), no entry of a standing box is still `Claimed`, and no player holds a locked slot or a
  reserve.
- **Proptests.** ChaCha with the fixed seed `rizeonline-task-33-anti-dupe-001`, 256 cases each
  (the loot proptest's boxes live 60 s, so boxes end within a case, also with a pick-up pending),
  10 to 40 operations per case, one fault drawn per job (8 in 12 none, 1 in 12 each fault). The
  vacuum guards require every fault to have fired, a K145 disconnect, handovers, and a minimum of
  committed write-behind changes, Exchanges, pick-ups and serial collisions; the move and shop
  proptests also require at least 100 uses kept in memory, write-behind changes (and, in the shop
  proptest, Exchanges) that committed carrying uses, saves that wrote uses, and clean leaves (asked
  with no exchange pending, every job of the presence committed) whose next entry loaded exactly
  the memory they left (K173 (1)).

### 1.2 `ro-game::anti_dupe_db` (db)

Two instances, each with its own persistence writer (`spawn_writer` over `PgCharacterRepo` and
`PgItemRepo`), on one pooled test database (`TestDb::pooled`: real commits from several
connections). The writers race at the database as two servers would.

### 1.3 The tests

| Test | Binary | What it drives |
|---|---|---|
| `inventory_moves_never_duplicate_under_faults` | anti_dupe | proptest: moves, swaps, splits, equips, the two-handed take-off (one Rearrange of two moves: the hand's item off, another on; E2E-A review m-5, a vacuum guard counts the committed ones), sorts, queued uses, potions and arrow releases kept in memory (K173 (1)), destroys and handovers of one character in two channels. No merge: a move onto a stack of the same kind is refused (`MoveItemFailed`; merges only at the bank, which Phase 3 does not build, G-P3-41), so no merge reaches the writer |
| `shop_buy_and_sell_conserve_items_and_gold_under_faults` | anti_dupe | proptest: purchases, sales, moves, potions and arrow releases kept in memory, equips and handovers of two characters in two channels drawing new serials from one range |
| `drop_and_pick_up_by_two_players_never_duplicate` | anti_dupe | proptest: kills, the owner's window, pick-ups by two players, box expiry, purchases into the stack, handovers; then two deterministic cases of pick-ups whose player is gone before their answers are applied: a player that leaves at the deadline with two pick-ups pending (nobody else takes them meanwhile; the refused one is offered again, the committed one given once), and two answers read in one tick whose first, an unknown outcome, disconnects the player before the second, a refusal, is applied; then a player's drop picked up by two players in one tick (D-2) |
| `crash_before_the_commit_reply_loses_nothing_and_duplicates_nothing` | anti_dupe | a purchase, a sale and a pick-up whose commit's answer is lost; a process crash after the commits; a process crash before them |
| `handover_with_a_pending_exchange_waits_and_never_duplicates` | anti_dupe | logout, gate and channel change while a purchase waits, for a commit, a refusal, a lost answer and the leave deadline (12 cases) |
| `stale_snapshot_never_moves_an_item_back` | anti_dupe | a character save written after a sale and a move; two moves committed newest first; a save of the old channel written after a move in the new one |
| `double_requests_in_one_tick_apply_once` | anti_dupe | a double purchase, sale, move and pick-up (one player, two players) in one tick |
| `a_restarted_serial_generator_never_duplicates_a_serial` | anti_dupe | a process crash after which the serial generator starts again at the serials of its first run (as a generator that is not persistent would): the database refuses the drawn serial, the instance draws again once, the purchase lands once (T33 m-7) |
| `an_emptied_stack_reaches_the_database_before_a_new_item_takes_its_slot` | anti_dupe | K173 (1): potions used up in memory free their slot while the database still holds them; a purchase, then a monster's pick-up, into the freed slot carry the old stack's decrement (its row is removed first), and the new stack is stored whole |
| `a_partly_used_stack_sells_exactly_its_memory_count` | anti_dupe | K173 (1): arrows released in memory, then the stack sold whole and in part: the sale carries the used arrows first, sells the count memory holds, and the database ends equal to memory |
| `bag_operations_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/bags.rs`, Phase 4 Task 7) | proptest: `ServerBagProcess` operations 0..3 through the bag handler (wear a Bag Expansion, inventory to bag, bag to inventory, bag to bag, whole stacks and drawn amounts), a bag taken off (c2s 0x29/0x00), inventory moves, potions and arrow releases kept in memory, purchases, sales, kills and pick-ups, saves and handovers of one character in two channels under every fault; a bag is worn from the start, stacks are dragged onto their kind between the bag and the inventory (K186, K192), and the worn bag, a sword and the arrows end (K191). Every bag operation is one `Place`, `Merge` or `Wear` Rearrange; none is planned or answered while an Exchange of the player waits (checked at every request). Vacuum guards: at least 300 planned bag operations, 100 committed writes of a bag slot, and a bag move that carried a use, and at least one committed bag-to-inventory or inventory-to-bag merge, one expired worn bag and one other expired item |
| `upgrades_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/upgrades.rs`, Phase 4 Task 11b) | proptest: anvil and Nyra attempts with rolls of the channel's own generator, the same request twice in one tick, moves, sales, saves, handovers and server crashes, under every fault; the guards require committed attempts of both outcomes and requests that met a pending one |
| `an_attempt_is_whole_or_nothing_however_it_ends` | as above | a success and a destruction through seven ends: commit, refusal, unknown outcome, a leave with a late commit, a leave past the deadline, a crash after and before the commit: memory and database hold the whole attempt or nothing of it, the item under its own serial |
| `a_bag_move_carries_the_uses_and_the_bag_survives_a_reentry` | anti_dupe (Phase 4 Task 7) | G-P3-144, K173 (1): three potions used in memory, the stack moved whole into a bag: the move carries the decrement first, the database holds the 37 in container 4; after a logout the next entry loads the bag item and the worn bag's expiry |
| `no_bag_operation_runs_beside_a_pending_exchange` | anti_dupe (Phase 4 Task 7) | each of the operations 0..3, between slots a waiting purchase does not touch: ignored until the purchase committed, then carried out |
| `bank_operations_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/bank.rs`, Phase 4 Task 8) | proptest: two characters of one account that relog to each other in two channels; deposits, withdrawals (whole and split), swaps and gold through the bank handlers, beside moves, purchases, sales, potions and arrow releases kept in memory, the wear of a weapon that is then banked, items whose time passes in the bank, saves and leaves, under every fault. The starts hold a flagged stack, a worn sword and timed costumes. The bank is part of every check: a serial is stored once over all characters and all banks; only one character of an account holds its bank in memory; the rows of a commit name exactly the pieces that crossed; the bank holds exactly the gold the hands gave it; a save never writes the bank; a transfer keeps the flag of every piece; when nothing waits, flags, expiries and durations agree as well (a duration of memory may be ahead only where the next save names the item). Vacuum guards: at least 20 of each: transfers, splits and merges, carried uses, swaps, gold moves, requests beside a pending exchange, relogs, relogs into a filled bank, items that ended in the bank, wears, deposits of a wear no save had written, transfers of flagged pieces |
| `an_item_goes_through_the_bank_to_the_other_character_once` | anti_dupe (Phase 4 Task 8) | a deposit whose commit is late: the other character enters only after it, finds the item, takes it out; the first one, back again, holds none of it |
| `no_character_enters_while_a_deposit_of_the_account_is_unanswered` | anti_dupe (Phase 4 Task 8) | the leaving player gives up at `pending_deadline` while its deposit may still commit: the account's other character stays out until it did, then finds the item |
| `a_crash_after_the_commit_leaves_the_item_in_the_bank` | anti_dupe (Phase 4 Task 8) | the process dies between the commit and its answer: the next entry finds the pieces in the bank and only there |
| `item_services_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/services.rs`, Phase 4 Task 11c) | proptest: cross exchanges (also two in one tick), recoveries, item combines of both outcomes and locks and unlocks of the pieces through the inbound seam, beside moves, sales, destroys, saves, handovers and server crashes. The costumes that are left carry the flags, ends and durations they started with, and a protected one outlives every path; vacuum guards count each service |
| `professions_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/professions.rs`, Phase 4 Task 32) | proptest: crafts (also two in one tick), dismantlings and fishing through the inbound seam and the tick, beside moves, sales, saves, handovers and server crashes; the stored experience never exceeds what the committed crafts gave; vacuum guards count each operation |
| `a_logout_asked_while_the_pull_is_due_starts_no_catch` | anti_dupe (`tests/anti_dupe/professions.rs`) | a logout asked with nothing pending while the angler's pull is due at the next tick: the tick applies the leave before the fishing pass reads the clock, so no catch starts beside it and the database after the leave holds the memory left; a twin run without the leave proves the pull was due in that tick |
| `the_shrunk_case_of_a_catch_beside_a_logout_stays_whole` | anti_dupe (`tests/anti_dupe/professions.rs`) | the case Phase 5's run of `professions_never_duplicate_under_faults` shrank to (moves, catches, crafts, a logout; the first catch's commit four ticks late): the clean leave holds |
| `quest_paths_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/quests.rs`, Phase 5 acceptance line 6) | proptest: accepts (the delivery also twice in one tick), turn-ins at the giver and at the delivery's other NPC (also twice), abandons, rune attempts with every stone (also twice), skill books of both ways to pay (also twice), slot teleports (also twice) and spins of the wheel (also twice) through the inbound seam, beside moves, saves, leaves, relogs and server crashes, under every fault of the writer, which now writes the quest jobs too. Each case's ledger against the economy log: the rewards, hides, letter and gold of each completion once; the letter given at most once; each unlocked skill once with the books and gold of its way to pay; one item per teleport; one stone and its fee per rune attempt and the blade there once; at most one quest of the wheel and one spin per run. Once quiet, memory and the database agree on completions, unlocked skills and the wheel's wait. Vacuum guards count each path |
| `every_quest_path_is_whole_or_nothing_however_it_ends` | anti_dupe (`tests/anti_dupe/quests.rs`) | the turn-in, the delivery accept, the skill book, the slot teleport, the rune socket and the spin through a commit, a refusal, a lost answer, a logout with a late commit, one past the leave deadline, and a crash before and after the commit: the whole outcome or nothing, nothing in memory before the commit; asked again afterwards, the outcome is there once (a teleport may be paid again after a new entry, whose cooldown ended with the stay) |
| `two_requests_of_a_quest_path_in_one_tick_count_once` | anti_dupe (`tests/anti_dupe/quests.rs`) | each of the six paths asked twice in one tick: the second starts nothing, the outcome is there once |
| `the_wheel_turns_once_per_wait_whatever_its_writer_does` | anti_dupe (`tests/anti_dupe/quests.rs`) | a spin through every end of its quest job, then ten spins with a relog among them: one quest of the wheel, one committed spin |
| `a_service_is_whole_or_nothing_however_it_ends` | anti_dupe (Phase 4 Task 11c) | a cross exchange and a recovery through a commit, a refusal, a lost answer, a logout with a late commit, one past the leave deadline, and a crash before and after the commit |
| `a_first_protection_is_whole_or_nothing_however_it_ends` | anti_dupe (Phase 4 Task 11c) | the first protection of an account, which writes the password and the item's flag, through the same ends: the database and the next entry hold both or neither |
| `a_combination_uses_its_pieces_once` | anti_dupe (Phase 4 Task 11c) | both outcomes of a recipe that keeps its item: the pieces leave once, the kept item is the same object |
| `a_bag_merge_carries_the_uses_of_both_stacks` | anti_dupe (Phase 4 Task 7) | K186 with K176: pieces of both stacks used in memory, then merged into the bag and out of it: the merge's record carries both decrements, the database holds one row with the sum |
| `a_bag_that_ended_offline_is_removed_after_the_entry` | anti_dupe (Phase 4 Task 7) | the rental of a worn bag ends while its owner is offline: the next entry loads it, the sweep removes it once with one economy row, and the tab's contents are still taken out; the proptest above ends rentals too |
| `trades_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/trade.rs`, Phase 4 Task 10) | proptest: two players of one channel open windows, offer parts and whole stacks and gold, confirm one after the other or both, change offers after a confirmation and cancel, beside potions and arrow releases kept in memory, sales, purchases, kills and pick-ups, saves and disconnects, under every fault. The stub writes a trade once it is the oldest job of both characters (as the writer's queues do), checks that both sides committed or neither and that no gold was made; an item a committed trade handed over may stay with its giver only until the answer is read. Vacuum guards: at least 200 windows, 60 trades, 20 with gold, 20 that handed an item over under its serial, 5 that carried a use kept in memory |
| `the_systems_together_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/mixed.rs`, Phase 4 final review) | proptest: two players trade, upgrade at the anvil and in the accessory window, use the bags and the bank, send web shop orders (twice in one tick, a delivered one again) and change their names, with packs of several uses (a timed, a bound and a protected one among them), uses, moves, sales, an NPC repair, saves, relogs and crashes under every fault; the uses are counted beside the pieces, and no timed, bound or protected pack changes its account |
| `market_never_duplicates_under_faults`, `a_purchase_at_a_merchant_is_whole_or_nothing_however_it_ends` | anti_dupe (`tests/anti_dupe/market.rs`, Phase 6 Task 15; **not run yet**) | proptest: two players sell, order, buy (both the same last piece, or beside the seller's cancel), fill, take back and collect in the marketplace, hire merchants for two stacks, order two kinds of goods in one payment, end the merchants (also while the other buys all of the first line), and buy at the hired stall of a third one who is out of the game, beside uses kept in memory, moves, NPC trade, saves, disconnects and crashes, under every fault. The market's owner runs on a paused runtime of the sim. After every tick: goods and gold in the market are what the log rows say went there, no serial lies in the market and in a bag; at the end the owner's memory is the database. Guards: every kind of step at least 20 times. The `#[ignore]` twin runs about 100,000 steps |
| `stalls_never_duplicate_under_faults`, `the_last_pieces_go_to_one_buyer` | anti_dupe (`tests/anti_dupe/stall.rs`, Phase 6 Task 16a; **not run yet**) | proptest: one player sells out of its bag, two buy, often the same last pieces in one tick, while the owner closes and opens the stall, uses, moves and sells its other goods, walks, leaves and the server crashes, under every fault. After every tick every line lies in the owner's bag with its pieces and its slot is held. Guards: 60 sales, 20 that handed an item over under its serial |
| `chests_with_packs_never_duplicate_under_faults` | anti_dupe (`tests/anti_dupe/chests.rs`, Phase 4 Task 39) | G-P4-180, proptest: chests that give a pack of uses, opened up to twice in one tick, beside uses of the packs, moves, saves, handovers and server crashes under every fault: one pack at most per chest that is gone, never with more uses than its row names; vacuum guards count openings, double requests, uses and used-up packs |
| `a_chest_with_a_pack_is_whole_or_nothing_however_it_ends` | as above | one opening through the seven ends of an exchange: memory and the database hold the chest, or the pack with all its uses |
| `a_trade_is_whole_or_nothing_however_it_ends` | anti_dupe (Phase 4 Task 10) | a sword for 100 gold through a commit, a refusal, a lost answer, a late commit, a disconnect while it waits, and a crash after and before the commit: the sword has one holder, both or neither side changed, memory follows the database |
| `a_change_after_a_confirmation_takes_both_back` | anti_dupe (Phase 4 Task 10) | the swap trick in every order: a change by the partner after a confirmation takes both back and the trade carries out the offers as they are at the end; an own change after the own confirmation is refused |
| `a_trade_ends_when_a_side_cannot_go_on` | anti_dupe (Phase 4 Task 10) | an offer beyond the pieces and gold beyond the balance are refused; walking apart, a request from too far and a leave of a side end the window with nothing changed and nothing held |
| `two_instances_cannot_hold_one_serial` | anti_dupe_db | one character in two instances selling its one sword; a ground item picked up in two instances in one tick |
| `economy_log_matches_every_committed_exchange` | anti_dupe_db | purchase, sale, pick-ups of an item and of gold, a gate's cost, a destroy, a move and a sale the database refuses, in two instances at once |

Not driven by this simulation, only by their own tests (final review, items, gap 3): premium coupons, the
change of nation, race and job, and the registration of mounts and pets.

The gate's and the channel change's leave is the zone transfer's leave (`LeaveReason::Transfer`,
proposed once World issued the transfer). The sim's players have no UDP session to be issued one,
so the handover test gives the instance the leave the transfer ends in; the gate case also pays the
gate's cost as the Consume World's issued transfer charges, beside the pending purchase.

## 2. Spec §11.4 → tests

| Rule (spec §11.4) | Enforced by | This suite | The owning task's tests |
|---|---|---|---|
| The serial generator is persistent (R-ARCH-7): no serial is drawn twice across restarts. K58 makes it random (63-bit CSPRNG draws, nothing to persist), and the primary key refuses a serial the database holds whatever the generator does | `item::serial::CsprngSerials`; `item_instance_pkey`; `Instance::settle_item_txn` (draw again once) | `a_restarted_serial_generator_never_duplicates_a_serial` (a generator restarted at its first serial: every reuse refused and drawn again) | `item_txn`: `a_taken_serial_is_drawn_again_once`; `ro-db::phase3_tables` (the primary key) |
| Serials are random 63-bit numbers (K58); the primary key refuses a collision and the generator draws again | `item::serial::CsprngSerials`; `item_instance_pkey`; `Instance::settle_item_txn` (redraw once) | `shop_buy_and_sell_…` (two channels on one serial range: every collision refused by the database and drawn again, invariant 1–3 hold) | `item_txn`: `serial_zero_is_never_drawn`, `a_taken_serial_is_drawn_again_once` |
| Inventory, trade and bank operations are a single transaction | the item repository (`apply_txn`: every op, the gold and the log rows, or nothing) | invariant 4 per commit; `economy_log_matches_every_committed_exchange` | `ro-db::item_repo`: `exchange_writes_items_gold_and_log_in_one_transaction`, `a_refused_exchange_writes_no_item_no_gold_and_no_log_row`; `shop_db`, `loot_db` |
| The same serial cannot exist in two places (database constraint and in-memory registry) | `item_instance_pkey`, `inventory_slot` keys; `Inventory::place` (`DuplicateSerial`, per character); the instance's `item::registry` (Phase 4 Task 9): a second holder does not enter, an item another player holds is not received, a committed one disconnects its new owner | invariants 1 and 2 in every test, and the registry names exactly what the players hold; `two_instances_cannot_hold_one_serial` | `ro-db::phase3_tables`, `ro-db::item_repo`; `item_txn`: `any_rearrange_sequence_keeps_each_serial_in_one_place_and_the_totals` |
| Consume: decrement-only, written behind as a relative decrement that refuses to go below zero (the gate's and a repair's cost, the revive stones taken when a skill revive is accepted, the reset item; every other used item is kept in memory instead, next row) | `ItemOpRecord::Decrement`; gold relative to the stored balance | invariant 4 (no unlogged gain); `inventory_moves_…` (queued uses, ammunition) | `item_txn`: `consume_never_goes_below_zero` |
| Every used item (K173 (1), widened by K176: whatever an item use or a cast landing takes) is kept in memory: no job per use; an item transaction that touches a stack with uses not written carries them first in its own database transaction; every save writes the rest; a crash gives them back, never duplicates (section 7) | `Instance::try_keep_consume`, `item::ConsumeLedger`, `Instance::try_start_item_txn` (`ItemTxnRecord::carried`), the saves (`CharacterSnapshot::item_decrements`), `persist::queue` (a replaced snapshot hands its decrements on) | invariants 3 and 4 with the ledger; the quiet check; `an_emptied_stack_…`; `a_partly_used_stack_…`; the K173 vacuum guards of `inventory_moves_…` and `shop_buy_…` | section 7 |
| A piece that holds several uses (`Kind` 255: a scroll of 30, a potion pack of 1000) loses a use from its duration in memory, never the piece; every save writes the uses left as an absolute duration, also after a K145 disconnect and beside a pending transaction (nothing gives a use back: no repair, no merge, no upgrade); the last use leaves as its one piece through the ledger; a trade and a deposit write what memory holds (Phase 4 final review C-1, I-1) | `ItemDef::counts_uses`, `ItemOp::TakeUses`, `Player::uses_changed`, `equipment::NOT_REPAIRED` | `the_systems_together_…`: stored and held uses never grow, memory never holds more than the database, a clean leave stores exactly the uses left; `a_used_pack_keeps_its_uses_…` | `item_txn`: `packs`; `save`: `packs`; `magic`: `every_pack_of_the_build_pays_one_use_per_cast`; `equipment`: `an_npc_repairs_no_uses_no_costume_and_no_accessory` |
| Rearrange: applied at once, written behind as conditional updates; a conflict disconnects (K145) | `Instance::try_start_item_txn`, `settle_item_txn`; conditional ops | `inventory_moves_…` (`Refuse`, `CrashBeforeReply` on every kind of change: the player is disconnected and enters with the database's state); `stale_snapshot_…` (a stale write refused) | `item_txn`: `a_refused_write_behind_transaction_disconnects_the_player` |
| Exchange: serials, slots and gold locked in memory, applied only when the commit reply arrives | `Inventory::lock`, `PendingTxn`, `settle_item_txn` | invariant 3 in every test; `shop_buy_…`, `drop_and_pick_up_…`, `double_requests_…` | `item_txn`: `exchange_applies_only_after_commit`, `locked_slot_refuses_a_second_transaction` |
| A refused commit releases the lock and nothing changes | `settle_item_txn` (refusal arm); for a pick-up whose player left before the answer, `OrphanPickUp` (Task 33 fix) | `Refuse` in the proptests with the quiet check (no lock, no reserve, no claimed entry left); `handover_…` (Refuse); `drop_and_pick_up_…` (a refused pick-up whose player left is offered again) | `item_txn`: `refused_commit_releases_the_locks_and_changes_nothing`; `loot`: `a_refused_commit_offers_the_entry_again`, `a_pick_up_whose_player_left_is_settled_when_its_answer_arrives` |
| An unknown outcome is never retried; the player is disconnected and loads the database's state (K145) | `ItemTxnFailure::is_outcome_unknown`; the writer never runs the job again | `crash_before_the_commit_reply_…` (both answers, `OutcomeUnknown` and `Lost`; no job queued again); `CrashBeforeReply` in the proptests | `item_txn`: `an_unknown_commit_outcome_disconnects_the_player`; `persist`: `an_item_transaction_whose_commit_outcome_is_unknown_is_never_run_again`, `an_item_transaction_without_an_answer_ends_as_unknown_at_the_save_limit` (no answer within `persistence.save_limit_s`, G-P8-26); `loot`: `an_unknown_outcome_disconnects_and_never_offers_the_entry_again` |
| A K145 disconnect writes no item duration from memory: memory may hold a repair or restore Consume the database refused, or whose outcome is unknown and which did not commit, so its gold was never charged; the stored durations stand and the wear since the last save is lost (final re-review N-2) | `Player::forget_changed_durations` at both K145 arms of `settle_item_txn` | — | `save`: `a_repair_the_database_did_not_commit_is_not_saved_from_memory` (a refusal and a lost answer of a repair that did not commit: the next entry loads the stored durability and gold) |
| No save writes the duration a write-behind Consume sets (a repair, a restore) before that Consume's answer arrives: a save queued meanwhile is written after it (per-character order), so if it is refused or its outcome unknown, the save would carry a repair whose gold was never charged. The commit ends the hold, and the next save writes the duration memory holds then; a refusal or an unknown outcome ends in the K145 disconnect above. A player who leaves before the answer loses the wear since the repair (final re-review N-2 follow-up) | `Player::hold_durations` when the Consume is queued (`try_start_item_txn`), `Player::release_durations` when its answer is settled (`settle_item_txn`); `Player::changed_durations` skips the held items | — | `save`: `a_save_while_a_repair_waits_writes_no_repaired_durability` (a refusal and a lost answer: the periodic save written after the repair carries no repair; the next entry loads the stored durability and gold), `a_committed_repair_is_written_by_the_next_save` |
| A pending Exchange has no timeout | `settle_item_txn` (no timer) | `Delay` in the proptests; `handover_…` (the database answers after ten ticks and after the leave deadline) | — |
| A locked item cannot be used, dropped or enter a second operation | `Inventory::blocked_by_lock`; the player is busy (`Player::is_busy`) | `double_requests_…`; `handover_…` (nothing new starts; the gate's cost beside the reserve) | `item_txn`: `locked_slot_refuses_a_second_transaction`; `shop`: `double_buy_in_one_tick_never_overdraws` |
| Per-character order is preserved; snapshots coalesce, transactions never | `persist::queue` | the stub keeps the order; `stale_snapshot_…` (what a broken order does: the stale write is refused, never an older state) | `persist`: `writes_survive_db_outage_and_keep_per_character_order`, `snapshots_coalesce_but_final_save_is_never_skipped`, `an_item_transaction_keeps_its_place_among_the_saves_of_its_character` |
| Handover barrier: the target loads after the final save committed; never in two instances. A player its instance lost (a panic) has no final save: its leave report waits for a fence job (`PersistJob::Barrier`) queued behind every item transaction the lost instance queued for it (final review B I-1) | `Instance::leave_or_wait`; World's leave report; `LeaveReporter::fenced_by` and its drop | `handover_with_a_pending_exchange_…`; invariant 2 (one channel per character); the barrier in the proptests' handovers | `item_txn`: `transfer_waits_for_a_pending_exchange`; `loot`: `a_pending_pick_up_holds_the_handover`; `transfer`: `arrival_waits_for_the_old_final_save`; `save`: `an_instance_panic_keeps_the_barrier_until_the_players_item_writes_are_done` |
| Registry scope: per instance; across instances the database's unique constraint and the barrier | `item::registry` in each instance; `item_instance_pkey`; conditional writes | `two_instances_cannot_hold_one_serial`: across instances the database alone keeps one serial in one place; `a_restarted_serial_generator_never_duplicates_a_serial` (in one channel the registry draws again, across two the database refuses) | `item_txn::registry` (five tests) |
| Queue and shutdown: an unreachable database rejects new transactional operations; the drain | `PersistHandle::is_degraded`; the writer's drain | `crash_before_…` (a process crash: what committed stays, once; what did not is gone with the process, memory starts from the database) | `item_txn`: `an_exchange_is_refused_while_the_database_is_unreachable`; `persist`: the drain tests |

## 3. `item_instance.md` §4 → tests

### 3.1 What prevents duplication (database)

| Rule | Enforced by | This suite | Other tests |
|---|---|---|---|
| A serial exists once | `item_instance_pkey` | invariant 1; `two_instances_cannot_hold_one_serial` (the second insert of a ground item refused) | `ro-db::phase3_tables`, `ro-db::item_repo` |
| An item is in at most one place | primary key of `inventory_slot` | invariant 1 | `ro-db::phase3_tables` |
| An item is in at least one place | deferred foreign key | — (a constraint test) | `ro-db::phase3_tables` |
| A place holds at most one item | unique keys of `inventory_slot` | invariant 1 (a stored slot holds one item) | `ro-db::item_repo`: `create_into_an_occupied_slot_is_a_conflict` |
| A place without an item does not exist | foreign key of `inventory_slot` | — (a constraint test) | `ro-db::phase3_tables` |
| A bank item belongs to an account | check in `inventory_slot`; the repository takes the account from the character and locks its row | invariants 1 and 2; `bank_operations_…` | `ro-db::phase3_tables`; `ro-db::bank_repo` |
| The slot exists | check in `inventory_slot` | — | `ro-db::phase3_tables` |
| Single items have amount 1, stacks stay below the maximum | server | invariant 2 (every held stack within its maximum, a single item one piece) | `item_txn`: `merge_stops_at_the_stack_maximum` |
| Splitting and merging keeps the total | server, in one transaction | invariants 3 and 4 in `inventory_moves_…` | `item_txn`: `split_keeps_the_total`, the rearrange proptest |
| Lock first, apply after commit; write order per character | server (R-ARCH-7) | invariant 3; `shop_buy_…`, `drop_and_pick_up_…`, `handover_…` | `item_txn`: `exchange_applies_only_after_commit` |

### 3.2 What prevents duplication (server)

| Rule | This suite | Other tests |
|---|---|---|
| A bag operation (Phase 4 Task 7) is one Rearrange through `item::txn` (`TxnAction::Place`, `TxnAction::Merge`, `TxnAction::Wear`): applied at once, written behind as conditional moves, swaps, an expiry, or a merge (the target's amount conditional on the one read, the source deleted whole); it never splits, so it creates no serial; it carries the uses kept in memory of the slots it touches; its guards (`item::bag`: the tab's bag worn and unexpired for operation 2, the whole stack, the target, no second stack of the kind in the target container, the weight, no pending Exchange) were mutation-checked (`.superpowers/sdd/2026-12-19-phase-4-item/task-7-report.md`) | `bag_operations_never_duplicate_under_faults`; `a_bag_move_carries_the_uses_and_the_bag_survives_a_reentry` | `ro-game::bags` (every operation and refusal); `ro-db::item_repo`: `set_expiry_writes_the_expiry_where_the_item_is` |
| An upgrade attempt (Phase 4 Task 11b) is one Exchange (`TxnAction::Upgrade`): the roll falls before it is queued, its slots are locked, and the item becomes another one where it lies, under its own serial, conditional on its number, place, owner and on being one piece (`ItemOpRecord::Become`); the client hears the outcome after the commit, and a refused commit does not tell it; a test-shop piece (K59) is used up by a marked item alone | `upgrades_never_duplicate_under_faults`, `an_attempt_is_whole_or_nothing_however_it_ends`; `ro-game::upgrade` (`settle`, `marks`); `ro-game::item_txn` (`become_item`); `ro-db::item_repo` (`become_…`), `ro-db::repo_memory` |
| A bank operation (Phase 4 Task 8) is one Exchange through `item::txn` (`TxnAction::BankMove`, `BankSwap`, `BankGold`): its slots are locked, its gold and weight reserved, and it is applied only after its commit, the swap inside the bank too. The database transaction locks the account's row first, so two characters of one account never change the bank at the same time; every write is conditional on the owner, the slot and the pieces; both balances change together. It carries the uses kept in memory of the slots it touches, and a single item takes the duration memory holds with it (no save reaches the bank) | `bank_operations_never_duplicate_under_faults`; `an_item_goes_through_the_bank_to_the_other_character_once` | `ro-db::bank_repo` (two characters racing for one item and for the gold; a withdrawal and a swap wait for the account row; a stack that grew under its removal is kept); `ro-game::save` `the_next_character_never_sees_a_bank_older_than_the_last_commit` and `a_deposit_unanswered_at_the_deadline_still_holds_the_next_login` (World's barrier with the real writer); `ro-game::bank` |
| An item service (Phase 4 Task 11c) is one Exchange through `item::txn`: the old item is removed and the new one made in the same slot with a new serial (`TxnAction::Replace`), or the used pieces leave and the new item comes (`TxnAction::Exchange`), with the gold and the economy rows in the same database transaction. The roll of a combine is drawn after both outcomes were planned and is never drawn again. A protection (`TxnAction::Protect`) changes the flag alone, conditional on the old one, and creates the account's password in the same transaction or not at all | `item_services_never_duplicate_under_faults`, `a_service_is_whole_or_nothing_however_it_ends` | `ro-db::bank_repo` (`seal.rs`); `ro-game::item_services` |
| A craft, a dismantling and a caught fish (Phase 4 Task 32) are one Exchange each (`TxnAction::Exchange`): materials, gold and products in one database transaction; the rewards are drawn before it and never again. The bait of a bite is a use kept in memory (K176, written by the next save), so after a crash it comes back like any use, also when its fish was committed. Profession experience and the cooldown are saved with the character and are no part of the Exchange: a crash or an unknown outcome after a craft may lose the experience, never the items | `professions_never_duplicate_under_faults`, `a_craft_and_a_dismantling_are_whole_or_nothing_however_they_end`, `a_catch_gives_its_fish_once` | `ro-game::item_services` (`craft.rs`, `fishing.rs`) |
| A quest turn-in, an accept that hands an item over (a delivery), an opened skill quest, a slot teleport and a rune attempt (Phase 5) are one Exchange each: the rewards, the costs, the stone and the fee move with the quest row, the skill or the changed socket in one database transaction, or nothing does; from the start of the Exchange the quest, skill or slot is held, so a second request of the tick starts nothing. A spin of the wheel is one quest job that writes the quest and the wait together; the wait is loaded at the entry, so no second spin comes before it | `quest_paths_never_duplicate_under_faults`, `every_quest_path_is_whole_or_nothing_however_it_ends`, `two_requests_of_a_quest_path_in_one_tick_count_once`, `the_wheel_turns_once_per_wait_whatever_its_writer_does` | `ro-game::quest_accept` (`turn_in.rs`, `delivery.rs`, `slot_teleport.rs`, `wheel.rs`); `ro-game::item_services` (`rune.rs`, `skill_quest.rs`); `ro-db` (`quest_repo`, `rune_socket_db`) |
| A trade (Phase 4 Task 10) is one Exchange per side, written together in one database transaction (`ro_db::TradeRecord`): both characters' rows are locked in the order of their ids before anything else (a trade and a save or another trade never deadlock), then both sides' carried uses, removals, receipts, gold and economy rows (each names the other character as its counterpart, K133), or nothing. The writer runs a trade once it is the oldest job of both characters and takes it out of both queues. An offered item is held (no other transaction touches it) and an item handed over whole keeps its serial; the answer is carried out for both in one apply pass, an unknown outcome disconnects both | `trades_never_duplicate_under_faults`, `a_trade_is_whole_or_nothing_however_it_ends`, `a_change_after_a_confirmation_takes_both_back` | `ro-db::bank_repo` (`trade.rs`: both sides or nothing on Postgres and in memory, an unbalanced record refused, two opposite trades and the sales of both characters at once never deadlock); `ro-game::persist::queue` (`a_trade_waits_for_both_characters_and_leaves_both_queues`) |
| Every move, trade, bank or bag write is conditional; a stale write-behind snapshot never moves an item back after a trade or a handover | `stale_snapshot_never_moves_an_item_back`; `inventory_moves_…`; `two_instances_cannot_hold_one_serial` (the stale copy's sale refused) | `ro-db::item_repo`: `stale_conditional_move_changes_nothing`, `a_stale_write_of_another_owner_changes_nothing` |
| Stack amounts are written relative or conditional on the amount read | invariant 4 per commit; `economy_log_matches_every_committed_exchange` (a sale planned against a stale count refused) | `ro-db::item_repo`: `set_amount_is_conditional_on_the_amount_read` |
| Item and money changes of one action are one transaction (NPC buy and sell, repair) | invariant 4 per commit (gold only with its row, items with theirs, in one record); `economy_log_matches_…` | `shop_db`: `buy_and_sell_commit_items_gold_and_log_together` |
| Flag 2 (duplicate) is never set by the server; a stored one is loaded as it is | — | Task 15 (`item_txn`: the planner refuses the flag on a new item) |
| Flag 18 is never written; a stored one is cleared at load (K59) | — | `save_db`: `a_stored_waiting_process_flag_is_cleared_at_load` |
| Flag 19 items are never stored | — | Task 15 (the planner refuses the flag on a new item) |
| A character is deleted only with its items | — | `ro-db` (group 14a) |
| A ground item leaves the database in the transaction that removes it; a pick-up inserts the same serial again; a crash loses ground items | `drop_and_pick_up_…` (D-2 part); `two_instances_cannot_hold_one_serial`; `crash_before_…` (the boxes are gone after the restart, every taken entry stays given once) | `item_txn`: `a_picked_up_item_keeps_its_serial_and_a_taken_one_is_a_dupe_attempt` |
| Test-shop items are refused by the NPC sale (K59) | — | `shop`: `test_shop_item_sale_is_refused_and_recorded`; `item_txn`: `test_shop_item_cannot_be_sold_or_dropped` |
| An expiry sweep deletes expired items, also of offline owners (K191: an Exchange with one log row per item, never a slot a pending exchange holds) | `bag_operations_never_duplicate_under_faults` (timed bag, sword and arrows under every fault); `items_that_ended_offline_are_deleted_after_the_entry` | `ro-game::bags`: `every_expired_item_goes_wherever_it_lies`, `an_item_held_by_a_pending_exchange_waits`, `a_refused_removal_keeps_every_item` |
| Pseudo items are never stored (Task 15) | — | `item_txn`: `a_pseudo_item_is_never_held_in_a_slot` |

## 4. Shown red

The invariant fails against each of these bugs, injected for one queue run into the production code
and removed again by the same run (Task 33 report):

| Injected bug | Where | Caught by | Queue job (`ro-game::anti_dupe`) |
|---|---|---|---|
| An Exchange applied before its commit | `Instance::try_start_item_txn` | invariant 3; 6 of 7 tests red | `20261214165926476-t33-mut1-apply-before-commit` |
| One committed Exchange applied twice | `Instance::settle_item_txn` | invariant 3 (a gold pick-up credited twice; a second application of an item change does not fit and is not applied); `drop_and_pick_up_…` red | `20261214170011567-t33-mut2-double-apply` |
| A moved item left in its old slot as well (a serial in two places) | `Inventory::step` (`ItemOp::Move`) | invariant 2; 5 of 7 tests red | `20261214170118510-t33-mut3-serial-in-two-places` |
| Gold added without its log row | `ItemTxn::to_record` | invariant 4 (per commit); 6 of 7 tests red | `20261214165835084-t33-mut4-gold-without-log-row` |
| A pick-up whose player left is never settled (the behaviour before the fix of section 5) | the fix reverted | invariant 5 at the quiet check (`entry … is still claimed`) | `20261214190433487-t33-red2-obs1-revert` |
| The claim released when its player leaves, while the pick-up may still commit | `Instance::keep_pending_pick_ups` | invariant 5 (`entry … given twice`) | `20261214190501954-t33-mut5-release-at-removal` |

## 5. Found and fixed

A pick-up whose player left before its Exchange's answer (the leave's `pending_deadline`, or a
K145 disconnect for another transaction) was never settled: the player took the answer's receiver
with it, so a refusal never offered the entry again and a commit left it `Claimed`. Since the fix
the instance keeps listening (`instance::loot::OrphanPickUp`): a refusal offers the entry again, a
commit or an unknown outcome takes it. Tests: `loot`'s
`a_pick_up_whose_player_left_is_settled_when_its_answer_arrives` (red first; a refusal, a commit,
an unknown outcome and a writer that ends without an answer) and the deterministic cases of
`drop_and_pick_up_…`.

The fix's second round (re-review I-2): a pick-up whose answer was read in the same tick as another
answer that disconnects its player (an unknown outcome, a refused write-behind change) had no
receiver left to keep; it is now an orphan as well, settled by its answer later in the same apply
pass. And the bug-only arm of a committed Exchange that does not fit the inventory now takes the
pick-up's entry before it disconnects the player (re-review m-11; `loot`'s
`a_committed_pick_up_that_does_not_fit_takes_its_entry`).

## 6. Not covered here

- No item is marked `ITEM_FLAG_DUPLICATE`: the registry refuses a second holder instead (Phase 4
  Task 9, `item_instance.md` "Duplicate detection").
- There is no player drop to the ground: the client has no such request (Phase 4 Task 9, `RE.md` Q9-2).
  An item that changes hands keeps its serial; the item core's seam proves that a second insert of it
  is refused by the database's key (`drop_and_pick_up_…`, `two_instances_cannot_hold_one_serial`).
- The gate and the channel change are World transfers; the sim gives the instance the transfer's
  leave (section 1.3).

## 7. Used items kept in memory (K173 (1), K176)

**The rule.** Every used item (K173 (1), widened by K176: whatever an item use or a cast landing
takes, Task 25's landing item: arrows, potions, food, scrolls and self-revive items included) is
taken from its stack in memory at the landing's apply and no persistence job is queued for it
(`Instance::try_keep_consume`); the pieces wait in the player's ledger (`item::ConsumeLedger`), one
entry per stack and slot. The exceptions stay queued Consumes (written behind, section 2): the
revive stones taken when a skill revive is accepted, the reset item, the gate cost and the repair
cost. They reach the database in one of two ways, each as a relative
decrement that never takes more than the stack holds:
- **Carried.** An item transaction of any class that touches the slot of an entry (a move, a split,
  a sort, an equip, a sale, a purchase or a pick-up into the slot an emptied stack left, the gate's,
  a repair's, a revive stone's or a reset item's Consume) takes the entry and writes it first in its
  own database transaction (`ItemTxnRecord::carried`, applied before its ops; a stack that holds
  fewer pieces refuses the whole transaction). A commit ends the entry; a refusal or a drop gives it
  back to the ledger; an unknown outcome leaves it to the database (K145: the player is
  disconnected and loads what the database decided).
- **Saved.** Every character save (the periodic one, the level-up's, the final save of a logout, a
  zone transfer, a disconnect or a K145 kick) takes the whole ledger (`CharacterSnapshot::
  item_decrements`), written in the save's transaction after the durations; a decrement that does not
  fit (the stack is not at its slot, or holds fewer pieces) is skipped and logged. A snapshot the
  queue refuses gives its entries back; a snapshot the queue replaces (coalesced, a failed one a
  newer save supersedes, one a final save drops) hands its decrements on to the newer save, summed
  per stack; a save whose commit failed in transport (`DbError::CommitUnknown`: the connection
  broke, so it may have committed) is retried without its decrements, so no use is written twice; a
  commit the database itself rejected (`DbError::Query`) committed nothing and is retried whole.

**Proof line.** The database never holds fewer pieces than memory plus the ledger, and never more
than that plus the uses a crash forgot: (1) memory takes the pieces before any write, and every
write only takes pieces (a relative decrement, refused or skipped when the stack holds fewer), so a
write can never give pieces back; (2) an entry's slot is the stack's place in the database at the
moment it is written: an item moves only by a transaction, a transaction that moves it touches its
slot and carries the entry first, whatever enters an emptied stack's slot touches it too, and a
pending Exchange locks every slot it touches, carried ones included, so nothing uses or enters them
until its answer; the writer keeps the character's order, so the entry is written after every job
that placed the stack and before every job that moves it or fills its slot; (3) an entry is written
at most once: it leaves the ledger when a job takes it, comes back only when the database certainly
holds none of it (a refusal before the commit, a drop, a queue that refused the snapshot), and a save
whose commit outcome is unknown is retried without it; (4) so a sale or a trade of a partly used
stack meets the stack as memory holds it (its own condition, a delete of exactly the pieces or a
conditional amount, follows the carried decrement in the same transaction), and an emptied stack's
row is gone before a new item takes its slot, which therefore is never decremented. Losing entries
(a crash, a lost instance without a final save, a save the writer drops after a permanent error or
at the drain deadline, a write-behind refusal answered after its player left) leaves the database
above memory: the uses come back at the next load, the rollback K173 (1) accepts, never a dupe.

**While the player stays** (fix round 1 M-3). After such a loss the player stays connected with
memory below the database until its next login: a later decrement of that stack still fits (the
database holds more), but an item entering the slot of a stack memory emptied is refused, because
the database still holds the old row there (`the slot holds another item`; an Exchange is refused
and changes nothing, a write-behind change disconnects the player, K145). Any other operation whose
condition is the amount of the under-counted stack is refused the same way, because memory and the
database disagree on that amount (K173 re-review m-2): a sale's `Delete { amount }` or
`SetAmount { from }` (the Exchange is refused), and a split's or a merge's `SetAmount` (the
write-behind change is refused, then K145 disconnects the player). The next login loads the
database's state. Nothing is duplicated; the window is a rollback of those uses only.

**Tests.** Besides the suite above (section 1.3; invariants 3, 4 and the quiet check):
- `ro-game::item::consumed` (unit): one entry per stack, the touched slots only, a refusal gives back
  and a commit or an unknown outcome does not, a save takes everything and a refused one gives it
  back, one serial in two places keeps two entries;
- `item_txn`: `a_consumables_use_is_kept_in_memory_and_queues_no_job`,
  `an_item_transaction_carries_the_pieces_used_from_the_stacks_it_touches` (an Exchange's sale, a
  Rearrange's move, a queued Consume of the stack; a purchase elsewhere carries nothing),
  `an_emptied_stack_is_carried_by_the_purchase_into_its_slot`,
  `a_refused_exchange_gives_its_carried_pieces_back_to_the_next_write` (the stack is locked while
  the sale waits; the next move carries the given-back pieces and the uses made since),
  `uses_while_the_database_is_unreachable_stay_one_entry_per_stack`,
  `an_exchange_the_queue_refuses_gives_its_carried_pieces_back`,
  `a_write_behind_change_the_queue_refuses_gives_its_carried_pieces_back`;
- `save`: `consumed_pieces_are_written_by_the_saves_never_per_use` (the periodic save, then the final
  save of a logout, a zone transfer, a disconnect and a kick, each before the next login loads),
  `a_lost_instance_gives_back_the_unwritten_uses_and_lands_each_write_whole`,
  `an_unknown_outcome_leaves_the_carried_uses_to_the_database_and_the_final_save_writes_the_rest`
  (K145: the carried uses are not written again, the final save writes the later ones),
  `a_snapshot_the_queue_refuses_gives_its_uses_back_to_the_next_save`,
  `a_sale_queued_behind_a_held_save_meets_the_stack_as_memory_holds_it` (the save held by the
  database, the sale of the partly used stack waits behind it, commits, and the database ends equal
  to memory);
- `persist`: `replaced_snapshots_hand_their_decrements_on_one_per_stack` (an unreachable database:
  a failed, a coalesced and a dropped snapshot; one decrement per stack is written),
  `a_save_whose_commit_failed_is_retried_without_its_decrements`;
- `ro-db` (unit): `only_a_transport_failure_of_a_commit_is_unknown`,
  `a_commit_whose_outcome_is_unknown_is_classified_like_its_driver_error`;
- `ro-db`: `item_repo` (db) `a_transaction_writes_its_carried_decrements_first`,
  `a_save_writes_its_decrements_and_skips_one_that_does_not_fit`; `repo_memory`
  `memory_carried_and_saved_decrements_follow_the_postgres_repository`.

Shown red (mutation checks, each injected for one queue run and reverted): see the K173 report
(`.superpowers/sdd/2026-12-11-phase-3-combat/k173-report.md`).
