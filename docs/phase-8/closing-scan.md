# Phase 8 closing scan (K215 (3), K379)

Written on 2026-12-26 on `phase-8/close-docs`, which starts at `phase-8-ahead` e2eb57235 (the tree of p8-batch27). This scan only reads files. Nothing was built or run for it.
- The matrix counts come from the page that p8-batch26 generated (44301ec9a).
- The skill matrix counts come from `docs/protocol/skill-matrix.md` at the same commit.
- Where a row is called "done", that repeats what a commit, a test or a green job says; it was not proven again here.

The runs and their results are in the [gate report](acceptance-report.md).

**Rule (K379).** Phase 8 closes like Phase 7 (K378): privacy scans, its squash to `main`, then a merge into Phase 9. It does not wait for a green run, for the Linux steps (Phase 10, K369) or for the open RE and recording rows.
- Every remaining red, gap and carried row goes to Phase 9 as a row. This scan enters them in [the open list](../phase-9/open-list.md) as P9-503 to P9-532 (section 7).
- A row that a later plan owns stays there: the Linux steps belong to Phase 10 (K369, section 8).
- Phase 7's own push (`phase-7/push`) is merged into `phase-8-ahead` after p8-batch27 (K378 (3)). Its lines that name Phase 8 (Phase 7 closing scan, section 7) are entered by Phase 9's intake (P9-520).

## 1. Result

| Source | Rows looked at | Outcome |
|---|---|---|
| Protocol matrix, phase 8 | 399 | 355 implemented and tested, 41 `none`, 3 `stub` (section 2) |
| Tasks of the plan | 36 (Tasks 1 to 36) | 11 done, 22 in part, 1 carried (T32), 2 moved to Phase 10 (T7, T31) (section 3) |
| Plan boxes | 143: 12 ticked, 131 open | the plan ticked few boxes as work landed; section 3 stands for them |
| Gap rows `G-P8-*` | 72 (G-P8-01 to G-P8-73; G-P8-13 became G-P2-26 by K114) | 45 closed (20 struck, 14 built, 11 decided or answered), 19 carried to Phase 9, 8 moved to Phase 10 (section 4) |
| Carried lines of earlier scans | P4-C21 to P4-C39, P6-C1 to P6-C13, P9-411 | section 5 |
| Phase 9 list | 102 rows of phase 8 before this scan: 54 answered, 48 open | section 6 |
| Carried by this scan | P9-503 to P9-532 (30 rows) | section 7 |
| Moved to Phase 10 (K369) | T7, T31, the four drills of T5, T8's numbers | section 8 |
| Questions closed by decisions | K363 to K377 | section 9 |
| Guessed values | 241 rows in `docs/phase-8/guessed-values.md` | approved as a whole (K380; section 10, P9-518 answered) |

## 2. The protocol matrix (K112)

Counted from the totals and the rows of the generated `docs/protocol/implementation-matrix.md` at 44301ec9a. The page still says "Closed phases: 1 to 5"; `closed_phase = 8` is not set (P9-517).

| Phase | Rows | none | stub | implemented | tested | implemented + tested | not in 17.0.0 |
|---|---|---|---|---|---|---|---|
| 8 | 399 | 41 | 3 | 355 | 367 | 355 | 3 |

- Every implemented row of phase 8 carries a test marker. The three rows "not in 17.0.0" are implemented and tested refusals: `multiCastSetMovementMode`, `serverRunMontage` and `serverSetMovementMode`.
- The K363 records (37 after K368) and the K371 records (5) are not counted here: they are phase 9 rows of the matrix (K366 (5)), carried as P9-450 to P9-458 and P9-462 to P9-465.
- **The 44 rows that are not implemented and tested**, by what they need:

| Group | Rows | State | Why not done | Carried as |
|---|---|---|---|---|
| Chat paths never seen (T23) | 16: `tcp:0x27:chat_say_receive`, `chat_yell_receive`, `chat_general_receive`, `chat_clan_receive`, `chat_private_receive`; `ChatAreaMaradon_C.ReloadZoneClinet`, `ChatArea_Base_C.ReloadZoneClinet`; `MMOPlayerController_C.ClientMessage`, `ClientTeamMessage`, `ClientReceiveLocalizedMessage`; `ModularPlayerCharacter_C.GlobalMessageClinet`; `SocialSystemComponent_C.Client_CreateMessage`, `Client_ReceiveLocalMessage`, `Client_ReceiveNetworkMessage`, `Client_ReceivePMMessage`, `Server_CreatePrivateMessage` (c2s) | `none` | Chat travels over Socket.IO (R-08). No decision names the s2c rows as never sent. T28c's typed emote and whisper was not done. `ClientReceiveLocalizedMessage` is in the official recording of 2026-12-22 746 times, so it is sent officially | P9-503 (recording) |
| Records with an `FText` (RE8-1) | 3: `MMOPlayerController_C.ClientWasKicked`, `ClientReturnToMainMenuWithTextReason`, `ModularPlayerCharacter_C.LootError` | `none` | The sent form of an `FText` is not resolved (G-X-01, R-PROTO-1) | P9-504 (RE) |
| Combat records pending a capture (T26b, T26e) | 7: `tcp:0x25:magic_type3_stun_time_damage_actor`, `tcp:0x81:magic_trigger_update_base`, `magic_trigger_clear`, `magic_trigger_execute`, `ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd`, `ClinetMonsterLocation`, `MultiCastWeponDisable` | `none` | Never captured; their moments, type bytes and units are open (`docs/phase-8/pending-combat.md` rows 3, 5, 6, 23 to 26) | P9-505 (recording) |
| `NPC_C` multicasts (T13) | 4: `NPC_C.MultiCastAlanEmiter`, `MultiCastAlanNiagra`, `Multi_PlayMontage`, `Multi_PlaySound` | `none` | 0 calls on the captured monster channels; which multicasts the official server sends is not in the evidence (R3-05) | P9-506 (recording) |
| Loot and item rows (T27) | 3: `ModularPlayerCharacter_C.ReceiveLoot`, `MoveItemFailed`; `MMOPlayerController_C.ServerPlayerRocoItem` (c2s, G-P8-59) | `none` | `ReceiveLoot` was never seen; `MoveItemFailed` has no caller in the build (RE-24) and needs only a decision; what the server gives for a Roco coin is not known | P9-507 (recording, decision) |
| Test calls (T16) | 3: `ModularPlayerCharacter_C.NationChangeTest`, `RaceTest`; `SocialSystemComponent_C.Server_RaceTestCallback` (c2s) | `none` | No decision and no refusal level were given; G-P8-51 (who sees the change) is open | P9-508 (decision) |
| Engine control messages (T14) | 6: `nmt:Failure`, `nmt:SecurityViolation`, `nmt:CloseReason` (`stub`); `nmt:NetGUIDAssign`, `nmt:GameSpecific`, `nmt:DestructionInfo` (`none`) | 3 stub, 3 none | Engine source only. `CloseReason` is in the official recording (3 times, 200 bits) and is not sent at a kick | P9-509 (decision, build) |
| River fishing, new in 17.0.1 | 2: `SocialSystemComponent_C.Client_PossesRiverMessage`, `Server_PossesRiverSlot` (c2s) | `none` | New in the 17.0.1 dump; never recorded; meaning not resolved | P9-510 (RE) |

- **P8-MGATE-3** asked whether a source scan counts as the test of a `never_sent` row. The user postponed it (K370 (3)). It no longer blocks the count: the runtime tests of `phase-8/never-sent-runtime` (37f791e96) put a marker outside `ro-protocol` on all 150 `never_sent` rows. The question itself is carried (P9-511).
- **Skill matrix (K224):** 1,891 skills: 167 `none`, 22 `stub`, 305 implemented, 1,397 tested. The none and stub rows are T26c's (RE8-24, live client) and part of T33's scan over all phases (P9-517).

