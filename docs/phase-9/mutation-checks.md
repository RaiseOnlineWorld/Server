# Mutation checks of the market and crash-safety guards (P9-427, P9-526)

Every anti-dupe guard gets a mutation check (Phase 6 Global Constraints and Task 15; Phase 8 Task 11): the
guard is broken on purpose, and at least one named test must turn red. A guard whose mutant stays green has
no test, which is a finding.

**State (2026-12-27): M1 to M4 ran in p9-mut2 on the gate head `6bf4b1c7c`; M5 hung the run (a mutant made a test wait
forever), so the runner got a limit per test run (`killed (hang)`) and a `-From` entry; p9-mut3 ran M5 to the end with
four "no build" verdicts that were the runner's own misreading of an exit code (fixed in `6ec5e7906`). p9-mut4 ran those
four again and M3 and M4 on the migrated scratch database: M6, M7, C7 killed; M3, M4 survived (now killed by a test of the
write's own guard); p9-mut5 ran M3 and M4 again on `501e901dd`: both killed. Every mutant now has a verdict: none
survives except M12, an equivalent mutant (explained in its row).**
Before that: listed, not run. K383 runs tests only on `phase-9-ahead`, in the controller's batches. The list is
`docs/phase-9/mutation-checks.json`; the runner is `scripts/mutation-check.ps1` (one queue job, which needs
`RO_TEST_DB_URL` for the `ro-db` runs). Its report (`tmp/mutation-check.md`) replaces the "Result" column
below once it ran.

## How a check runs

For each entry the runner replaces the guard's text in its file (the text must occur exactly once, or the
entry is "stale"), runs the named test targets, and restores the file with `git checkout`. Verdicts:
"killed" (a test went red: the guard is tested), "SURVIVED" (every run green: a finding), "no build" (the
mutant does not compile: the entry must be rewritten). A mutant of a `sqlx::query!` text builds against the
live test database, since the offline data has no entry for it.

## P9-427: the market (Phase 6 Task 15, audit C-1)

