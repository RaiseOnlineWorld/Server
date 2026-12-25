# Phase 5 acceptance report

Written on 2026-12-25 by hand from the plan, the git history, the test queue's job records and the [closing scan](closing-scan.md). There is no `phase5-acceptance` script; the numbers come from the test queue. Every commit named here exists and is in `phase-5-ahead` (`git cat-file -t`, `git merge-base --is-ancestor`).

Commit: `phase-5-ahead` b50c353d5. Criteria: [the plan](../superpowers/plans/2026-12-22-phase-5-quest.md), section "Acceptance" and Tasks 21, 22; decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md) (K213 to K319; K317 to K319 are recorded on `phase-4-item`, 049cb66b1).

**Result: closes by K317** once the closing run is green, the close audit is in the Phase 9 list and the privacy scan and the guide-rows check show nothing; it does not wait for the play test (T20). Then the controller merges it into `main`, pushes without asking (K296) and merges it into every later `phase-N-ahead`.

**Closing run:** p5-close, `-Scope all,full` (K314). The first job, 20261225104242132-p5-close, ended after 266 s with exit 1 in its sqlx-prepare compile step (`ro-game` tests `regen` and `anti_dupe` did not compile; the log shows no compiler message). The job 20261225104727166-p5-close runs it again.
- **Result: green but for one stale assertion and two environment reds (K333: none blocks the close).** The second job, 20261225104727166-p5-close, ran on b50c353d5 (no generated or offline-data change to commit): fmt, the sqlx offline check, clippy, the category guard (5657 tests, each in one category), deny, `ro-codegen validate` and `check`, `ro-import check-mappings`, the uexport build and tests and the CI-script tests are green; `all` ran 5648 tests, 5647 passed; `full` ran 30, 29 passed; the Python tests are green. The reds:
  - `ro-skill-matrix::matrix` `the_matrix_holds_every_skill_and_shows_the_known_gaps`: a stale assertion (the Repair Hammer row is built since K222, c8672a852, and reads `Implemented`); fixed in 7c21e2115 and checked alone by the job p5-matrix.
  - `ro-gamedb::export` `the_client_database_deciphers_as_the_peers_tool_does` (`full`) and the `ro-uexport` full test (the zone files of `L_AbondenersCaveDungeon` differ from a re-export): environment reds. The installed client was updated to 17.0.1 around 12:50 (K321 holds it back), so the client paks read by the full tests are newer than the 17.0.0 copies they compare with. Follow-up for Phase 8: pin the full tests to a 17.0.0 copy of the client, or adopt 17.0.1 under K321.

| # | Acceptance line of the plan | Result | Key numbers |
|---|---|---|---|
| 1 | All rows `implemented` with a test (K112); three built and never sent | **partly** | 48 rows (46 planned + `AddInfoLogWindow`, `Client_CraftingProcessSpeedChange`): 45 implemented, 3 `none`, all 48 with a test marker. The three streaming rows are never sent on purpose and wait for the `never_sent` key of Phase 8 Task 2 (P5-C1); `closed_phase` stays 4. `ClinetCoplateAcceptQuest`, `ClinetPartyInviteUI`, `OpenClinetPlayerSkillQuest` built and never sent (b3a22149e) |
| 2 | `all_quests` runs 727 of 727, each through its Lua entry | ✅ in the batches | `ro-server::all_quests` (`QUESTS = 727`), `all_quests_17` for the 853 quests of 17.0.0 |
| 3 | Every "finished stays finished" line and every unlock line has its test, seen red once | **not proven here** | the tests exist (T8, T16 below); a record that each was seen red once was not found by this report |
| 4 | CI `all` and `full` green on the integration branch | ✅ but for the three reds above (one stale assertion, fixed; two environment reds, Phase 8) | 5647 of 5648 `all`, 29 of 30 `full` |
| 5 | The anti-dupe suite covers turn-in, rune, delivery accept, skill quest, slot teleport, wheel and gathering; each guard mutation-checked | **partly** | `quest_paths_never_duplicate_under_faults`, `every_quest_path_is_whole_or_nothing_however_it_ends`, `the_wheel_turns_once_per_wait_whatever_its_writer_does` (open-a4, a234c7da4); gathering in `anti_dupe/professions.rs`. The mutation check of each guard is not recorded |
| 6 | 100 players send quest requests in one tick, within the scripts' budget | ✅ | `a_hundred_players_accept_and_turn_in_in_one_tick` (3c3e74f1b) |
| 7 | The in-game list has passed | **open** | not played; K317 closes without it (P5-C3) |
| 8 | The closing scan is entered into the Phase 6 plan; the gate report is approved | **partly** | the scan is written; its P5-C lines still have to be entered in the owner plans; K317 replaces the approval |

