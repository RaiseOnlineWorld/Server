# Crash safety (Phase 8 Task 11)

What a player can lose when something fails, why nothing is ever doubled, and the test that proves each
line. Spec §11.4, R-ARCH-10, K41, K171, K176, K234 (3). The rules of the item transactions themselves are
in `docs/phase-3/anti-dupe.md`; this page is about the failures around them.

**State: written ahead (K225). No test on this page has been built or run yet.**

## 1. The process is killed

| What the player did | Killed while the write waits in the queue | Killed after the commit |
|---|---|---|
| Buy, sell, pick up, trade, bank, upgrade, item service, craft, shop order | nothing happened: gold and items are as before, the order still waits | everything happened, also when the player never saw the answer |
| Move, equip, split, sort | the item is where it was | the item is where it was put |
| Use a potion, scroll or arrow; wear of the gear | comes back, unless a save was written since | not applicable: written with the next save |
| Position, level, experience, points, skills, buffs | as of the last save | not applicable |

**At most lost:** `save_interval_s` (60 s) plus the time the last save waited in the queue.
**Doubled:** nothing. A transaction is whole or absent; a use is given back, never taken twice.

Tests: `ro-game::anti_dupe` `crash::a_kill_at_any_step_leaves_the_whole_action_or_nothing_of_it` (nine
actions, four moments each), `crash::an_action_done_again_after_a_kill_counts_once`; `ro-game::persist`
`outage::a_killed_server_loses_at_most_one_save_interval_and_its_queue_wait`; `ro-server::crash_safety`
`a_killed_server_starts_again_from_the_last_save`. Quest rewards join with their transaction (Phase 5).

## 2. One instance panics

Only its players are disconnected; each falls back to its last save, as in section 1, after every item
transaction the instance had queued. The other instances run on.

If the instance was handling the same character at two panics within 30 minutes, that character is
**held back**: World refuses its selection and its entry until a GM releases it or the server restarts.
The admin commands are `held_characters` and `release_character <character>` (loopback only). A panic
outside the work for one character holds nobody back.

Tests: `ro-game::save` `crash::a_panicking_instance_leaves_the_others_running`,
`crash::a_character_that_panics_its_instance_twice_is_refused`,
`crash::a_panic_over_nobody_holds_nobody_back`; `ro-game::world`
`a_character_that_panics_its_instance_is_held_back`.

A stored item the content does not know no longer shuts its owner out (G-P4-16): it is left out of the
game, reported at `error`, and its row stays.
Test: `crash::an_unknown_stored_item_does_not_shut_its_owner_out`.

## 3. The database

The clock of an outage is **how long work has waited without an answer of the database**
(`PersistHandle::stalled_for`, gauge `ro_persist_stalled_seconds`). Gone, hanging and full look the same;
a server where nothing waits is never in an outage.

| After | What happens | Setting |
|---|---|---|
| the first failed attempt | trades, purchases and the like are refused; play goes on in memory; zone and channel changes are refused with a banner to the player (G-P8-29) | none |
| 60 s | `/login` and `/select-character` are refused; notice to everybody; zone and channel changes are refused (also when no attempt failed: a hanging database) | `[outage] no_login_after_s` |
| 290 s | last notice | 10 s before the next line |
| 300 s | every player leaves in the ordinary way; the final saves wait in the queue | `[outage] move_out_after_s` |
| the first answer | the logins open; a player still in the game stays; notice | none |

The process never stops by itself for an outage. A player that was moved out enters again only after its
final save is written, so it finds what it left.

**Travel (G-P8-29).** An issued zone or channel change ends the old zone with a final save, and the
destination admits the player only after it is written; in an outage the client would wait at "Teleport
Wait" until the database is back. So the outage rule tells World (a message, on every change) while the
logins are closed or the writer's last attempt failed, and World refuses every move before it reserves a
seat, draws a TeleportHash or starts the channel change's cooldown (`world/travel.rs`). The player stays
and gets the banner `outage::NOTICE_NO_TRAVEL`; a gate is also answered with s2c 0x38 `[Err-11]`, as
World's other refusals of a gate, a channel change with nothing (no refusal message of it is known). A
move issued before the outage began still waits at "Teleport Wait" until its final save is written, and is
not undone (K387); when travel closes, its player gets the busy notice `outage::NOTICE_MOVE_WAITS` once
(guessed). s2c 0x38 keeps reason 11. Tests: `ro-game::transfer` `outage::*` (with
`a_move_issued_before_the_outage_waits_and_its_player_gets_the_busy_notice`); `gate` `a_gate_refused_for_a_database_outage_ends_the_wait_and_costs_nothing`;
`channel_change` `a_refusal_for_a_database_outage_ends_the_change`; `ro_server::outage`
`travel_closes_with_the_logins_or_a_failed_write`.