The plan's three ("remove the amount condition, the settle on failure and the box capacity check") and the
five of the T15/T16a report ("drop the slot booking; let `keys` name only the buyer; skip `set_duration`; drop
the `stall_list_seen` test; drop the stall number in `sale_done`"). The amount condition and `set_duration`
exist twice, in the Postgres and in the in-memory repository, and each gets its own mutant.

| Mutation | Guard | Expected red | Result |
|---|---|---|---|
| P9-427-M1 | Postgres purchase check: no more pieces than are left (`market/rows.rs`) | `ro-db::market_repo` | **SURVIVED** in p9-mut2; now killed: `market_repo` `a_record_that_does_not_fit_changes_nothing` requires the purchase check's own refusal for one piece too many, and the SQL guard of `lower()` has its own text (`PIECES_MOVED`), so the two guards are told apart (P9-548; checked locally with the mutant) |
| P9-427-M2 | the same check in memory (`memory/market.rs`) | `ro-game::anti_dupe` market, `ro-game::social` market | **SURVIVED** in p9-mut2; now killed by the same test in memory (`..._in_memory`, P9-549; checked locally with the mutant) |
| P9-427-M3 | the last piece deletes the listing only while exactly that many are left (SQL `DELETE ... AND amount_left = $2`) | `ro-db::market_repo` | **SURVIVED** in p9-mut4 (built on the scratch database): under the row lock the purchase check refuses a stale sale before the write, so no step reaches the guard. Now killed: `market_repo` `a_write_that_read_another_number_of_pieces_touches_nothing` calls the write as a sale that read another number (test-support entry `lower_for_test`); the mutant deletes the row (checked locally against it). **p9-mut5 (`501e901dd`): killed** by that test |
| P9-427-M4 | a part sale lowers the listing only while more are left (SQL `UPDATE ... AND amount_left > $2`) | `ro-db::market_repo` | **SURVIVED** in p9-mut4, as M3; now killed by the same test: the mutant runs the update into the `market_listing_amount_check` constraint (checked locally). **p9-mut5 (`501e901dd`): killed** by that test |
| P9-427-M5 | settle on failure: an unknown outcome makes the owner read its objects again (`social/actor.rs`) | `ro-game::anti_dupe` market (owner's memory against the database) | killed (hang) (p9-mut3): `anti_dupe::market::a_purchase_at_a_merchant_is_whole_or_nothing_however_it_ends`, `anti_dupe::market::market_never_duplicates_under_faults`, `social (hang)`: the mutant made the social run wait forever |
| P9-427-M6 | box capacity at a purchase into the box (`market/judge.rs`) | `ro-game::social`, `ro-game::trade` (box full) | killed (p9-mut4): `social::market::the_box_is_booked_before_it_is_needed` |
| P9-427-M7 | slot booking of listed goods and open orders (`market/shelf.rs` `box_room`) | `ro-game::social`, `ro-game::trade`, `ro-game::anti_dupe` market | killed (p9-mut4): `social::market::the_box_is_booked_before_it_is_needed` |
| P9-427-M8 | a purchase holds the buyer and the owner (`market/mod.rs` `keys`) | `ro-game::anti_dupe` market | killed (p9-mut3): `anti_dupe::market::a_purchase_at_a_merchant_is_whole_or_nothing_however_it_ends`, `anti_dupe::market::market_never_duplicates_under_faults`, `social::market::a_purchase_moves_everything_once_however_it_ends`, `social::market::buyer_and_cancel_race`, `social::market::orders::an_order_is_sold_once_beside_its_owner_taking_it_back`, `social::market::two_buyers_race_for_the_last_piece` |
| P9-427-M9 | the Postgres listing writes memory's duration first (`market/commit.rs`) | `ro-db::market_repo` `goods_keep_the_duration_memory_knows` | killed (p9-mut3): `market_repo::goods_keep_the_duration_memory_knows` |
| P9-427-M10 | the in-memory listing writes memory's duration first | `goods_keep_the_duration_memory_knows_in_memory`, `ro-game::social` `a_used_item_does_not_come_back_as_new` | killed (p9-mut3): `market_repo::goods_keep_the_duration_memory_knows_in_memory`, `social::market::a_used_item_does_not_come_back_as_new` |
| P9-427-M11 | a stall purchase needs the acknowledged list (`instance/stall/sale.rs` `stall_list_seen`) | `ro-game::trade` | killed (p9-mut3): `trade::stall::an_older_list_buys_nothing` |
| P9-427-M12 | a committed sale changes only its own stall (`sale_done`) | `ro-game::trade`, `ro-game::anti_dupe` stall | **SURVIVED** in p9-mut4, an equivalent mutant: open stalls are keyed by their owner, and an owner busy with a sale cannot open a new stall (`an_old_sale_does_not_touch_a_new_stall` shows it), so when the sale ends the owner's stall is the sale's or none; the id check guards a state the busy rule already rules out. Killing it needs a mutant of both guards, or an in-crate test of `sale_done` with a forged stall |

## P9-526: the crash tests (Phase 8 Task 11)

The guards the tests of `docs/phase-8/crash-safety.md` protect, and the bound of G-P8-27.

| Mutation | Guard | Expected red | Result |
|---|---|---|---|
| P9-526-C1 | two panics over one character hold it back (`world/hold.rs`) | `ro-game::world` `a_character_that_panics_its_instance_is_held_back`, `ro-game::save` crash | killed (p9-mut3): `world::a_character_that_panics_its_instance_is_held_back`, `save::crash::a_character_that_panics_its_instance_twice_is_refused` |
| P9-526-C2 | a held character is refused at its entry (`may_enter`) | the same | killed (p9-mut3): `world::a_character_that_panics_its_instance_is_held_back`, `save::crash::a_character_that_panics_its_instance_twice_is_refused` |
| P9-526-C3 | exchanges are refused while the writer's last attempt failed (`is_degraded`) | `ro-game::save` `a_database_outage_refuses_exchanges_and_saves_later`, `ro-game::persist` | killed (p9-mut3): `save::crash::a_database_outage_refuses_exchanges_and_saves_later`, `persist::an_item_transaction_keeps_its_place_among_the_saves_of_its_character`, `persist::outage::a_database_that_hangs_is_a_stall`, `persist::outage::a_fence_does_not_end_an_outage`, `persist::outage::a_save_without_an_answer_is_retried_without_its_decrements_after_the_save_limit`, `persist::outage::an_item_transaction_without_an_answer_ends_as_unknown_at_the_save_limit` |
| P9-526-C4 | a fence never ends an outage (`persist/writer/task.rs`) | `ro-game::persist` `outage::a_fence_does_not_end_an_outage` | killed (p9-mut3): `persist::outage::a_fence_does_not_end_an_outage` |
| P9-526-C5 | a job without an answer ends at `save_limit_s` (G-P8-26) | `ro-game::persist` `outage::a_database_that_hangs_is_a_stall` and the save-limit cases | killed (p9-mut3): `persist::outage::a_save_without_an_answer_is_retried_without_its_decrements_after_the_save_limit`, `persist::outage::a_database_that_hangs_is_a_stall`, `persist::outage::an_item_transaction_without_an_answer_ends_as_unknown_at_the_save_limit` |
| P9-526-C6 | a stored item the content does not know is kept aside (G-P4-16) | `ro-game::save` `an_unknown_stored_item_does_not_shut_its_owner_out` | killed (p9-mut3): `save::crash::an_unknown_stored_item_does_not_shut_its_owner_out` |
| P9-526-C7 | zone and channel changes are refused in an outage (G-P8-29, `world/travel.rs`) | `ro-game::transfer` outage, `ro-game::gate`, `ro-game::channel_change` | killed (p9-mut4): the four `transfer::outage` tests |
| P9-526-C8 | `queue_capacity` bounds the writer's own queues (G-P8-27) | `ro-game::persist` `the_writer_takes_no_more_than_queue_capacity_jobs_into_its_own_queues` | killed (p9-mut3): `persist::the_writer_takes_no_more_than_queue_capacity_jobs_into_its_own_queues` |

The kill sum over every store (G-P8-73) is an invariant test, not a guard: its own vacuum guards (every
store holds something, the delivery and the clan payment wait at the kill) keep it from passing empty.