## Pushes

None yet for Phase 5. The push follows the closing run and the close audit (K296, K317).

## Done

**Per task.** The evidence is the merge or commit that brought the task into `phase-5-ahead`, and test names that exist in the tree. The branches written ahead were built and proven in the batches below.

| Task | What | Evidence |
|---|---|---|
| T1 | Phase 4 carry-over and the Phase 5 catalog; the 23 P4-C lines of the Phase 4 audit | 3957d6b9e (t1-catalog); audit merges f7ba83674, ac556130e, 9304050ca, 6cb3abdc7; the carried table and the guessed register (e6a6c4a4b, 2ac836666) |
| T1c | the server serves client 17.0.0; the old/new comparison page; old drop slots deleted (K308 (2)) | e15f31f96 (switch-17); 6944c6dc4; b707e3848 (524 slots, merged 5cd08f246). The repository move (K272 (2)) is open |
| T2 | quest types and the content loader | fd091035f; `a_monster_placed_under_another_number_counts`, `a_switch_row_offers_the_quest_at_its_npc` |
| T3 | rune socket, tcp 0x40 | 7afe6f400; `each_refusal_has_its_code`, `every_stone_has_its_effect` |
| T4 | `ro-script`, the Luau host | 907e6403d; `io_os_require_and_loadstring_are_absent`, `an_endless_loop_ends_with_timeout`, `globals_of_one_call_are_not_seen_by_the_next` |
| T5 | Haddar 3000 and Hagard 4000 as ordinary zones | aa27aed5e (fa2ca98db); `haddar_is_zone_3000_with_its_level`, `the_lunaskar_gate_leads_to_haddar` |
| T5b | every other map, closed zones | c3dc1957c, f377b92c2; `every_level_boots_with_ground_and_its_spawns`, `a_closed_zone_refuses_a_gate_and_a_teleport`; ground of the new zones b931a778d |
| T5c | Narun Tower and level streaming | e522e1799; `ack_repeats_the_request_id`, `every_floor_has_ground` |
| T6 | monster stats and the Death Valley spawns | aa27aed5e; `every_kill_target_of_a_served_zone_has_stats`, `death_valley_spawns_are_enabled`; official values again 90629faf6; castle monster levels 499d1b148 |
| T7 | party core, 13 rows | 45073d33d; `an_accepted_invite_forms_a_party`, `the_ninth_member_is_refused` |
| T8 | quest log, load and save | e433cb6e9; `counters_survive_a_relog`, `a_snapshot_cannot_reopen_a_completed_quest` |
| T9a | accept rules, abandon, quest lists | 99c6470d5, 8e9cdf5d0, 33bc97e99; `a_finished_quest_cannot_be_taken_again`, `two_accepts_in_one_tick_take_one`; the abandon never skipped by the call limit 2eb867e12 |
| T9b | delivery accept, script items, nation change | a9c3528ab (t9b-t11-turn-in); `a_delivery_quest_gives_its_item_once`; refusal 4 for any character of the account 4d3a5b42f |
| T10 | kill progress and credit | 6a9d7566a (91f31f040); `the_top_damager_counts_not_the_last_hitter` |
| T11 | turn-in and rewards | a9c3528ab; the official answers e2f16b21f, 7262cd0b5; `remote_needs_auto_complete`, `a_full_bag_takes_nothing` |
| T12a | the scripts of the quests, the check tool | a7a117d2c; `tools/quest-scripts` runs in every batch |
| T12b | the script host in the instance | 8b9cd28f2; `every_catalog_quest_is_registered_once`, `a_script_error_refuses_only_its_quest` |
| T13 | repetition, expiry, the daily reset | 6a9d7566a; `a_repeat_opens_exactly_at_its_time`, `the_reset_runs_once_per_day_after_a_restart` |
| T14 | the quest wheel | a9c3528ab; `level_83_cannot_spin`, `an_abandon_counts_as_a_failure`; record and relog tests 85f4327cb |
| T15a | where the quest items come from; Dorion's event NPCs | ea5fcca9b, 4ddb6860a; `every_bring_item_of_a_startable_quest_has_a_source`, `an_event_npc_is_off_and_not_visible` |
| T15b | gathering; recorded points and respawns (K285, K288); profession foods | 2c21def38, b0d53cd79, 43e75d23a, 68e717959, b3da34c47; `two_players_on_the_last_turn_get_one_item`, `the_speed_foods_shorten_a_turn` |
| T16 | skill quests and skill transfer | 8b9cd28f2; open-a2 d1f6cf7cd; `a_skill_opens_once`, `an_opened_skill_can_be_cast_and_a_closed_one_not`; matrix lines dc7047c1a |
| T17 | GM quest operation | 6a9d7566a; `a_player_is_refused`, `counters_are_filled_not_exceeded` |
| T18 | the quest slot teleport, as recorded | 8b9cd28f2, 798dc39d5; `the_cooldown_is_thirty_seconds`, `two_requests_in_one_tick_use_one_scroll` |
| T19 | all quests one by one; the coverage pages | 33af010cf, f3d468b8c, 21edfaf21, e6064a535; `startable_quests_can_be_finished_in_a_served_zone`. [quest-coverage.md](quest-coverage.md): 727 quests, 471 playable, 12 wait, 244 off; [quest-coverage-17.md](quest-coverage-17.md): 853 quests, 427 playable, 414 not offered, 9 wait for a zone, 3 for an event NPC |