| Case | At most lost | Test |
|---|---|---|
| Gone, then back | nothing | `ro-server::crash_safety` `a_long_outage_stops_logins_and_then_sends_players_out`, `a_short_outage_leaves_the_players_in_the_game`; `ro-game::persist` `outage::the_saves_of_an_outage_are_written_when_the_database_returns` |
| Gone, and the process dies too | the time since the last save before the outage; at most about five minutes of play more than in section 1 | `ro_server::outage` (the rule, second by second) |
| Hanging | as gone, once it answers; after `persistence.save_limit_s` (120 s) a job without an answer ends as an unknown outcome: an item transaction is answered as unknown (the player is disconnected), a save is tried again without its decrements, and exchanges are refused | `outage::a_database_that_hangs_is_a_stall`, `an_item_transaction_without_an_answer_ends_as_unknown_at_the_save_limit`, `a_save_without_an_answer_is_retried_without_its_decrements_after_the_save_limit`, `a_save_that_answers_within_the_save_limit_is_unaffected` |
| Full, read-only, refusing the login, dropped | as gone: the writer retries | `ro_db::error` `sqlstates_by_failure_kind` |
| The connection breaks at the COMMIT | nothing; for an item transaction the player is disconnected and enters with what the database decided | `a_commit_the_server_shut_down_on_is_unknown`; `persist` `an_item_transaction_whose_commit_outcome_is_unknown_is_never_run_again` |
| Back with an older state | what the older state lacks; see gap 5 | `outage::a_database_back_with_an_older_state_refuses_what_it_does_not_hold` |
| Lost answer then final save | nothing | `ro-game` `save::crash::an_unknown_outcome_followed_by_the_final_save_keeps_the_committed_state` (written, unbuilt) |
| First failed write | exchanges refused, saves wait | `ro-game` `save::crash::a_database_outage_refuses_exchanges_and_saves_later` (written, unbuilt) |

## 4. A shutdown that takes too long

The drain ends at `drain_deadline_s` (30 s). Every save committed by then is stored; every other character
is named at `error` and counted, and loses what section 1 says. No save is both. A player with a pending
exchange no longer holds its instance back beyond the 10 s the instance gets (`shutdown::leave_wait`).

An instance that does not stop within those 10 s may stop later, while the drain still writes, and queue
its final saves then. Its players are named after the drain, by the writer's report
(`PersistHandle::drain_report`): a player whose final save the writer committed once the drain was asked
for is not named; a player the writer named itself is not named twice (G-P8-28). The drain is asked for
as soon as the instances are given up, and World lists the players meanwhile.

Tests: `outage::a_drain_that_is_too_slow_stores_what_it_reports`,
`outage::the_drain_reports_the_final_saves_it_wrote_and_the_characters_it_did_not`,
`outage::a_drain_without_a_final_save_reports_none`; `ro-server::shutdown`
`a_player_of_a_stuck_instance_whose_final_save_was_written_is_not_named`,
`every_player_of_a_stuck_instance_without_a_written_save_is_named`; `ro-server::crash_safety`
`a_shutdown_in_an_outage_saves_when_the_database_returns_in_time`; `shutdown`
`a_leaving_player_never_outwaits_the_stop_of_its_instance`; and those of Phase 1 in `ro-server::wiring`.

## 5. Gaps found by reading the code

Fixed here, each with a test:

1. A fence job (the leave of a player its instance lost) writes nothing, but its end counted as an answer
   of the database: exchanges were accepted again in the middle of an outage.
2. A standby (25006), a refused login (class 28), a dropped database (3D000, 57P04) and a disk error (class
   58) were permanent failures: the writer dropped every save it tried.
3. The COMMIT of a character save that the server answered with its own shutdown (57P01) counted as
   rejected and was run again. If it had committed, the pieces used were taken from the player twice.
   Item transactions were safe already: every error of their commit is an unknown outcome.
4. A player with a pending exchange kept its instance up to 30 s at a shutdown, which gives up after 10 s:
   its final save was lost.