## 3. Tasks

"Green" means the task's tests passed in p8-batch25 (affected 8,114 of 8,118 with 4 test errors fixed in 6953f094f, heavy 274 of 274, build-2026-12-04 120 of 120). The plan's boxes were mostly left open as work landed. Round 22's survey counted 135 open boxes: 60 done and waiting for a green run, 21 work only, 54 blocked.

| Task | State | Evidence | Open part and where it went |
|---|---|---|---|
| T1 Phase 7 carry-over | part | the conditional rows, the Phase 2 and 3 gap rows and the named candidates checked (round 22, Group 6; three boxes ticked) | the intake of Phase 7's closing scan after the `phase-7/push` merge; the coverage scan rerun by script on the joined catalog; the skill matrix none and stub rows to T26c: P9-520 |
| T2 Refusals as data | done | `ro-codegen` `implementation_matrix/refusals.rs`; `ro-game::refusals` (`every_refused_call_is_counted_and_changes_nothing`); `ro-game/src/refusal_log.rs`; Socket.IO refusals (K376 (3)) | – |
| T3 Per-source limits, login API | done | `ro-util::source_limit`; `ro-login::api` (`an_unknown_name_costs_the_same_work_as_a_wrong_password`, `a_full_hash_queue_refuses_at_once`, `the_source_table_never_grows_past_its_limit`) | the sockets of a real shop window (G-P8-35): Phase 10 (T31) |
| T4 Network and UDP limits | done | `ro-game::endpoint` (`a_flooding_link_does_not_fill_the_instance_queue`, `another_user_id_on_udp_is_refused`), `ro-net-ue` (`a_real_join_stays_under_the_receive_budget`); deviation: a lasting flood keeps its link (plan T4) | the sockets one client holds on each side listener: T28c, P9-524 |
| T5 Database roles, backup, upgrade | part | `ro-db::roles` (`roles_created_after_the_migration_still_get_their_grants`, `every_game_table_has_a_decided_grant`, `the_server_role_can_play`); `scripts/db/`; the economy log purge (K276 (3), `game.purge_economy_log`) | the four drills: Phase 10 (K369) |
| T6 Metrics, dashboards, logs | done | `ro-server::monitoring` (`the_metrics_token_runs_no_command`, `metric_labels_hold_no_personal_data`); `ops/monitoring/`; K275 (2), K376 (1), K377 (1) | – |
| T7 Linux deployment | moved | written parts stay in the tree (`maintenance_opens_no_public_listener`, `production_requires_its_secrets_from_the_environment`, `the_wire_log_starts_a_new_file_each_day`) | Phase 10 (K369) |
| T8 Load inside the process | part | `tools/ro-bench` (`a_scenario_reports_as_many_ticks_as_it_ran`, `the_same_seed_gives_the_same_bytes`); the `tracy` feature (round 22, Group 6) | the first numbers, `save_storm` and the profile: Phase 10 (K369 (1)) |
| T9 Navmesh export | done | `data/navmesh/2026-12-17/` and `data/navmesh/2026-12-23/` (35 levels each); `RoUexport.Tests` `NavExportTests`, `RoUexport.FullTests` `NavMeshFullTests`; loader `ro-content::navmesh` | – |
| T10 Build diff tool | part | `a_changed_handle_is_reported`, `the_report_counts_monsters_without_drops`; `docs/tools/build-diff.md` | the patch-day checklist from the tool's output: P9-527 |
| T11 Crash safety | part | `a_killed_server_loses_at_most_one_save_interval_and_its_queue_wait`, `a_character_that_panics_its_instance_is_held_back`; round 22 Group 1 (d174db7da: `save/crash.rs`, `anti_dupe/crash.rs`, P4-C28) | the mutation checks; G-P8-73 (the kill sum without clan balances, stakes and pending rewards); the rests of G-P8-27 and G-P8-29: P9-526 |
| T12 Web panel, shop rest | done | `ro-login::panel`, `ro-server` `account_panel` (`a_change_during_a_protection_request_keeps_one_password`, `an_order_of_another_account_is_never_shown`, `a_refused_gift_pays_the_giver_once`); K374 (2) game 0560 and K374 (3) | the gift window stays guessed and closes (K373 (1)) |
| T13 `NPC_C` copies | part | `a_player_call_on_an_npc_channel_is_refused`; the copies tagged | 4 multicasts without evidence: P9-506 |
| T14 Engine control messages | part | the count in `docs/phase-8/refusals.md`; `a_client_failure_message_ends_the_link_and_keeps_the_player`; G-P8-49 served | 6 control messages: P9-509 |
| T15 Engine movement | done | `an_engine_move_never_changes_the_position`; `ServerSetSpectatorLocation` an `expected` refusal (K363 (2), `the_spectator_location_of_every_login_is_expected_and_counted`) | G-P2-19 waits for RE8-9: P9-115 |
| T16 Debug leftovers | part | `a_test_call_from_a_gm_changes_nothing`; K372 (1) for `Client_DropTestRequest` | 3 test calls: P9-508 |
| T17 NFT records | done | `a_mint_request_is_answered_and_changes_nothing`; K206 (4), K245 (1), K312 | – |
| T18 Navmesh in the game | part | `ro-game::nav` (`a_monster_walks_around_a_wall`, `a_level_without_a_navmesh_accepts_every_position`), `a_move_off_the_navmesh_is_counted_and_never_refused`; K372 (3) | the height rule (RE8-9), G-P8-40, P8-NAV-3: P9-521; the gate and wander snapping: P9-466, P9-467 (K372 (4), on `phase-9-ahead`); L1 again: Phase 10 |
| T19 Violation policy, punishments | part | `ro-game::violation_policy` (`no_rule_can_ban`, `a_spread_of_refused_moves_does_not_kick`); `punishment_table` (`each_punishment_type_stops_its_system`); jail (`a_jail_escape_outside_the_jail_changes_nothing`); `a_kick_closes_tcp_udp_and_sockets`; K302 (2), K364, K365 (4), K366 (1), (2), K367 | kinds 19 and 23 gated but untested, 27 and 29 without an instance entry, 28 without a Titan War; G-P8-53, G-P8-55: P9-523; P8-BAN-2: P9-515 |
| T20 Client reports, captcha | part | `a_clean_report_is_no_violation`, `the_raw_hardware_id_is_never_stored_or_logged`, `an_open_captcha_stops_upgrades_and_charges_nothing`, `a_wrong_prelogin_secret_is_counted_and_refuses_nobody`; K364, K367, K368 (2) | K363's records: P9-450, P9-451; G-P8-60: P9-523; G-P8-62: P9-524 |
| T21 GM tools | part | `ro-game::gm` (`a_player_and_a_limited_gm_get_no_gm_answer`, `a_gm_gives_no_more_than_the_hourly_limit`, `a_ban_has_one_store_and_lifting_it_clears_both`); cheat moves (K371 (1)); room commands (K375 (4)); ban notice (K377 (2)) | `Server_GmGiveRewardEx`, G-P8-57, G-P8-21: P9-522; K363's records: P9-452, P9-453; `/ReLoadMagic`: P9-462 (`phase-9-ahead`) |
| T22 GM editors | part | `ro-content::overrides` (`an_override_survives_a_reimport`), `a_reverted_edit_gives_the_old_value_back`, `a_target_edit_is_not_saved`; `a_reload_reaches_every_instance_once` | the type 6 page and the class-to-class override: P9-464, P9-465 (`phase-9-ahead`); the web shop's content after a reload (G-P8-41): P9-527 |
| T23 Chat paths | part | `a_chat_line_over_the_zone_connection_reaches_nobody`; c2s 0x27 refused | 16 rows: P9-503; the clan socket's nation change: P9-470 |
| T24 Session, travel | part | `the_server_time_answer_holds_the_injected_clock`; `ServerNumber` (G-P4-55); the recipe list per server (K374 (4)) | the two kick texts: P9-504; K363's records: P9-454 |
| T25 Channels by load | done | `ro-game::channels` (`a_new_channel_opens_before_the_old_ones_are_full`), `ro-server` `zones_boot`; K372 (2) | – |
| T26 Combat records | part | T26a `a_level_up_reaches_the_other_members`; `a_fire_rune_and_a_magic_attack_buff_are_not_mixed_up`; T26d "not offered" (`a_gm_reads_why_and_nothing_changes`); `docs/phase-8/pending-combat.md` | T26b and T26e rows and `a_repair_skill_restores_its_percent`: P9-505; T26c (RE8-24): P9-524; K363's records: P9-455 to P9-457 |
| T27 Item, loot, shop residues | part | `an_exchange_reports_success_only_after_its_commit`, `an_emote_item_becomes_a_list_entry_once`, `a_special_box_call_gives_nothing`, `a_coupon_becomes_thirty_days_of_its_premium`; the announcements (K310, K324, K328) | `LootError`: P9-504; `ReceiveLoot`, `MoveItemFailed`, `ServerPlayerRocoItem`: P9-507; K363's records: P9-458; the two dropped proposals: P9-253 |
| T28 Evidence and goldens | part | G-P8-06 scanned (`ro-pcap::fixture_ids`) | T28b: P9-468 (K373 (4), `phase-9-ahead`); T28c: P9-524; T28a's converters and the list for the RE peer: P9-525 |
| T29 Zones, world map | done | `every_zone_is_open_or_closed_by_a_named_decision`; `docs/phase-8/zones.md`; three boxes ticked | the zone numbers that need an observation (G-P8-19): P9-529 |
| T30 Load client | part | the server side: `production_refuses_the_load_switch`, `a_permit_needs_the_admin_token_and_ends_with_the_run` (K375 (2)) | the tool's side in its private folder and its acceptance: P9-528 |
| T31 Load, soak | moved | the every-store kill sum in part (T11) | Phase 10 (K369) |
| T32 The real client | carried | not played | P9-512 |
| T33 Closing scan, review | part | this scan and the [gate report](acceptance-report.md) | the final review, `closed_phase = 8`, the scan over all phases, the K174 question, the acceptance scripts: P9-517 |
| T34 Hostile input | done | `<surface>_survives_hostile_input` on every surface of `docs/phase-8/hostile-input.md` (`ro-net-tcp`, `ro-net-ue`, `ro-game::endpoint`, `ro-social::hardening`, `ro-login::api`, `ro-login::panel`, `ro-admin::admin`) | – |
| T35 `/playerinfo` | part | `ro-game` `bank` (`a_look_takes_one_scroll_and_shows_the_worn_items`, `a_player_on_another_map_is_not_found`); K373 (3), K374 (1) | the look with two clients: P9-512; G-P8-72: P9-529 |
| T36 Code quality rows | part | the G-Q rows (two boxes ticked); G-Q-57 `ro-server/tests/replay_guard.rs` | the refactor of Group 7 and the file splits: P9-513, P9-411 |