**Beside the tasks:**

| Work | Commit |
|---|---|
| The Phase 4 audit fixes P9-301 to P9-328 (`phase-5/audit-g1` to `g4`) | f7ba83674, ac556130e, 9304050ca, 6cb3abdc7 |
| K313: chests with wheel rows open only at the Fortune Teller; (2) every kind with wheel rows | 76acf90e1, 6af7eed7b |
| Stunning Bolt lands at the point its open aimed at (play of 2026-12-25) | ff07d8747 |
| The skill matrix of Phase 4 Task 38a, ported to the engine of Phases 4 and 5 (P4-C32) | 1c386749a |
| The open items `phase-5/open-a1` to `a5` (guessed register, carried lines, comparison page, never-sent records, the 100-player test, the anti-dupe quest paths, the Task 16 tests, G-P5-22) with K313 | 9da616873 |
| The RE follow-up pins F3 to F8 | d56dfe981 |
| Z1 (zone 15000's level in the export selection) and Z2 (Haddar lands in 3000) | 1729ece0f, 9b36f6c58 |
| The quest, party and script rules from the settings (P9-294) | 6d45a7e9b |
| K308 (2): the old drop slots beyond the 17.0.0 lists | b707e3848 |

**The batches** (job records of the test queue; the scopes as the CI summary lines name them):

| Batch | Tree | Result |
|---|---|---|
| p5-batch9b | 109e2d5aa | all green: quick 4,598, db 485, heavy 237, full 30 |
| p5-batch10c | bc33d0b22 | db 487, golden 225, codegen and full 30 green. Quick (4,663) red on five tests, the paid-chance sweep and four audit tests, fixed in ad5234fa4; heavy (240) red on the two skill-matrix tests, settled in batches 11 and 12 |
| p5-batch11 | 9da616873 (base 109e2d5aa) | affected 5,635 of 5,638 green; the three red were the skill matrix's data (`the_committed_matrix_is_current`, `the_matrix_holds_every_skill_and_shows_the_known_gaps`, `the_quest_skills_name_their_skill_quest`), fixed in 55290f511 |
| p5-batch12 | 1f8c99162 (base b06743a4d, `-NoDependents`, K315) | affected 5,648 green; heavy 243 of 244, the monster count of `the_matrix_holds_every_skill_and_shows_the_known_gaps` fixed in 2f3f5b78b; the matrix pages e5880252c |
| p5-close | see "Closing run" above | green but for the three reds named there (K333) |

## Missing

Every item here has an owner; the ids are explained in the [closing scan](closing-scan.md), section 8.

| What | Owner |
|---|---|
| The three streaming rows of Narun Tower as `never_sent`; `closed_phase` to 5 | moved to phase 8 on `phase-5/k320-k326` (K320), joined by Phase 6 (K333); the `never_sent` key is Phase 8 Task 2 (P5-C1) |
| The repository's move to client build 2026-12-17 (K272 (2)) | Phase 6 (K333; built on `phase-5/k320-k326`, which Phase 6 joins) |
| The play test: the Phase 5 in-game list and the Phase 4 play rows (P4-C33, the play parts of P4-C51 and P4-C69); the goldens of T20 | the user, after the close (P5-C3, K317) |
| The 17.0.0 play marks and the new verdicts in the skill matrix (P4-C53) | Phase 9 P9-314 (P5-C4) |
| The inert kinds of the skill matrix | K318, on `phase-6-ahead` |
| R-RUST-12: 31 files over 500 lines | Phase 8 T36 (P5-C5) |
| The observation parts of G-P5-01 to G-P5-07 | the Phase 9 list (P5-C6) |
| The closing marks of the gap rows Phase 5 settled | Phase 8 T33 (P5-C7) |
| T21's three reviewers | the close audit of K317 (Q3) |
| The plan's 93 boxes, U7 and U8, the landing column's approval in its text | the plan, at the close |
| The close audit's findings | the Phase 9 list, when the audit reports |

## To find

- **By a recording** (Phase 9 list): Narun Tower (P9-123); gathering on the official server (P9-124) and with an upgraded tool (P9-264); fishing in Dorion (P9-265); Sevenfold's monsters (P9-266); a series of rune insertions (P9-188); for the gap rows, one quest accepted, finished, cancelled and repeated, a party kill and a daily reset (G-P5-01 to G-P5-04); the 34 Phase 5 rows "to check again (17.0.0)".
- **By the level export:** zone 15000's level `Bdv_MapV001` (P9-334); Narun Tower's floor gates from the export instead of the seed (G-P5-22).
- **By reverse engineering:** the appearance on a nation transfer (P9-071, G-P4-24); what fills the disabled quest hashes (G-P5-06).
- **By the user:** the play of P5-C3, the comparison page (P5-C8), the questions Q2 and Q3 of the closing scan (Q1 is answered by K333).

## Next: Phase 6 (party and clan)

Phase 6 starts only when the user says so. It is written ahead on `phase-6-ahead`, which already holds K318. By K317 Phase 5 is merged into it after the push; its owner takes that merge after the running job, into the next batch. Its first task takes the P5-C lines that name it (P5-C2, and the party casts of the skill matrix).

## User acceptance

Status: **closes by K317** without waiting for T20; the in-game list and the gate wait for the user's play and their questions (Q2 and Q3). The user is told after the push (K296).

- Date: 2026-12-25
- Decision: K317 (Phase 5 closes without waiting for the play test)