7. **A save that hangs has no time limit** (G-P8-26). The statements of everything else have one of 60 s
   (`PoolSettings::for_server`); the writer's connections have none on purpose, since a statement given up
   with 57014 counts as contended, and after five of them the save is dropped. The writer now races each job
   against `persistence.save_limit_s` (120 s). A job without an answer by then may have committed, so it ends
   as an unknown outcome, never as "failed" or "not committed": an item transaction or a trade is answered
   `OutcomeUnknown` and never run again (K145: the player is disconnected and enters with what the database
   decided); a save is tried again without its item decrements (K173 (1)), with the backoff of an
   unreachable database, never capped. Metric `ro_persist_failures_total{kind="timed_out"}`.
8. While a statement hangs, `is_degraded` was false, so exchanges were accepted for as long as it hung
   (G-P8-27). A job that reaches the save limit now notes the outage, so exchanges are accepted at most for
   the limit; the stall goes on, so the outage rule still counts from the first wait.
13. At a shutdown, every player of an instance that did not stop in time was named as not saved, also one
    whose final save the writer committed after the instance stopped late (G-P8-28). The writer's report
    of the drain is now the authority (section 4). A final save committed in the instants between the
    10 s and the drain request is still named (on the safe side).

Open:

5. **Older state after a restore.** Items and gold are safe, but a save writes level and experience as
   memory holds them. Experience paid for with an item the older state still has would be kept beside the
   item. The points are no longer part of it: since Phase 6 a save adds what was earned as a difference
   (`CharacterSnapshot::points`), so the older state keeps its own points plus what was earned since the
   last save. The restore runbook (T7) must stop the server first; nothing in the code can tell.
6. **A closed channel is not opened again** after a panic. Until a restart its zone has one channel less;
   with one channel only, nobody of that zone can enter.
9. `queue_capacity` bounds the channel, not the writer's own queues, which take over the channel between two
   attempts. In an outage they grow by what the players do; the five minutes bound them now.
10. ~~A panic while an effect is applied is not yet assigned to its character.~~ Written, unbuilt (closed
    after a green run; G-P8-30): the loop of `apply` marks every effect with the character it is about
    (`instance/tick/concerns.rs`: one player, the acting one of two units, the character of an input;
    a view, a trade of two and the monsters name nobody), and `admit`, `udp_datagram` and
    `settle_item_txn` mark their character themselves. The supervisor's panic line names the character
    (`character_id`). Tests `ro-game::save` `crash::{a_panic_while_a_join_is_applied_names_the_character,
    a_panic_while_an_effect_is_applied_names_its_character,
    a_panic_while_an_item_answer_is_applied_names_the_character}`, unit tests in `concerns.rs`.
11. Two tasks nobody watches go on after a panic (fixed at the join): the rule for outages starts anew
    (`ro_server::outage`), the chat drops the one command (`ro_social_chat_panics_total`).
12. The drop-cap counters start at zero after a restart (G-P3-125). No cap is set today. Pinned by
    `ro-game::world` `a_drop_cap_after_a_restart_starts_at_zero`.

## 6. The save trial

Before players are let in (`self_check`, step 6 of [the deployment](../tools/deployment.md)), the server
loads the character that played last, saves it, loads it again and compares (`ro_db::try_character_save`,
`crates/ro-db/src/save_trial.rs`). Everything runs inside a transaction that is never committed.

**The points take their own path.** Since Phase 6 the snapshot's UPDATE no longer writes `loyalty`,
`loyalty_monthly` or the action points: a save adds what the character earned as a difference
(`CharacterSnapshot::points`, `PointDelta`), and the persistence queue keeps a difference in exactly one save
(`strip_head_differences`). So the trial saves twice with one point of each kind earned, in the period of
the stored game day (a character without one gets the day it was created), and expects the stored values
plus two, and the day. A points save that writes nothing, writes the difference as the value, or writes
it once fails the trial. An action point is taken off instead where two more would not fit.

Tests: `ro-db::roles` `the_save_trial_keeps_nothing`, `the_save_trial_keeps_no_points` (with and without a
stored game day, the values exactly as before), `the_save_trial_finds_a_points_save_that_does_not_add` (a
trigger keeps `loyalty`, `loyalty_monthly` or `action_points`, or stores only the difference; the same
character passes before it), `the_save_trial_finds_a_database_that_cannot_save`. The queue's own part is
`ro-game::persist`'s.