## 4. Gap rows

The `G-P8-*` rows are in `docs/phase-0/gap-list.md` (G-P8-01 to G-P8-12) and `docs/phase-1/gap-list.md` (the rest; G-P8-08 to G-P8-12 again, that list's copy is authoritative). This scan sets no mark in the gap lists; Phase 9's review strikes them from this table.

| State | Rows |
|---|---|
| struck in the list | G-P8-16, -17, -20, -24, -26, -28, -30, -34, -36, -44, -52, -56, -61, -63, -64, -66, -67, -68, -70, -71 |
| built, green in p8-batch25 (the list still says "written, unbuilt" or "closed after a green run") | G-P8-01, -02, -05 (T7's written parts), -08 (T20), -10, -11 (a) to (c), -15 (T4), -14 (T3), -33, -42, -43, -46, -49, -54 |
| decided or answered | G-P8-03 (one shutdown path, K94), -06 (scanned; the published ids removed with the K361 history, P8-ID-1 and P8-ID-2), -09 (accepted as it is), -22 (K363: P9-454), -25 (kept to the runbook), -38 (K376 (1): no outside watcher), -47 (K274 (2), P9-242), -48 (K372 (1)), -50 (K363 (1), (2)), -58 (K301 (3), K308 (6)), -65 (K371 (3): P9-465) |
| carried to Phase 9 | G-P8-12, -40 (P9-521); -19, -69, -72 (P9-529); -21, -57 (P9-522); -23 (P9-512); -27, -29, -73 (P9-526); -41 (P9-527); -45 (P9-530); -51 (P9-508); -53, -55, -60 (P9-523); -59 (P9-507); -62 (P9-524) |
| moved to Phase 10 (K369) | G-P8-04, -07 (a run on Linux), -18 (T31), -31, -32 (the provider's protection, T7), -35, -37, -39 (measurements of T31) |
| Phase 7's | G-P8-11 (d), (e) (Phase 7 T9) |

**Gap rows of other phases that the plan gave Phase 8** (table "Coverage of the open gap rows"): the rows that T28 and T27 name (the K179 (b) rows, G-P3-33, G-P3-48, G-P4-83, G-P4-90 and the rest) keep their own Phase 9 rows where the list has one (for example P9-080, P9-114, P9-115); the others are named by P9-524 and P9-525.

## 5. Carried lines of earlier scans

| Line | State |
|---|---|
| P4-C21 | T36: the G-Q rows done; the refactor carried (P9-513) |
| P4-C22 | Phase 3's acceptance, E2E-B, E2E-C and the parity samples: carried with T32 (P9-512) and T33 (P9-517) |
| P4-C23, C26, C31 | wait for captures and the RE peer: T28's rows (P9-468, P9-524, P9-525) |
| P4-C24 | skill matrix rows: T26c (P9-524) and the scan over all phases (P9-517) |
| P4-C25 | `ServerPremiumReloadShop` refused `low` (K219 (7)); G-P4-195 keeps its gap row (P9-517's scan) |
| P4-C27 | T27's residues: P9-507 and the gap rows |
| P4-C28 | done: `anti_dupe::services::identities_coupons_and_registrations_never_duplicate_under_faults`, green in p8-batch25 |
| P4-C29 | an uncapped client and the offer rates: T32 (P9-512) |
| P4-C34 | the upgrade session: T28b, P9-468 |
| P4-C35 | done: `docs/phase-8/gm-chat-commands.md` (K291, K293 (1)) |
| P4-C39 | done (2026-12-24) |
| P6-C1 | done: the `never_sent` keys set and kept (K370 (1)) |
| P6-C6 | the rest of Task 20's end-to-end tests: P9-463 (K370 (2), `phase-9-ahead`); the load: Phase 10; the live list: P9-512 |
| P6-C7 | done: `HandshakeLoginCharacter` generated (the `is_king` key added, fec1f2088) |
| P6-C10, C13 | done: the marks set on `phase-8/p6c-lines` |
| P6-C11 | `PazarBackupDb`: an RE question, P9-531 |
| P9-411 | `instance/party.rs` split; `wiring.rs` and `chat/mod.rs` stay open (P9-411 on `phase-7/push`, with P9-513) |

## 6. The Phase 9 list

Before this scan, `docs/phase-9/open-list.md` on this branch held 102 rows of phase 8: 54 answered and 48 open. The open ones are mostly RE and recording rows and the K363 records (P9-450 to P9-458). One open row names Phase 8 as its owner: P9-343 (the order of the migrations at a join), which passes to Phase 9 with the close.

Other branches hold rows for the K370 to K373 decisions; this scan refers to them and does not copy them:
- P9-462 to P9-468 are on `phase-9-ahead`.
- P9-449 is on `phase-9-ahead`: the UDP violation of `tick/players.rs` that closed a session without the policy. It is answered there, and arrives with the merge.
- P9-480 to P9-502 (the Phase 7 close audit) are on `phase-7/push`.

## 7. Carried to Phase 9 by this scan

Each line is one row of the open list, phase of origin 8, owner Phase 9 (K379).

| Row | Section | Line |
|---|---|---|
| P9-503 | Recordings needed | the 16 chat rows of T23 (section 2) |
| P9-504 | RE (static) | the three `FText` records (RE8-1) |
| P9-505 | Recordings needed | the seven combat rows of T26b and T26e, and the repair skill test |
| P9-506 | Recordings needed | the four `NPC_C` multicasts of T13 |
| P9-507 | Recordings needed | `ReceiveLoot`, `MoveItemFailed`, `ServerPlayerRocoItem` (G-P8-59) |
| P9-508 | Other gaps | the three test calls of T16 (G-P8-51) |
| P9-509 | Other gaps | the six engine control messages of T14 |
| P9-510 | RE (static) | the river fishing pair of 17.0.1 |
| P9-511 | Questions to the user | P8-MGATE-3, postponed (K370 (3)) |
| P9-512 | Other gaps | T32: the real client, the live list, the deferred tests |
| P9-513 | Other gaps | Group 7: the T36 refactor; the splits are P9-411 |
| P9-514 | RE (static) | P8-ONECHAR-1: the rest of LoginType=3 |
| P9-515 | Other gaps | P8-BAN-2: a player in a transfer misses the ban notice |
| P9-516 | Other gaps | the shutdown worst case leaves out `stop_rooms`' `ACCEPT_STOP_LIMIT` |
| P9-517 | Other gaps | T33's rest: review, `closed_phase`, the scan over all phases, K174, the acceptance scripts |
| P9-518 | Questions to the user | the 241 guessed values of Phase 8 (answered: approved as a whole, K380) |
| P9-519 | Other gaps | `all,full` and the K337 full tests on the joined tree (p8-batch27 itself is all green: affected 8,145/8,145, heavy 274/274, build-2026-12-04 120/120) |
| P9-520 | Other gaps | T1's rest: Phase 7's carry list and the coverage count after the merge |
| P9-521 | RE (live, our own server only) | T18: the height rule (RE8-9), G-P8-40, P8-NAV-3 |
| P9-522 | RE (live, our own server only) | T21: `Server_GmGiveRewardEx`, G-P8-57, G-P8-21 |
| P9-523 | Other gaps | T19 and T20 rests: punishment kinds, G-P8-53, G-P8-55, G-P8-60 |
| P9-524 | RE (live, our own server only) | T28c: the live sitting (RE8-9, -10, -23, -24, -26, G-P8-62, the socket count, G-P3-19) |
| P9-525 | RE (static) | T28a's converters and the list for the RE peer |
| P9-526 | Other gaps | T11's rest: mutation checks, G-P8-73, G-P8-27, G-P8-29 |
| P9-527 | Other gaps | T10's patch-day checklist; the web shop's content after a reload (G-P8-41) |
| P9-528 | Other gaps | T30: the tool's side and its acceptance |
| P9-529 | Recordings needed | G-P8-19, G-P8-69, G-P8-72 |
| P9-530 | Questions to the user | G-P8-45's rest |
| P9-531 | RE (static) | P6-C11: `PazarBackupDb` |
| P9-532 | RE (static) | P8-T1-3 (G-P2-06 (d)) and P8-N4-2 |

## 8. Moved to Phase 10 (K369)

K369 (1) moved the Linux steps of Phase 8 to Phase 10, where they wait for the rented machine (K228 (6)). They no longer block the Phase 8 close (replacing K366 (3)). The plan marks each one.
- **T5:** the restore drill on a copy, the restore on another machine, the restore to a chosen moment, the schema upgrade on a restored copy (G-P8-07).
- **T7:** the whole task: the unit, `deploy.sh` and its drills, the firewall, `ci.sh --scope all` on Linux, `systemd-analyze` (G-P8-04, G-P8-31, G-P8-32). Its written parts stay in the tree.
- **T8:** the first numbers on Linux (`docs/phase-8/performance.md` does not exist yet), with `save_storm` and the profile.
- **T31:** the whole task: load, soak, floods beside honest players, the measured values (G-P8-18, G-P8-35, G-P8-37, G-P8-39).
- **T18:** T8's scenarios again for L1.
- **K377 (1):** the monitoring message and its limits are revisited with the machine.

## 9. Questions closed by decisions (K363 to K377)

| K | What it settles for Phase 8 |
|---|---|
| K363 | P8-MGATE-1: the unnamed "never sent" records go to Phase 9 (P9-450 to P9-458); P8-MGATE-2: the spectator location is an `expected` refusal; the clan build time column; the monster skill factor per family |
| K364 | P8-PUNISH-1/2, G-P8-56-b/c, G-P8-61-a: kind 5 is attacks and casts only; kind 9 lets a channel change pass; `/Banned` bans no machine; a machine ban waits for the next login |
| K365 | P8-TICKET-1/2, P8-K278-COV, P8-PUNISH-3, one character per account |
| K366 | P8-KICK-1/2, P8-G3-3; P8-LINUX-1 (replaced by K369); `MATRIX_PHASES` 1 to 9 |
| K367 | P8-PUNISH-4/5, P8-ONECHAR-2: no interim rule; the login question waits for RE (P9-514) |
| K368 | Ghidra for the native rows; the unsolved captcha; `AntiCheatMessageToClient` later; `multiCastRunMontage` not in this build, `StartHelperClinet` never sent |
| K369 | the Linux steps to Phase 10; the RE rows to the peer in one batch |
| K370 | P6-C1, P6-C6-b, P8-MGATE-3 (postponed), P8-GMT-1 |
| K371 | P8-GMT-2 to GMT-5 (cheat moves stay, type 6 and class override not offered, `/ReLoadMagic` built in Phase 9) |
| K372 | P8-GMT-6, P8-CHLOAD-1, P8-NAV-1, P8-NAV-2 |
| K373 | P8-GIFT-1/2, P8-PINFO-1, P8-REC-1 |
| K374 | P8-PINFO-2, P8-WEB-1/2, P8-N4-1 |
| K375 | P8-G24-1, P8-T30-1, P8-G3-1/2 |
| K376 | P8-MON-1, P8-T1-1/2 (P8-MON-2 asked again) |
| K377 | P8-MON-2 skipped, P8-BAN-1 (the ban notice to everyone) |

Still open from the question list: P8-MGATE-3 (P9-511), P8-BAN-2 (P9-515), P8-ONECHAR-1 (P9-514). P8-NAV-3, P8-N4-2 and P8-T1-3 went to the RE peer (P9-521, P9-532).

## 10. Guessed values

`docs/phase-8/guessed-values.md` holds 241 rows in 23 sections and an opening table. Single rows are decided by K-decisions and stay guessed: channels by load (K372 (2)), the `/playerinfo` reach (K373 (3)), the seal race notice (K374 (3)), the crash brake and the room commands (K375). The register is approved as a whole by the user (K380, 2026-12-26), as Phase 6's (K338 (1)) and Phase 7's (K362) were; P9-518 is answered. The rows keep their `guessed` mark (R-PROTO-10) until a measurement or a decision settles each.
