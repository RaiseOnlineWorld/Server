# Phase 5 — Quest: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development to run this plan task by task. Steps use checkboxes (`- [ ]`).

**Goal:** every one of the 727 quests can be accepted, progressed, turned in, abandoned, repeated and saved, driven by Lua over the `content.quest*` data. The phase also builds the party core that party quests need, the quest wheel, skill quests and skill transfer, the rune socket, and opens the zones the quests need.

**Architecture:** quest rules are pure Rust in `ro-game::quest` over an immutable `QuestCatalog` of `ro-content`. Every accept and every turn-in goes through the quest's Lua entry in the new crate `ro-script` (one Luau VM per instance): `quest.simple` is the function that calls the data-driven Rust function. Kills are counted in Rust. A script only returns requests; the apply phase checks them again and executes them. Every movement of items, gold or completion state is one `item::txn` commit. Parties live in memory in `World`; each instance holds a read-only copy.

**Tech stack:** the existing workspace (Rust 1.100, tokio, sqlx, PostgreSQL) plus `mlua` `=0.12.3` with the features `luau`, `vendored`, `send`. Luau is compiled from its C++ sources, so both build hosts need a C++ toolchain; proven only at the first build.

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` §9.3 (tick), §11.4 (anti-dupe), §12 (scripts), §17 (exits).

**Branch:** `phase-5-quest`, from `main` after Phase 4 is squashed. Worktrees `.superpowers/wt/p5-*`.

**Binding sources (R-PROC-1), in every subagent prompt:**
- `docs/rules/code-and-architecture-rules.md`
- `docs/brainstorm/2026-12-06-decision-log.md` (K16, K27, K59, K85, K112, K117, K161, K171, K172, K187, K190, K207, K184, K208, K209, K210, K213 to K231)
- the spec, this plan, and `docs/brainstorm/authoritative-source-map.md`
- `.superpowers/sdd/plans/RULINGS.md` (the controller's rulings between the plans)
- `.superpowers/sdd/ahead/BRIEF.md` (writing ahead without builds, K225); `lua-api.md` and `lua-needs.md` beside it (the Lua side)
- `docs/phase-5/re-peer-answers.md` (R6, R14 to R19); of two answers to one question the later one holds
- `.superpowers/sdd/ahead/p5-t2-report.md`, `p5-t4-report.md`, `p5-lua-report.md`: what is written, and how it differs from the first plan
- `docs/phase-5/re-quests.md`, sections **Q1 to Q7, R4 to R13 and "Distance unit"** (they replace the older sections above them), and `docs/phase-4/re-blueprint-server-bodies.md`. A rule is proven only where the note names a real body. `ServerGiveQuest` **abandons** a quest; the older section calls it a grant and is wrong.
- `docs/research/web/2026-12-22-open-rules.md`, sections 2 to 4: an OFFICIAL text replaces a guess, never a decision of the user (ruling 14)
- `docs/phase-3/formulas-progression-loot.md` §2 (the kill credit in `OnDeathNative_Implementation`, 0x1457A2840)

## Global constraints

- **Protocol:** catalog first, then `ro-codegen`; no unresolved field is coded; no magic numbers; the entity writes its own packet; decoding never panics and never trusts the client; goldens for captured records, round trip and malformed input for the rest; guessed values go in `docs/phase-3/guessed-values.md`, section "Quests (Phase 5)" (R-PROTO-1..10).
- **Architecture:** nothing awaits or blocks in the tick; state changes only in apply; no shared mutable state (R-ARCH-1..3). Dependencies run `ro-db ← ro-content ← ro-game ← ro-script`; only `ro-server` ties them together (R-ARCH-5). Clock and random source are injected (R-ARCH-8).
- **Database:** memory first (K171). Kill counters travel with the periodic snapshot; no query per kill. Applied migrations are never edited. The controller gives out every migration number; this plan names none.
- **Rust:** no `unwrap` in production code; checked or saturating arithmetic for money, experience, counters; about 500 lines per file.
- **Tests:** red first, no soft skip, a vacuum guard on every test, no arbitrary tolerance. The anti-dupe guards are mutation-checked.
- **Process:** subagents use model opus, one worktree each; builds and tests go through the test queue; CI `quick,db,golden,codegen,deny` on every merge, `all` and `full` every fifth merge and at acceptance (K117). Query graphify before grep or raw reads; `graphify update .` after each merge.
- **RE:** a coding task never contains "find out". Open facts are in "RE questions"; a blocked step waits for its answer.
- **Security:** no server address, person's name, e-mail address or secret in code, docs or fixtures (R-SEC-1, K125, K156).

## Two stages (K225)

Until Phase 4 is finished no build and no test may run. Every task has two parts, named under its heading:

- **Write now:** code, tests, migrations, table pages, catalog sources, on the task's own branch and worktree, commits `wip(unbuilt):`, by `.superpowers/sdd/ahead/BRIEF.md`. No cargo, no `ro-codegen`, no `sqlx prepare`, no server. A type that is not generated yet is written with the name the catalog rule gives, never an invented one. Additions to shared places (mechanics keys, `Effect`, the tick, gap list, guessed values) go into the task's report, not into the files.
- **Build and prove later** (after the Phase 4 gate, in the order of the map): generate, build, run. **Each test is shown to fail once**, by taking away or stubbing the code it proves, before it counts as passed. That replaces "red first" for code written ahead (R-TEST-1). Then CI, review, merge.

In the steps below everything named "CI", "boot", "measure", `ro-codegen`, `sqlx prepare`, "mutation-check" and every test **run** belongs to the second part; "Failing tests" means written now, seen red later.

## Finished stays finished, closed stays closed (K228 (1), (2))

**A finished quest that may not be repeated cannot be done again.** Place: `game.quest_progress`. The rule is one function, `has_finished` (T8), used by every way in; it looks at the quest id, at the hash stored in the row and at the hash the quest has today.

| Way around it | What stops it | Test | Task |
|---|---|---|---|
| Accept again | `has_finished` before the accept; the transaction or snapshot reopens a row only where the data allows a repeat and `repeatable_at` has passed | `a_finished_quest_cannot_be_taken_again` (every non-repeatable quest, vacuum guard) | T9a |
| Turn in again, at the NPC, remotely or by auto-complete | the quest must be in the accepted list; the commit needs the row open with the count in memory | `a_finished_quest_cannot_be_turned_in_again` (three ways) | T11 |
| Two requests in one tick | the second finds the quest `Pending`; apply checks again | `two_turn_ins_in_one_tick_pay_once`, `two_accepts_in_one_tick_take_one` | T9a, T11 |
| Relog before the save | the completion is its own commit, not part of a save | `a_relog_right_after_the_turn_in_keeps_it_finished` | T11 |
| A late or old save | a save never changes `completed` or `count`, and its update needs both to fit | `a_late_save_cannot_reopen_a_finished_quest` | T8 |
| Abandon | a row with `count` above 0 is set back to completed, **never deleted**; `completed_at`, `count` and `repeatable_at` stay | `an_abandon_never_deletes_a_finished_row` | T8 |
| Script items | an item given at the accept only when none is held; no script can close or reopen a quest | `a_script_cannot_reopen_a_quest` | T9b |
| The quest gets another hash, or leaves the build, with a patch | the row keeps id and old hash; both count, and completed rows of removed quests are kept | `a_changed_hash_keeps_the_quest_finished`, `a_removed_finished_quest_still_counts_by_hash` | T8 |
| Change of nation | the counterpart has the same hash | `the_other_nations_copy_counts_as_finished` | T9a |
| The quest rows cannot be read at login | the entry fails; an empty list is never assumed | `a_failed_quest_load_refuses_the_entry` | T8 |
| GM reset, daily reset | on purpose: only `ResetQuests` of a GM (logged) and the hashes of `content.quest_reset_hash` (empty) delete finished rows | `only_a_reset_deletes_a_finished_row` | T13, T17 |

Quests that may come again: 107 with `repeat_hours`, 18 repeatable at once, and the 40 wheel quests, which only the wheel can give again (T14).

**A skill that needs a book or a skill quest is closed until it was unlocked.** Place: `game.character_skill_quest`. Who loads, writes and clears it: T16.

## Review focus

1. **Turn-in with an unknown commit outcome, then logout:** the final save must not bring the accepted quest back. Otherwise the reward can be taken twice. (T8, T11)
2. **The client names a quest it does not hold, a wrong NPC, a reward index out of range, or `IsRemote` for a quest without auto complete:** refused, nothing changes. (T9a, T11)
3. **The bag is full or too heavy at turn-in:** no item is taken, the quest stays accepted; the player reads the reason as a system message. (T11)
4. **A script loops, exhausts memory or raises an error:** only that request fails; the tick stays in budget and other quests work. (T4, T12b)
5. **A party member changes zone, disconnects or is kicked between the monster's death and the credit:** credit follows the membership and position at the death; nobody is credited twice. (T7, T10)

## What exists and what is new (checked in the code, 2026-12-22)

| Area | Exists | New in this phase |
|---|---|---|
| Quest data | 14 `content` quest and skill quest tables with rows (727 quests, 671 registrations, 626 kill tasks, 646 bring tasks, 1,275 rewards, 140 skill quests); 2 empty hash tables | a loader (`ro-content` loads none of them) |
| Quest state | `game.quest_progress`, `character_skill_quest`, `player_event_timing`, `character_quest_reset`, `account_quest_reset` (K61), all unused | repository, load, save |
| Quest wire | `Player::quest_state` sends empty lists on `GetServerQuest`; generated `QuestStatusCPP`, `QuestTaskStatus` | everything else |
| Kill credit | `instance/death.rs::kill_credit` with an empty `on_unit_killed` hook; the damage ledger is kept until the respawn | the quest stage |
| NPC gate | `npc_interaction::gate` with `NpcFunction` | `NpcFunction::Quest` |
| Items | `item::txn`, planner, persist writer, `EItemDeleteOperationType::DeleteOperationQuest` | a quest completion inside `ItemTxn` |
| Lua | nothing: no `mlua` in the workspace, `crates/ro-script` and `scripts/lua/*` hold only `.gitkeep` | the crate, the API, the scripts |
| Party | self-only `tcp:0x08` member records; `write_log_from_server` implemented | party state, wire, fan-out |
| Gathering | nodes, tools and points imported; `Server_PossesObject` answers "disabled" (Phase 4 T32) | the gathering itself (T15b) |
| Rune socket | `content.rune_stone`, `rune_stone_type`; `item_instance` rune slots; costume rune (Phase 4 T35) | the 0x40 request |

**NPC dialogue.** No record of the matrix carries a dialogue step: the client builds the quest dialogue from its own registrations and sends only `AcceptQuest`, `TurnInQuest`, `ServerGiveQuest` and `Server_TeleportQuestSlot`. So the server keeps no dialogue state, a reload cannot meet an open dialogue, and the event-id model of spec §12 has no use for quests. It stays available for event NPCs (Phase 7). Spec §12 says so.

## Rows of `docs/phase-6/re-party.md` that move to Phase 5

These **13 rows** are owned here. Everything else in that document stays with Phase 6.

- TCP 0x27 (8): `party_invite`, `party_invite_accept`, `party_invite_decline`, `party_leave`, `party_disband`, `party_kick_member`, `party_change_leader`, `party_membership_set`.
- `MMOPlayerState_C` (4): `ClinetStatePartyInvite`, `ClinetSendPartFrame`, `ClinetSendInsertPartFrame`, `ClinetRemovePartFrame`.
- `SocialSystemComponent_C` (1): `ClinetPartyInviteUI`.

Already implemented and only fanned out to members here: `tcp:0x08` member hp, mp and status, and `tcp:0x27:write_log_from_server`.

**Left to Phase 6** (the body of `NpcItemGet`, 0x1457A1520, is known; its 50 m is the loot range, not the 60 m of the quest credit): shared target (`party_set_target`, `party_target_set`, `ServerPartyListTarget`, `ClientPartyListTarget`, `Client_UpdateAcceptedListTarget`, `ClinetroomTargetMaster`), party chat, member skill depots, member equipment duration records, loot modes and notices, the roll (`Server_PartyLeaderGetRoll`, and `Server_ExecutePartyCommand`, whose only live case is `Roll`), experience and coin sharing, party finder, damage meter, auto party, GM party calls. Phase 6 builds on `PartyBook` and `PartyView` of T7 and does not change their ownership.

## Quests per zone, and what is missing

Counted from build 2026-12-04. "Startable" means an active registration.

| Zone | Startable | Kill / bring | State today | Plan |
|---|---:|---|---|---|
| Dorion 7000 | 97 | 32 / 65 | served | 2 elite quests need Swamp and Clan Dungeon monsters (Phase 7 T11) |
| Lunaskar 2000 | 62 | 38 / 24 | served | – |
| Protean 1000 | 62 | 38 / 24 | served | – |
| Death Valley 6000 | 90 | 88 / 2 | served, monsters disabled (K161) | T6 switches them on (K219 (1)), running |
| Haddar 3000 | 65 | 41 / 24 | not served | T5, T6, running |
| Hagard 4000 | 64 | 40 / 24 | not served | T5, T6, running |
| Narun Tower 19000 | 34 | 18 / 16 | not served; 20 floors are streaming sublevels | T5c opens it here (K219 (2)); it was Phase 7 T12 |
| No zone | 42 | 42 / 0 | 40 wheel, 2 Christmas (givers only in the event map) | T14; Christmas in Phase 7 T6 |
| **Total startable** | **516** | | | official data; **483** offered here: the 33 sponsor quests (K230 (2), K236 (2)) are switched off (T2). 8 of the 40 wheel quests are given only while Narun Tower is served |
| Disabled registration | 113 (not startable) | – | Dorion 75, Death Valley 14, Haddar 11, Hagard 11, Castle Defence War 2 | scripted and tested, not offered, each can be switched on (T9a, K219 (3)) |
| No registration | 98 (not startable) | – | Dorion folder 93, Death Valley 4, Lunaskar 1 | scripted and tested, not offered, each can be switched on (T9a, K219 (3)) |

**Haddar and Hagard as ordinary zones.** The snapshot already has both levels, 133 spawner slots each, 8 NPCs, one gate, 6 fishing areas and the ground grids (`HaddarLighlands/L_HaddarLighlands.rozh`, `HagardCastle/L_HagardCastle.rozh`). The gates of Dorion, Lunaskar and Protean already list both and are refused with reason 11. Missing: the default level of 3000, the row of 4000, spawn groups, two endpoints, start and town points, drops, and the stats of 31 of the 33 monsters.

- Haddar: zone 3000, `L_HaddarLighlands` (K190), UDP 3000, TCP 23000.
- Hagard: zone **4000**, `L_HagardCastle`, UDP 4000, TCP 24000. Evidence: the gate table, the player town row and the givers 8321–8324 and 80107, which stand only in this level. But the level's own `ZoneInfo` says the opposite (Hagard 3000, Haddar 4000), which the wire has already refuted for Haddar. `docs/phase-5/maps.md` (branch `phase-5/maps`) takes the number as verified by the gate table and the zone's rules as `guessed`; the binding gets its own decision line, K190 is not edited.

## Dependency map and waves

```
Wave 0   T1 catalog · T2 loader · T4 ro-script · T12a scripts · T7a party state
         T5 zones ─► T6 stats ─► T5b other maps
Beside   T5c Narun Tower (T1, T5, T6)
Wave 1   T3 rune socket (T1) · T8 quest log (T2) · T7b party wire (T7a)
Wave 2   T9a accept rules, lists (T1, T4, T8) · T15a item sources, event NPCs (T2, T6)
         T16 skill quests (T3, T8)
Wave 3   T9b delivery accept (T3, T9a) · T10 kill credit (T7a, T9a) · T13 time, resets (T9a)
         T17 GM operation (T9a) · T18 slot teleport (T9a) · T15b gathering (T3, T15a)
Wave 4   T11 turn-in (T9b) ─► T14 wheel · T12b script host wiring (T4, T9b)
Wave 5   T19 all 727 quests ─► T20 E2E ─► T21 review ─► T22 closing scan
```

The branches written ahead start from `phase-4-item`; they are rebased onto `phase-5-quest` (from `main` after the Phase 4 squash) before they are built. "Start" says whether **writing** needs an answer of the user or the peer.

| Task | Needs | Start | Shares files with |
|---|---|---|---|
| T1 | – | at once | – |
| T2 | – (no new generated type) | **WRITTEN**, not built (`p5-t2`, 0f78b438) | T5, T6 (`ro-content`, different files) |
| T4 | – | **WRITTEN**, not built (`p5-t4`, dcdc2db9), `ro-game/src/quest/script.rs` included; needs T2 to compile | T9a |
| T12a | – | **WRITTEN**, not seen by a compiler (`p5-lua`, 40e11e92) | – |
| T5, T6 | – | **RUNNING** since 2026-12-22 on branch `phase-5/maps`, no answer missing (K219 (1), (2)). T6's target test needs T2 | T5b (separate migration files) |
| T5b | T5, T6 | **running next on the same branch** | Phase 7's rooms use its packages |
| T5c | T1, T5, T6 | no answer needed | `instance/inbound.rs`, `ro-net-ue` |
| T7a | – | **BEING WRITTEN** (`p5-t7`) | – |
| T3 | T1, **the merge of Phase 4 T35** (its evidence section is only there) | no answer needed (R6 answered) | T9b, T11 (`item/txn.rs`, `item/reason.rs`): T3 first |
| T7b | T7a, T1 | no answer needed; `ClinetPartyInviteUI` is not sent (R17) | T9a (`zone/udp_join/calls.rs`) |
| T8 | T2 | **BEING WRITTEN** (`p5-t8`) | T9b, T11, T14, T16 (`persist/`, `ro-db`, the load) |
| T9a | T1, T4, T8 | no answer needed | creates `quest/`, `instance/quest.rs` and `Effect::Quest(QuestEffect)`; later tasks only add cases |
| T9b | T9a, T3 | no answer needed | T11 (`item/txn.rs`) |
| T10 | T9a, T7a | no answer needed | `instance/{death,loot}.rs`, `combat/ledger.rs` |
| T11 | T9b | no answer needed | T3, T9b, T16 (`item/txn.rs`), `ro-db` |
| T12b | T4, T9b, T12a | no answer needed | the hook calls of T9a to T11 |
| T13 | T9a, the merged player helper (Phase 4 T33) | no answer needed | `instance/tick/players.rs` |
| T14 | T11 (its write at the turn-in) | no answer needed (K227 (4)) | T8's repository |
| T15a | T2, T6 | no answer needed (R18 answered) | `npc_interaction.rs` with T9a |
| T15b | T15a, Phase 4 T32 | no answer needed; the chance follows U7 | `instance/craft.rs` |
| T16 | T3, T8, Phase 4 T33, T34 | no answer needed | T3, T9b, T11 (`item/txn.rs`); T8 (the load); T9b (the nation change) |
| T17, T18 | T9a | no answer needed | T18: `zone/udp_join/calls.rs` |

---

## Wave 0

### Task 1: Phase 4 carry-over and the Phase 5 catalog

**Write now:** steps 1 to 3, in the catalog sources and documents. **Build and prove later:** steps 4 and 5 (generate, matrix).

**Files:**
- Modify: `catalog/udp/rpcs/{modular_player_character_c,mmo_player_controller_c,mmo_player_state_c,social_system_component_c,npc_c}.toml`, `catalog/udp/structs.toml`, `catalog/tcp/opcodes/{inventory,other}.toml`
- Modify: `docs/phase-1/gap-list.md`, `docs/superpowers/plans/future-phase-row-coverage.md`, the generated matrix
- Modify: this plan (the table "Carried from Phase 4")

**Interfaces:** Produces the generated types with meanings that T3, T7b, T9 to T11, T14 to T18 use.

- [x] **Step 1: Carry-over.** Read the Phase 4 gate report, `docs/phase-4/residual-triage.md`, and every matrix row of phase 4 that is not `implemented` with a test. Give each one a line in the table below: the task here that takes it, or the phase that owns it. Known today: *(done: the carry-over table above and the P4-C rows of the closing-scan section; R6 marked withdrawn in `re-quests.md`; 1f43e2c9e)*

| Carried item | Goes to |
|---|---|
| Real client tests of set and rune bonuses, bag-to-bag moves and the last chest of a stack (Phase 4 T19) | T20, list steps 18 to 20 |
| Mob aggression test (T19) | Phase 7 T11, with G-P4-80 |
| `SSC.Server_PossesObject` (stub), G-P4-112 | T15b |
| `MPC.ServerHideArmor`, `MPC.MultiCastHideArmor` (no code) | Phase 4 T35; if still open, T1 builds them here |
| `NPC_C.ChangeCapeSkinBonusType`, `NPC_C.Client_CraftingProcessSpeedChange` | Phase 8 T13 (K207 (1)) |
| `MPC.Client_CraftingProcessSpeedChange` (G-P4-111) | **built in Phase 5** after T15b (K269: the process speed of the crafting speed potion; catalog and implementation matrix: phase 5, implemented); Phase 8 T27 adds the sums of the Craft premium, the runes and the clan |
| `PC.ClinetSendWebShop`, `PC.ServerPremiumReloadShop` (G-P4-94) | Phase 8 T27 |
| `SSC.Client_BuyBattlePointsStatus`, `SSC.Server_BuyBattlePoints` (G-P4-150) | Phase 4 T34, at the prices of K220 (1): 100 / 250 / 500 points for 100,000 / 400,000 / 1,000,000 gold, only at exactly 0 points |
| `PC.ServerChangeName` (stub) | Phase 8 T24 |
| Real drop chances and the drop sample (T16, G-P3-128, G-P3-143); parity samples and the official upgrade session (T11, T18) | Phase 8 T28 if still open |
| ~~The pet does not appear (G-P4-83)~~ seen in the game on 2026-12-23 (batch 4-B, ac86b4d00); the owner's death, logout and zone change are P4-C33 | ~~Phase 8 T27~~ T20 |
| Gift window waiting for a saved page (T36) | Phase 8 T12 |
| `test_shop_open` false in production (K174) | Phase 8 T33 |
| The crafting recipe list (K65 27-A) | nothing to do: built by the Phase 4 fix wave (`CraftingRecipeListServer`) |
| G-P4-14, G-P4-15, the gathering half of G-P4-04 | T15b |
| G-P4-24 appearance on a nation transfer | T16 |
| G-P4-151, G-P4-153 skill transfer, unlocked skills at a faction change | T16 |
| G-P4-152 "cancel your quests first" at a faction change | T9b |
| G-P4-171 rune bonus roll | T3 |
| G-P4-133 party side of the player helper | Phase 6 |
| G-P4-113 punishments, G-P4-170, G-P4-173 | Phase 8 |
| Rows of the triage "waits for its capture" still open | Phase 8 (K179) |
| Every other open Phase 4 gap row that Phase 4 T20 did not close | the owner named in finding I3 of the coverage review |

Also here: check that `re-sets-runes.md` on `main` has the section "Rune socket 0x40: what the client proves", and strike its older `opByte` paragraphs. Mark the section "R6 — tcp 0x40 rune count" of `docs/phase-5/re-quests.md` as withdrawn; the correction below it holds.

- [x] **Step 1b:** in `docs/phase-5/re-quests.md` mark R14 as answered by `re-peer-answers.md` ("R14 REVISED"). *(done: `re-quests.md` R14 says "Answered" by "R14 REVISED")*
- [x] **Step 2: Phase numbers.** Collection Race Plus (10 rows) → 7. The 8 `NPC_C` copies of the quest and race records → 8 (K207), unless Phase 4 T35 has moved them already. The 13 party rows above → 5. The three `rune_socket` rows → 5 (K210). The two skill transfer rows → 5 (K209). `Server_PossesObject` → 5. The 6 level streaming rows of T5c: 7 → 5. Count the rows by script against the catalog after the Phase 4 branches have merged; the numbers in this plan are of 2026-12-22. *(done: 1f43e2c9e; Collection Race Plus rows are phase 7, party, rune socket and streaming rows phase 5 in the matrix)*
- [x] **Step 3: Meanings.** Fill every empty `meaning` of the 46 owned rows and their structs from `docs/data/tables/quest_progress.md` and the server bodies. Corrections that must be made: *(done: 1f43e2c9e, 4857ae649; no phase 5 row of the catalog has an empty meaning)*
  - `ClinetGiveQuest.Index`: the **array index** in `AcceptedQuests` of the abandoned quest, not a quest id.
  - `ClinetStatePartyInvite.UserId`: the **party id** of the inviting party, stored by the client as `InvitePartID` (0x14551A010, R1), not a user id.
  - `QuestTaskStatus.QuestHash`: the quest's `QuestHash`, not `QUEST_MANAGER.ID`. `QuestGroup`: 1 account, 2 character, not the registration `Type`. The prototype had both wrong.
  - `rune_socket_request`: item slot, rune slot, stone slot. There is no operation byte.
  - `SendClinetUpdateQuestTask.Index`, `ClinetUpdateAcceptedQuest.Index`: the **place in `AcceptedQuests`** (R4: the Blueprint does `Array_Set(AcceptedQuests, Index, …)`). `ClinetCoplateAcceptQuest.Index`: also a place in that list (R4). It belongs to the **accept**, not to the turn-in (R16); T9a owns the row. The prototype's "quest id/hash" is removed.
  - The 20 sub-counters (`taskN_mg_sh`, `_mg_st`, `_rg_ar`, `_rg_as`): five groups of five counters, one raised per kill; which group is chosen by the server. The name reading "per class and weapon" is the better sourced one, not proven; "monster group / region" is withdrawn by its author. **Sent as 0**: 0x145533C60 returns the plain task index and 0x14573D370 returns `NumberOfKills` for every class.
  - `UpdateCompletedQuestInfo.CompletedQuestsData`: an array of `QuestStatusCPP` (Q6, `guessed`).
  - `Client_CharacterSkillTransferRequestResult.ResultSkillQuestArr` becomes `array:i32` (0x1456C2F10 copies an i32 array); `iResultCode`: 0 success, the list replaces the client's; any other value is a failure. `ClinetRecvSkillOpen.NewSkillQuest` stays `array:i32`; Q7's "object" contradicts the value matrix. The meaning names what the numbers are (skill ids).
  - `Server_GmQuestOperation.OpType`: `EQuestOperationType` 0 None, 1 UpdateKillCounters, 2 ResetQuests (R10).
  - `NativeServerPlayerSkillQuest.ItemGroup`: the payment, 1 primary or 2 secondary (Q7).
  - `ClinetPartyInviteUI.Name`: the name of the inviter (R17). The answer describes the popup of `ClinetStatePartyInvite`, a record of another class, so when this one is sent stays open.
  - `NativeServerPlayerSkillQuest.OpenGuest`: the `SkillQuest` asset as an object, as the catalog has it; the peer's word "id" is not the wire type. `OpenClinetPlayerSkillQuest.SkillId`: the skill whose window opens.
  - A field whose RE question is open keeps `meaning = ""`; the task it blocks waits.
- [x] **Step 4:** `cargo run -p ro-codegen -- validate`, `-- generate`, `-- check`: all pass; the matrix shows 46 rows (or the new count of step 2) in phase 5. *(done: generated code and matrices of a146fd090 (p5-batch11); the matrix has 48 phase 5 rows)*
- [x] **Step 5:** CI `codegen,quick`; commit. *(done: merged 3957d6b9e; green in the p5 batches)*

### Task 2: Quest types and the content loader

**Written** (`p5-t2`); report `p5-t2-report.md`. **Build and prove later:** the exact counts on the real data, CI.

**Files:**
- Modify: `crates/ro-util/src/ids.rs`
- Create: `crates/ro-content/src/quest.rs`, `crates/ro-content/src/quest/{tasks,rewards,registration,skill}.rs`, `crates/ro-content/src/load/quest.rs`
- Modify: `crates/ro-content/src/{lib,load,snapshot}.rs`, `crates/ro-content/src/npc_stat.rs` (load `quest_task_up_type`; the column is NULL in every row and no Rise source of the snapshot has a value, so NULL means 0 `DefaultTaskUp`, `guessed`)
- Create: the content migration and the pages `docs/data/tables/{quest_offer_switch,quest_rule_override}.md` (both tables for the user's approval)
- Test: `crates/ro-content/tests/phase5_quests.rs` (small data, `db`), `phase5_quests_real.rs` (`heavy`)

**Interfaces (produces):**

```rust
// ro-util
pub struct QuestId(pub i32);      // content.quest_map.quest_id
pub struct QuestHash(pub i32);
// ro-content
pub struct QuestCatalog { /* private maps */ }
impl QuestCatalog {
    pub fn quest(&self, id: QuestId) -> Option<&Quest>;
    pub fn by_path(&self, asset_path: &str) -> Option<QuestId>;   // former paths included
    pub fn by_hash(&self, hash: QuestHash) -> &[QuestId];
    pub fn offered_by(&self, npc: NpcId, zone: ZoneId) -> &[QuestId];  // active, type 1
    pub fn ends_at(&self, quest: QuestId, npc: NpcId, zone: ZoneId) -> bool;
    pub fn is_offered(&self, quest: QuestId) -> bool;   // registration status 1, or switched on in content.quest_offer_switch
    pub fn wheel(&self, party: bool) -> &[QuestId];               // active types 10 / 11
    pub fn killed_by_template(&self, npc: NpcId) -> &[(QuestId, TaskIndex)];
    pub fn skill_quest(&self, magic: MagicId) -> Option<&SkillQuest>;
    pub fn ids(&self) -> impl Iterator<Item = QuestId> + '_;
}
pub enum QuestTasks { Kill(Vec<KillTask>), Bring(Vec<BringTask>) }
pub enum KillTarget { Monster(NpcId), LunaskarPlayer, ProteanPlayer }  // data values 1 and 2 are players
pub struct TaskIndex(pub u8);   // 0..5
```

`zone_base_id` is compared with `zone / 1000 * 1000`, as the client does; 0 matches every zone.

`ends_at(quest, npc, zone)`: for `is_other_npc` true, an active **type 2** registration of that NPC and zone; for false, an active **type 1** registration of that NPC and zone. An ordinary quest is turned in where it starts (0x1455C62C0): 458 of the 476 NPC quests have no type 2 row. 9 quests have two starting NPCs; each of them ends the quest.

**The offer switch** (`content.quest_offer_switch`): one row stands for one registration: quest, `quest_type` (1 start, 2 end, 10 and 11 the wheel), NPC (0 for the wheel), zone, on or off. It wins over the registration, whether that is active, disabled or missing. A delivery that is switched on needs one row: its disabled end registration counts with it (14 quests); `VisitThroktheMiner` has none and would need an end row for NPC 7204 "Throk the Miner" (confirmed by the forum's quest table and our `CrystalQuarry` registration, `docs/research/web/2026-12-22-quests.md` §3 row 1). An end row that is off wins over that rule.

**The rule override** (`content.quest_rule_override`): `repeat_hours` and a reason. The two quests `DorionQuest/85Quest/DefeatingEliteMonstersI` and `…II` repeat after 168 hours instead of 1 (K228 (3): their titles say "once a week", their rewards are 800 million and 1 billion experience). `Quest::repeat_hours` already holds the changed value. The client follows, because it compares `RepeatableDate`, which the server sends.

**The first rows are written by `ro-import import`, not by a migration** (`tools/ro-import/src/quest_decisions.rs`), because our quest numbers exist only after an import: the 2 overrides and 42 switch rows, all off: the start rows of the 33 sponsor quests, 15 of the placed NPC 7114 (K230 (2)) and 18 that only the event NPC 8100 offers (K236 (2)). The command adds missing rows and never changes one, so a decision is undone by changing its row, not by deleting it.

**Frost Fist and Fire Fist (R20):** the wheel quests name 20112 and 20113, which stand in no level; Narun Tower places 30009 and 30014 under the same names. The loader adds the placed template to every kill task that names the other (`quest/same_monster.rs`: one row per monster, no quest is named; `guessed`). The evidence is the name. The shared `SSID` 8916 proves nothing: 339 of the 1,104 monster rows hold it. `Content::wheel_quests(party, serves)` leaves out a wheel quest with a kill task that no served zone can fill, so the 8 quests come with Narun Tower (T5c) and need no switch row.

- [x] **Step 1: Failing tests:** `a_monster_placed_under_another_number_counts`, `the_wheel_leaves_out_what_no_served_zone_has`, `a_switch_row_offers_the_quest_at_its_npc`, `a_switched_on_delivery_quest_can_be_ended`, `an_import_keeps_the_switch_and_the_override`, `the_two_elite_quests_repeat_weekly`, `a_quest_has_kill_or_bring_tasks_never_both`, `former_paths_resolve_to_the_same_quest`, `a_zone_channel_matches_its_base_zone`, `targets_one_and_two_are_players`, `an_ordinary_quest_ends_at_its_starting_npc`, `a_delivery_quest_ends_only_at_the_other_npc`, `either_of_two_starting_npcs_ends_the_quest`, `a_missing_task_up_type_is_the_default`, `an_unknown_reward_item_fails_the_load_with_the_quest_id`. *(done: d0473b584, 0f78b4383, merged fd091035f; `an_unknown_reward_item_fails_the_load_with_the_quest_id` stands as `an_unknown_item_or_monster_stops_the_boot_with_every_quest`)*
- [x] **Step 2: Real data test**, exact counts: 727 quests, 671 registrations, 626 kill tasks, 646 bring tasks, 1,275 rewards, 140 skill quests, 20 + 20 wheel quests, 516 startable quests without the decided rows and **483** with them, and 33 quests with `is_other_npc`, each with exactly one bring item; 18 quests with an active type 2 row. *(done: test `every_quest_of_the_build_is_loaded` (`ro-content/tests/phase5_quests_real.rs`))*
- [x] **Step 3: Implement.** Known data errors are listed by key in one constant table with the gap id G-P5-07 (bring item 120110001 of the unregistered `Buy_a_weapon`, G-P4-06, never offered; kill target 900554, left out, while its quest stays offered with its other three targets). Registration 392 follows the general rule: a disabled registration without a quest is named, an active one stops the boot. Any other broken reference fails the boot. *(done: d0473b584, 0f78b4383; test `only_the_known_mistakes_are_in_the_data`)*
- [x] **Step 4:** both tests pass; CI `affected,heavy`; commit. *(done: merged fd091035f; green in the p5 batches)*

### Task 3: Rune socket (tcp 0x40, 3 rows, K210 (2))

**Write now:** everything. **Build and prove later:** DB tests, mutation checks.

**Files:**
- Create: `crates/ro-content/src/rune.rs`, `crates/ro-game/src/item/rune.rs`, `crates/ro-game/src/instance/items/rune.rs`
- Modify: `crates/ro-game/src/item/{txn,planner,reason}.rs`, the TCP dispatch of the inventory group
- Test: `crates/ro-game/tests/rune_socket.rs`, `rune_socket_db.rs`

**Written** (`p5-t3`, merged into `phase-5-ahead`); report `p5-t3-report.md`. The request reaches the code through `Effect::RuneRequest`.

**Evidence:** `docs/phase-4/re-sets-runes.md`, "Rune socket 0x40: what the client proves" (code texts, fee table, success rates, slot opening stones).

**Interfaces:** `pub fn plan_rune(player: &Player, req: RuneRequest, runes: &RuneTable, rng: &mut dyn rand::Rng) -> Result<RunePlan, RuneRefusal>`. `RuneRefusal` carries the wire code 0..15. `RunePlan { fee: Gold, consumed: SlotRef, outcome: RuneOutcome }`; `RuneOutcome::{Opened, Unlocked, Written(RuneBonus), Renewed([RuneBonus; 4]), Cleared, Failed}`.

**Rules:**
- **The stone decides what happens**; the request has no operation byte (R6 corrected). The texts of the items in the build say it:

| Stone | Effect |
|---|---|
| 508150107 Tome of Genesis / 508150119 Arcstone of Genesis | creates a permanent / a temporary rune slot |
| 508150106 Tome of Desire / 508150112 Rune Slot Unlock Scroll / 508162000 Shoulder Rune Slot Unlock Scroll | unlocks a locked slot: permanent / temporary / shoulder |
| 508150105 Tome of Destruction / 508150111 Arcstone Removal / 508160000 Shoulder Clear Scroll | clears the slot: permanent / temporary / shoulder |
| 508150101 to 508150104 | writes a permanent rune: Common, Rare, Epic, Unique |
| 508150113 to 508150118 | writes a temporary rune: Common, Rare, Epic, Unique, Legendary, Mythic; only on an item of exactly that quality. **The stone's duration names the bonus:** row = item class x 1,000,000 + duration (`guessed`); rolled is only the lifetime of 30, 60 or 90 days |
| 508161000 / 508163000 | writes one shoulder rune / replaces all four; all four slots must be unlocked and filled |

- Any other stone is refused with code 10. A rune on a filled slot is refused with code 6, a clear of an empty one with code 9 (`guessed`).
- **Number of slots** (official): one on an armour piece, a one-handed weapon or a shield, two on a two-handed weapon; four, locked at first, on a shoulder with reforgeable runes. That makes seven permanent runes without the shoulder. **A temporary slot (508150119, R6 answered):** one per item, and only from upgrade step 9 on for the classes 3 and 5, from step 8 on for 33, 35, 36, 38, 39 and 41; every other class, and the item kinds 0xD2, 0xDC, 0xE6 and 0xF0 (all four kinds of armour), never get one. A refusal is code 5.
- **Quality** (official): a permanent rune may not be of higher quality than the item, code 3. The item texts of the build say the opposite ("can be inserted on rare or below items"); the user decided for the guide (K216 (2)), so there is no setting.
- **Fee** from the client table (`getRuneCostByItemTable`), by item class and stone; removing costs the same as writing. The official list agrees with it: 25 and 50 million for Rare and Epic slots, and its 85 million for a Unique slot equals the client's 100 million less the 15 % of the Battle premium (inferred). One cell differs: writing on a Common item is 1 million in the client and 2 million in the list. The client's value is used, because its window shows it. The premium discount of kind 9 comes from `content.premium_type_override.rune_cost_discount_percent`. A class without a fee is refused with code 3.
- **Success rate** from the client table: Common 60, Rare 70, Epic 80, Unique, Legendary and Mythic 90 percent; stones that open, unlock or clear always succeed. The official text names the same four rates. The 10000 in `content.rune_stone` is not used.
- A failed attempt uses up the stone and the fee and leaves item and rune unchanged: success record with `IsBurnMaterial` true.
- **Bonus choice (K214 (7)):** weapons and armour by relative weight over the sum of the weights, because the sums are 6,300 to 8,200 (`guessed`). For permanent runes `MAXWEIGHTBONUS`, `INTSTAT`, `CURSERESISTANCE` and `MPBONUS` are left out (official, patch 10.0.4), as a list in the settings; `MPSTAT` is another bonus and stays. The tables of temporary and shoulder runes are newer than that patch and are used as they are (`guessed`).
- **A new serial:** a changed item is replaced by itself with a new serial, as the costume bonus does it. A save queued before the commit writes rune flags by serial; with the old serial it could put an old flag on the new socket.
- **Jewellery:** no runes (K216 (1), replaces K214 (7)). Every request for a jewellery class is refused before anything is taken; no roll and no setting is built for it. It is refused **by its kind** (91 to 94): the client's fee table has no row for the jewellery classes 34, 37 and 40, but jewellery of the classes 1 to 3 has a fee there.

- [x] **Step 1: Failing tests:** `each_refusal_has_its_code`, `every_stone_has_its_effect` (all 20), `the_fee_follows_class_and_stone` (all 12 fee cells), `the_premium_discount_is_taken_off`, `the_rates_follow_the_stone`, `a_failed_attempt_burns_the_stone`, `clearing_empties_only_its_slot`, `a_two_handed_weapon_has_two_slots_others_one`, `a_shoulder_has_four`, `a_temporary_slot_needs_its_upgrade_step` (steps 7, 8, 9 for each class group), `a_kind_without_temporary_slots_is_refused`, `a_rune_above_the_items_quality_is_refused`, `a_temporary_rune_needs_the_exact_quality`, `removed_bonuses_never_come`, `jewellery_is_refused_and_nothing_is_taken`, `weights_below_ten_thousand_are_relative`, `the_same_slot_for_item_and_stone_is_refused`, `a_locked_item_is_refused`. *(done: 206edcf91, bf949c21d; merged 7afe6f400)*
- [x] **Step 2: DB test:** `fee_stone_and_rune_commit_together`, `an_unknown_outcome_neither_doubles_nor_loses_the_stone`. *(done: tests `fee_stone_and_rune_commit_together`, `an_unknown_outcome_neither_doubles_nor_loses_the_stone`)*
- [x] **Step 3: Implement** as one Exchange transaction: gold, stone, rune slot of the target, reason `EGoldLossType::RuneCost` (next step). *(done: 206edcf91)*
- [x] **Step 3b: The economy reasons of this phase**, all built here, because five tasks would otherwise change `item/reason.rs`. A server reason exists only where no client enum names it (K133); here none is needed: *(done: e0dd5baf9)*

| Use | Gain | Removal | Gold | Task |
|---|---|---|---|---|
| Quest (accept and turn-in) | `EGiveItemType::QuestDrop` | `DeleteOperationQuest` | `EGoldLossType::Guest` (read as "Quest", `guessed`) | T9b, T11 |
| Rune | – | the item service's removal | `EGoldLossType::RuneCost` | T3 |
| Skill quest | – | `DeleteOperationQuest` (`guessed`) | `EGoldLossType::Skill` (`guessed`) | T16 |
| Gathering | `EGiveItemType::ObjectDrop` | – | – | T15b |
| Slot teleport | – | the item use's removal | – | T18 |

- [x] **Step 4:** after the commit, recalculate stats and gear score; round trip and malformed tests of the three records; CI; commit. *(done: 206edcf91; `ro-protocol/tests/tcp_rune.rs`)*

### Task 4: `ro-script`, the Luau host

**Written** on `phase-5/t4-ro-script`; report `p5-t4-report.md`. **Build and prove later:** the first compile (after T2), all tests, `cargo deny`, the measurements. The contract is `crates/ro-game/src/quest/script.rs` of that branch and `.superpowers/sdd/ahead/lua-api.md`; where this text and the code differ, the code holds.

**Files:**
- Modify: `Cargo.toml` (member; `mlua` `=0.12.3`), `deny.toml` if a licence needs it, the subsystem table (`script`), `crates/ro-game/src/lib.rs`
- Create: `crates/ro-script/` (`lib`, `vm`, `limits`, `loader`, `library`, `index`, `stage`, `quest`, `api/`, `error`), `crates/ro-game/src/quest/{mod,script}.rs`
- Test: `crates/ro-script/tests/{sandbox,limits,reload}.rs`

**Decisions:**
- **Lua runs for every accept and every turn-in** (the user's order, K214 (1), K225): `quest.simple` answers `Standard`, "do what the data says", and Rust does it. Kills are counted without Lua; the `killed` hook runs only for a quest that has one.
- **Send:** instances are `tokio::spawn` tasks, so the VM must be `Send`; hence the feature `send`. No `async` feature: a script never waits.
- **One VM per instance, without any script in it:** the files are read, compiled and checked once; the bytecode is shared by all instances. Every call runs its file afresh, so no `local` of a file and no global survives a call. An instance that starts during a reload gets the set that is current at that moment and then the new one like the others.
- **Limits** (settings, `guessed`): **steps, not time.** A step is one Luau interrupt (call, return, loop turn): 10,000 per call, 40,000 per tick and instance. The same script stops at the same place on every machine and with a clock that stands still (R-ARCH-8). The clock is only a backstop: after 4 ms of a tick the next calls wait for the next tick, and a call of 50 ms is ended and logged as a fault of the host. Also 256 KiB of new memory per call, 16 MiB per VM, 8 requests per call. API functions have a fixed cost: no loops over players, no database.
- **No `pcall`, no coroutines**: a script cannot catch the stop. `sandbox(true)` is set, but the protection is our own list of allowed functions, which is narrower.
- **Room for events (K226 (2)):** Phase 7 adds `event.simple` and `event.define` beside the quest entries, on the same loader, limits and VM. Nothing of it is built here.
- **Errors never reach the tick:** they are values. The request is refused, logged once per second per script with the subsystem `script`, and counted in `ro_script_errors_total{kind}`. A VM that an error made unusable is rebuilt on `spawn_blocking` (`take_rebuild`); until then plain quests go on from the data, quests with hooks answer `Failed`, and kills count as always.
- **Reload:** `reloadlua` checks the complete new set off the tick and hands it to every instance, which swaps it at the start of its next tick. If one file fails, no instance changes and the command answers with file, line and message.

- [x] **Step 1:** note version, feature names and the C++ toolchain need of `mlua` in the report, from its documentation; proven at the first build. *(done: `.superpowers/sdd/ahead/p5-t4-report.md` (`mlua` =0.12.3, Luau 0.748), built green since)*
- [x] **Step 2: Failing tests:** `io_os_require_and_loadstring_are_absent`, `an_endless_loop_ends_after_its_steps` (with a clock that stands still), `the_same_script_stops_at_the_same_step`, `a_parked_thread_refuses_nobody`, `pcall_is_absent`, `a_long_library_call_ends`, `memory_growth_ends_with_memory_error`, `the_vm_answers_after_a_runtime_error`, `nothing_of_one_call_is_seen_by_the_next` (globals and file-level locals), `a_broken_file_keeps_the_old_set`. *(done: dcdc2db93, merged 907e6403d; the names stand as `an_endless_loop_ends_with_timeout`, `the_steps_end_a_run_while_the_clock_stands_still`, `a_slow_machine_refuses_nobody`, `an_endless_loop_inside_pcall_ends_too`, `globals_of_one_call_are_not_seen_by_the_next`)*
- [ ] **Step 3: Implement**; `cargo deny check` is clean; both build scripts work on Windows and Linux. *(open: a Linux build of the scripts is not recorded; `cargo deny` runs at the close's `all`)*
- [ ] **Step 4:** measure the load of the 50 files, the memory of one VM, and one accept of a plain quest; write the numbers in the report. If a limit does not fit, raise the setting and state it. CI; commit. *(open: the report says speed and memory were not measured)*

### Task 5: Haddar and Hagard as ordinary zones

**Write now:** zones, migration, tests. **Build and prove later:** boot with both zones, spawn counts.

**RUNNING** on branch `phase-5/maps` (K219 (2)). That branch owns this text's checkboxes; its results go to `docs/phase-5/maps.md`.

**Files:**
- Create: one content migration for the zones; seed rows in `tools/ro-import/src/seed.rs` (`DEVELOPMENT_ZONES`)
- Modify: `docs/tools/game-servers.md` (rows for an existing database), `docs/data/tables/{zone_map,zone_definition,zone_spawn_group}.md`
- Test: `crates/ro-content/tests/phase5_zones.rs`, `crates/ro-server/tests/zones_boot.rs`, `crates/ro-game/tests/transfer.rs`

- [x] **Step 1: Failing tests:** `haddar_is_zone_3000_with_its_level`, `hagard_is_zone_4000_with_its_level`, `both_zones_have_ground_spawns_npcs_and_a_gate`, `the_lunaskar_gate_leads_to_haddar`, `the_protean_gate_leads_to_hagard`, `the_other_nation_is_refused`, `a_character_saved_there_loads_there`. *(done: fa2ca98db, 90d4bf299)*
- [x] **Step 2: Migration:** `L_HaddarLighlands` becomes the default of 3000; `L_HagardCastle` moves from its candidate row under 3000 to 4000 as default; `L_HagardCastleNew` stays a candidate; zone names, nation and level limits of both follow the gate table; one spawn group each. *(done: fa2ca98db)*
- [x] **Step 3: Endpoints** 6 (UDP 3000, TCP 23000, channel 1) and 7 (UDP 4000, TCP 24000, channel 1) in the seed, plus the statements for an existing database in the document. The bind address stays a setting. *(done: fa2ca98db; endpoints in the seed, `docs/phase-5/maps.md`)*
- [x] **Step 4:** town return and death revive use the level's own start point; where a level has none, the zone's town in Lunaskar or Protean is used (`guessed`, registered). *(done: fa2ca98db; registered in `docs/phase-3/guessed-values.md` (Maps section))*
- [x] **Step 5:** the NPCs of both levels have init seeds: Haddar's exist (K187); add those missing for Hagard by the same rule. Boot the server with both zones; the log shows spawn counts above zero. CI `affected,heavy`; commit. *(done: fa2ca98db; test `both_zones_have_ground_spawns_npcs_and_a_gate`)*

### Task 5b: Every other map (K219 (2))

**Write now:** the packages and `docs/phase-5/maps.md`. **Build and prove later:** one boot per level.

**Running next** on `phase-5/maps`, after T5 and T6. Result: one package per level, listed in `docs/phase-5/maps.md`.

| Group | Zones |
|---|---|
| Open as an ordinary zone here | Narungard 5000, Arden Valley 3500; Narun Tower 19000 by T5c |
| Prepared here, **entry closed** until its Phase 7 task | dungeons: Clan Boss 8000 and 2500, Svaland 8500, Kaleb 9000, Solo Dungeon 16000, Arachne's Den 16500, Darkness Cavern 17000, Abandoner's Cave 17500; events: Sevenfold 7500, Crystal Fortress 10000, Mount Race 11000, Inferno Temple 12000, 8v8 13000, Death Match and Snowball 18000; Exile Island 5500 (Phase 8 Q15) |
| Prepared, cannot open yet | Blood Valley, Mage Tournament, Dark Valley War, Castle Defence War and the clan dungeon carry provisional zone numbers; the real ones come from the recording (K220 (2)) |
| Not opened | the second candidate levels of 1000, 2000, 3000 and 6000 (old or new versions of a served map) |

**A package is:** zone row with default level, ground height, start point, gates that belong to it, spawn groups, monster stats and drops (`guessed`, rule of T6), endpoint rows as documentation for the operator, one boot test.

**The line to Phase 7:** a level's data and its boot are here. Who may enter, when, how often, with whom, the room, its score, its reward and the way back are Phase 7. A closed zone is reached only by a GM.

- [x] **Step 1: Failing tests:** `every_level_boots_with_ground_and_its_spawns` (walks all packages, vacuum guard), `a_closed_zone_refuses_a_gate_and_a_teleport`, `a_gm_reaches_a_closed_zone`, `narungard_and_arden_valley_are_open`, `a_provisional_zone_number_never_reaches_the_wire`. *(done: 45f1405cc..5ae2eaec6; the five tests stand)*
- [x] **Step 2:** packages, one commit per level; spawners of a class that Phase 7 owns (dungeon, wave, event room, tower, monument, portal, hour window) are loaded and stay off. *(done: 5ca58d61b, 0f73458e0, 8682cde12, 5ae2eaec6, eb9181d7a)*
- [x] **Step 3:** the list in `docs/phase-5/maps.md`: per level what is open, what is guessed, which Phase 7 task opens it. CI `affected,heavy`; commit. *(done: `docs/phase-5/maps.md`, e6055ca4e)*

### Task 5c: Narun Tower and level streaming (6 rows, moved from Phase 7 T12)

**Write now:** streaming, zone, floors, tests. **Build and prove later:** boot, the floors in the client.

**Why it can move:** it needs none of Phase 7's rooms. Two needs of the old task are met here: the gate targets of its floors are exported by this task itself (was Phase 7 T2), and the runtime switching of spawn groups (Phase 7 T8) is not used, because all floors spawn at boot. The level has 61 spawners, far below the 3,072 ids of an instance (K148).

**Files:** create `crates/ro-game/src/zone/streaming.rs`; modify `instance/inbound.rs`, `ro-net-ue` (custom net serialization of `UpdateLevelVisibilityLevelInfo`), `tools/ro-uexport` (the gate actors of `L_NarunTower` with their targets), `tools/ro-import/src/seed.rs`, `docs/tools/game-servers.md`. One content migration for the zone.

- [ ] **Step 1: Streaming.** The server knows the sublevels of each served level from the level export; only `L_NarunTower` has any (20 floors). It answers a visibility request of a known package and ignores an unknown one with a violation log. The engine's own source is the shape reference. The floor a player may see is sent when the player enters and changes floor. Tests: `ack_repeats_the_request_id`, `unknown_package_is_refused`, `visibility_list_is_bounded` (64 entries, `guessed`), `floor_change_streams_the_new_floor`, `export_reads_the_tower_gates` (vacuum guard); round trip and malformed input for the 6 rows. *(open: `floor_change_streams_the_new_floor` and `export_reads_the_tower_gates` not found; three streaming rows stay `none` (K320 moves them to Phase 8))*
- [ ] **Step 2: The zone.** Zone 19000 as T5 does it: zone row, one channel, endpoint row, start point, gate, spawns of all floors with the 18 monster stats of T6. Ground: four parts of the tower have height data today; the export is checked floor by floor. Teleport skills stay off there (`is_teleport_skill`). Tests: `narun_tower_boots_with_its_spawns` (vacuum guard), `every_floor_has_ground`, `the_gate_leads_to_the_tower`, `a_character_saved_there_loads_there`. *(open: `narun_tower_boots_with_its_spawns` not found (the spawn ground check covers the tower, b931a778d); the teleport-skill ban is not proven)*
- [x] **Step 3: Floors.** A player starts on floor 1 and changes floor by the tower's gate actors; there is no floor message (RE 7-27). A gate's own level range decides. Where it has none there is no limit in the repository; the player guide's numbers go to the local values file only (K220 (4)). Tests: `a_gate_leads_to_its_floor`, `a_floor_below_its_gates_level_is_refused`. *(done: 024f67c2f, 6fcd11aea; tests `a_gate_leads_to_its_floor`, `a_floor_below_its_gates_level_is_refused`)*
- [x] **Step 4:** the 34 Narun quests pass `startable_quests_can_be_finished_in_a_served_zone` without an exception. CI `affected,heavy`; commit. *(done: merged e522e1799; no Narun quest is in the WAITING list of `startable_quests_can_be_finished_in_a_served_zone`)*

**Deviations (R-PROC-2; recorded after the Phase 5 close audit, B-2, B-4, B-14).**
- `floor_change_streams_the_new_floor` is not written: the design changed. Every floor is a `LevelStreamingAlwaysLoaded` sublevel that the client loads with the level, so the server orders no floor; `the_server_never_orders_a_floor` (`crates/ro-game/tests/udp_join/streaming.rs`) pins that instead (`docs/phase-5/narun-tower.md` section 2).
- `visibility_list_is_bounded` bounds at 512 entries, not 64 (guessed): client 17.0.0 also reports the World Partition cells of six maps, Lunaskar New with 301 (`a_cell_of_the_own_world_partition_level_is_answered`, `the_bound_holds_every_cell_of_the_largest_world_partition_level`).
- `export_reads_the_tower_gates` does not exist yet: the floor gates are content 0280's seed from the 2026-12-04 level file; the import from the 17.0.0 export is G-P5-22.
- `narun_tower_boots_with_its_spawns` is written as `narun_tower_spawns_on_every_monster_floor` (`crates/ro-content/tests/phase5_zones/narun_tower.rs`).
- Task 5b's `a_closed_zone_refuses_a_gate_and_a_teleport` is written as `a_closed_zone_refuses_a_gate`: the gate is the only player-made move into another zone so far; World's check for Phase 6's Summon, Recall and party transfers is Phase 6's (`docs/data/tables/zone_entry_closed.md`).

### Task 6: Monster stats and the Death Valley spawns

**Write now:** the migration with the stats and drops. **Build and prove later:** the target test (needs T2), boot.

**RUNNING** on branch `phase-5/maps` (K219 (1)).

**Files:** one content migration; `docs/data/tables/npc_stat.md`; `docs/phase-3/guessed-values.md`; Test: `crates/ro-content/tests/phase5_monsters.rs`

- [x] **Step 1: Failing tests:** `every_kill_target_of_a_served_zone_has_stats` (after T2 and T5; it walks `QuestCatalog` and the spawn slots), `death_valley_spawns_are_enabled`. *(done: 2de2cd1e3, a1f06e415)*
- [x] **Step 2:** stats for the 31 missing Haddar and Hagard monsters (of 70001 to 70036), for 84101 in Death Valley, for the wheel bosses 20112 and 20113, and for the 18 Narun Tower monsters. Rule: `npc_stat.md` §7 (K161). Every value is `guessed`. *(done: 2de2cd1e3 (content 0111); registered guessed)*
- [x] **Step 3:** set `content.spawn_group.is_enabled` of the Death Valley level to true. Decided (K219 (1)); the stats stay `guessed`. This closes G-P3-140; Phase 7 only tests it. *(done: 2de2cd1e3, 718e247cd)*
- [x] **Step 4:** drops for the new monsters from their data lists with the K172 placeholder chances. CI `affected,heavy`; commit. *(done: `ro-import copy-drops` gives every monster its list with the K172 placeholder (`docs/phase-5/maps.md`))*

### Task 7: Party core (13 rows)

**Write now:** T7a (in work), then T7b; the comparison with the captured frames, which is reading only. **Build and prove later:** all tests, CI.

Two halves. **T7a** has no wire and starts at once. **T7b** does not wait for the peer's Q9 (answered): sub-ops and fields come from the catalog, the rules below are ours. The frame array is known (R2, `docs/phase-6/re-party.md`): full roster by `ClinetSendPartFrame`, one member added by `ClinetSendInsertPartFrame`, removed by `ClinetRemovePartFrame`.

**The invite (R1, `docs/phase-6/re-party.md`):** `party_invite` carries one i32, the invited player's id. `ClinetStatePartyInvite(LeaderName, i32)` carries the **party id**; the client stores it as `InvitePartID` (0x3FC), and accept and decline send it back.

**Files:**
- Create: `crates/ro-game/src/party/{mod,book,view,wire}.rs`, `crates/ro-game/src/world/party.rs`, `crates/ro-game/src/instance/party.rs`
- Modify: `crates/ro-game/src/world/{mod,handle,transfer,lifecycle}.rs`, the actor record (`PlayerPartId`, `isPlayerPartLeader`), TCP 0x27 dispatch, `zone/udp_join/calls.rs`
- Test: `crates/ro-game/tests/{party,party_wire}.rs`

**Facts:** seven of the eight Blueprint party commands are empty stubs; the real flow is native TCP 0x27. On the client a player is in a party when `PlayerPartId > -1`. The client keeps the members in `PartObject.PartUser[]`, keyed by that id. The server owns the party.

**Interfaces (produces; Phase 6 builds on them):**

```rust
pub struct PartyId(pub i32);        // wire value, given out at the first invite; -1 on the wire = none
pub struct PartyMember { pub character: CharacterId, pub player_id: i32, pub name: String,
                         pub class: u8, pub level: u8, pub awake_level: u8, pub channel: Option<ChannelKey>, pub vitals: PartyVitals }
pub enum PartyCommand { Invite { to: CharacterId, mixed_nations: bool }, Accept(PartyId), Decline(PartyId), Leave,
                        Kick(CharacterId), Promote(CharacterId), Disband,
                        Refresh,                 // `by` carries the new level, class, awakening or name
                        Vitals(PartyVitals),     // what the frame shows of the member
                        Resync }                 // answered by `Changed` to this member's instance
pub struct PartyVitals { pub max_hp: i32, pub hp: i32, pub max_mp: i32, pub mp: i32,
                         pub needs_equipment_repair: bool, pub needs_weapon_repair: bool }
pub enum PartyUpdate {
    Invited { party: PartyId, leader_name: String, to: CharacterId },
    Declined { by: CharacterId, to: CharacterId },
    Changed { view: PartyView, cause: PartyCause, who: CharacterId },
    Ended { id: PartyId, members: Vec<CharacterId> },
}
pub enum PartyCause { Joined, Left, Kicked, Promoted }
pub enum PartyInput { Update(PartyUpdate), Refused { by: CharacterId, reason: PartyRefusal } }
pub struct PartyView { pub id: PartyId, pub leader: CharacterId, pub members: Vec<PartyMember>, pub version: u64 }
pub struct PartyBook { /* in World, memory only */ }
impl PartyBook {
    pub fn apply(&mut self, by: &PartyMember, command: PartyCommand, now: Instant) -> Result<Vec<PartyUpdate>, PartyRefusal>;
    pub fn sweep(&mut self, now: Instant) -> Vec<PartyUpdate>;      // old invites, absent members
    pub fn party_of(&self, character: CharacterId) -> Option<&PartyView>;
}
impl WorldHandle {
    pub async fn party_command(&self, by: PartyMember, command: PartyCommand) -> Result<Result<(), PartyRefusal>, WorldError>;
    pub fn subscribe_party(&self) -> broadcast::Receiver<PartyUpdate>;   // services outside the tick only (chat, Phase 6)
    pub async fn party_of(&self, character: CharacterId) -> Result<Option<PartyView>, WorldError>;
}
impl Instance { pub fn party_of(&self, character: CharacterId) -> Option<&PartyView>; }
// how a tick sends a command without waiting; the World implementation spawns the send, like TransferPort
pub trait PartyPort: Send + Sync + std::fmt::Debug { fn send(&self, by: PartyMember, command: PartyCommand); }
// updates and refusals come back as InstanceInput::Party(PartyInput)
```

This plan owns these types; "Interface expected from Phase 5" in the Phase 6 plan follows them.

**One path to an instance:** World sends `InstanceInput::Party` to each instance that holds a member; it is applied at a tick boundary, and an update with an older `version` is ignored. An instance never uses `subscribe_party` and never awaits `party_of`. When a member enters an instance, or its input queue was full, the instance sends `Resync` through the port.

**What World does not know:** it holds only name and nation of a player, so the instance fills `by: PartyMember` from its player and sends `Refresh` when level, class, awakening or name changes. The six live fields of the frame come as `Vitals`: at most one per member every 2 seconds and only when a value changed (`guessed`, a setting); World passes them to the instances that hold another member. A member who is absent is shown with the last values.

**The party's target** is Phase 6's (its Task 4): it adds `PartyCommand::SetTarget(Option<ActorId>)` and `PartyInput::Target` beside these types. T7 builds neither; it only keeps the handling of commands and inputs in one place each, so that an arm can be added.

**Ids:** `CharacterId` is `i64`, the wire id `i32`. The conversion is checked when the member is built; a character whose id does not fit is refused as inviter and as target, with an error in the log.

**Rules** (`guessed`: the server's checks, order, times and size are not in the client; each is a setting):
- At most 8 members (official). The party exists from the first accepted invite; the inviter is the leader.
- An invite lasts 30 seconds; one open invite per invited player, so the server finds it by the invited character. The id the client echoes is the `PartyId` of the invite and is only compared with the open one.
- Same nation only, except where the inviter's instance allows both nations: official for Crystal Fortress War. `PartyCommand::Invite` therefore carries `mixed_nations: bool`, set by the instance from its zone rules; it is false in every zone of this phase, and Phase 7 sets it for its events. Inviting yourself, a player already in a party, or as a non-leader is refused.
- The leader leaves: the longest-standing member becomes leader. One member left: the party ends.
- A zone change keeps the membership. A disconnect keeps it for 60 seconds (K223 (3), a setting), then the member leaves. A server restart ends all parties.

- [x] **T7a Step 1: Failing tests:** `an_accepted_invite_forms_a_party`, `an_expired_invite_is_refused`, `the_ninth_member_is_refused`, `only_the_leader_kicks_disbands_and_promotes`, `the_leader_leaving_promotes_the_oldest_member`, `the_last_member_ends_the_party`, `a_zone_change_keeps_the_party`, `two_accepts_of_one_invite_add_one_member`, `a_party_id_without_an_invite_is_refused`, `the_other_nation_joins_only_where_the_zone_allows_it`, `a_kick_and_a_leave_carry_their_cause`, `an_older_version_is_ignored`, `an_instance_with_a_full_queue_recovers_the_party`, `a_level_up_reaches_the_other_members`, `the_frame_of_a_member_elsewhere_shows_its_health`, `vitals_are_sent_at_most_every_two_seconds`, `an_id_beyond_the_wire_is_refused`, `a_lost_member_keeps_the_place_for_sixty_seconds`. *(done: 4592c4c78, c6f6b90b8; merged 45073d33d)*
- [x] **T7a Step 2:** implement `PartyBook` and the view distribution; merge. *(done: 4592c4c78)*
- [x] **T7b Step 3: Failing tests** for the records: invite → popup; accept → membership on every member, frames, log line 4 (join); decline 1, kick 2, left 3. `a_member_in_another_zone_gets_the_change_too`, `hp_mp_and_status_reach_the_members_only`, round trip and malformed input for all 13 rows. *(done: 4592c4c78; `ro-game/tests/party_wire.rs`)*
- [x] **T7b Step 4:** implement everything but the frame array of `ClinetSendPartFrame` and `ClinetPartyInviteUI`, whose moment is not known (R17): encoder and round trip are built, nothing sends it. The popup is `ClinetStatePartyInvite`. *(done: 4592c4c78; `ClinetPartyInviteUI` built and never sent (b3a22149e))*
- [x] **T7b Step 5:** the frame array, element `MMOPartyFrame` with its 12 fields (R2). `PlayerID` (i32) is the character id and the stable key of a member; `RepID` (i64) is the `IRep` of the member's pawn, the replication id our 0x03 spawn already carries, 0 when the viewer does not see it (`docs/phase-6/re-party.md`). Before coding, compare both with the captured party frames of proxy-26000 and note the result in the catalog. CI; commit. *(done: 4592c4c78; test `a_join_brings_the_whole_party`)*

---

## Wave 1

### Task 8: Quest log, load and save

**Write now:** everything. **Build and prove later:** `sqlx prepare`, DB tests, the mutation check of every row condition.

**Files:**
- Create: `crates/ro-db/src/repo/quest.rs`, `crates/ro-game/src/quest/{mod,log}.rs`
- Modify: the character load, `CharacterSnapshot`, `crates/ro-db/src/repo/memory`, `crates/ro-game/src/persist/{mod,queue,writer}.rs` (`PersistJob::Quest`, `JobKind::Quest`), `crates/ro-game/src/instance/tick/persist.rs`
- Create: one game migration: unique index on `game.player_event_timing (character_id, data_type)` where `character_id` is not null; the columns `owed_experience` and `owed_battle_points` of `game.quest_progress` (used by T11)
- Test: `crates/ro-db/tests/quest_repo.rs`, `crates/ro-game/tests/quest_log.rs`

**Interfaces (produces):**

```rust
// Timestamp = jiff::Timestamp
pub struct QuestLog { accepted: Vec<AcceptedQuest>, completed: BTreeMap<QuestId, CompletedQuest>,
                      pending_accepts: Vec<(TxnId, QuestId)>, owed: BTreeMap<QuestId, OwedMark> }
pub struct CompletedQuest { pub quest: QuestId, pub stored_hash: QuestHash, pub accepted_at: Timestamp, pub completed_at: Timestamp,
                            pub count: i32, pub repeatable_at: Option<Timestamp> }
pub struct AcceptedQuest { pub quest: QuestId, pub tasks: [i32; 5], pub accepted_at: Timestamp,
                           pub expires_at: Option<Timestamp>, pub repeatable_at: Option<Timestamp>, pub count: i32, pub turn_in: TurnInState }
pub enum TurnInState { Open, Pending(TxnId), Unknown }
impl QuestLog {
    pub fn accepted(&self) -> &[AcceptedQuest];
    pub fn index_of(&self, quest: QuestId) -> Option<usize>;
    pub fn has_hash(&self, hash: QuestHash, catalog: &QuestCatalog) -> bool;
    /// By quest id, by the hash stored in the row, and by the hash the quest has today.
    pub fn has_finished(&self, quest: &Quest) -> bool;
}
```

A `pending_accept` counts for the hash rule and the limit; it is never sent and never saved.

**Save rules (anti-dupe):**
- **The quest part of a save can never fail the save.** `quest_progress` has a unique index on the character and the hash of its open rows, and 727 quests share 430 hashes: one stale open row would make every save of the character fail for good. So the insert is `ON CONFLICT DO NOTHING` without a target, updates carry the conditions below, and **each quest row is written in its own savepoint**: a constraint error (the hash index on a reopening update, a foreign key, a check) rolls back that row only and counts as not written. Any other database error fails the save as today. The clearing of owed values is not in a savepoint: it stands and falls with the experience. A row that was not written stays marked as changed and is logged at `error` with character and quest id, once per quest and session.
- A snapshot writes only the quests changed since the last confirmed save (K171); see "Owed values and marks".
- A snapshot may insert an accepted quest and raise its counters. It **never** changes `count` or `completed`: its update has the condition `completed = 0 AND count = <the count in memory>`. Taking a finished quest again is the one exception: it requires `accepted_at` later than the stored `completed_at`.
- Completion is written only by the turn-in transaction (T11).
- `count` in the database only grows until a reset deletes the row, also for a quest taken again (the official accept starts its record at 0; the wire shows the stored count, `guessed`).
- Abandon, a wheel spin, a GM reset and a daily reset are durable at once: `PersistJob::Quest(QuestJob)`, never coalesced, in the character's order. `QuestJob::{Abandon, Spin, Reset}` each run in one database transaction and carry a `done` sender, as `ItemTxnJob` does. A job that ends without a commit disconnects the player by the rule for a refused write-behind item transaction (K145), so memory and database agree again. Except `Spin`: it changes memory only after the commit, so a refused spin disconnects nobody (T14); an unknown one does. Only counters and accepts without an item travel with the snapshot.
- A quest whose turn-in is `Pending` or `Unknown` is left out of every snapshot, the final save included. So a late or unknown commit cannot be undone by a save.
- An abandoned quest is deleted only when it was never completed (`count` = 0 and `completed_at` NULL, both in the `WHERE`), otherwise set back to completed with `completed_at`, `count` and `repeatable_at` untouched. Both use the same `count` condition.
- **Completed rows are loaded whole**, those of quests the build no longer has included: they count by their stored hash. If the quest rows cannot be read, the entry fails.
- A row of a quest that the build no longer has is treated as cancelled at load, with one warning. Every cancellation at load (removed quest, expiry, reset) queues its `QuestJob` in the order below.

**Owed values and marks:**
- `QuestLog` keeps `owed: BTreeMap<QuestId, OwedMark>` with `OwedMark { count: i32, experience: i64, battle_points: i64 }`, set when the values are granted (after a turn-in or at load). It is apart from the accepted and completed entries, so an abandon or a retake does not touch it.
- `CharacterSnapshot` gets `quests: Vec<QuestRow>` and `owed_cleared: Vec<(QuestId, i32)>`. Every save, the final one included, carries **all** changed rows and **all** unconfirmed owed marks. Nothing is taken from the player when a save is queued: a snapshot with either list goes out as `NoticedSnapshot`, and its word removes exactly the marks (quest, count) and row versions it carried, as `confirm_premium_deletions` does. A closed word leaves them for the next save.
- The clearing is `WHERE character_id = … AND quest_id = … AND count = …`. It sets `owed_experience` to 0 only when this save wrote `experience`, and `owed_battle_points` only when it wrote `loyalty` and `loyalty_monthly`. A save whose `awake_level` condition did not hold has not written the experience. A save without points clears nothing. **From Phase 6 T12 on** battle points are saved as a difference (`PointDelta`): then `owed_battle_points` is cleared only by the save that carries the difference the owed points went into, and a save repeated without it clears nothing. That task changes this line; the interface here stays. What a save did not clear stays marked: the word carries what was cleared.
- The load reads the character row and the quest rows from one snapshot: `load_entry` runs at `REPEATABLE READ`.
- **Order at load:** owed values are granted; a save that clears them is queued; then the `QuestJob`s of the cancellations and resets; then everything else. A reset deletes only rows whose owed values are 0; a row that still has one refuses the job. **That refusal is normal and disconnects nobody**: nothing changed, and the job is queued again when the mark is confirmed.

- [ ] **Step 1: Failing tests:** `counters_survive_a_relog`, `a_snapshot_cannot_reopen_a_completed_quest`, `a_final_save_after_an_unknown_turn_in_writes_no_quest_row`, `a_repeated_quest_can_be_reopened`, `an_abandoned_quest_is_gone_after_a_relog`, `an_abandoned_repeat_keeps_its_completion`, `an_abandon_never_deletes_a_finished_row`, `a_late_save_cannot_reopen_a_finished_quest`, `a_changed_hash_keeps_the_quest_finished`, `a_removed_finished_quest_still_counts_by_hash`, `a_failed_quest_load_refuses_the_entry`, `a_removed_quest_loads_as_cancelled`, `quest_jobs_keep_the_order_with_snapshots`, `a_stale_open_row_of_the_same_hash_does_not_fail_the_save`, `a_removed_quest_is_closed_in_the_database_at_load`, `a_dropped_abandon_disconnects_the_player`, `an_unchanged_quest_is_not_written`, `a_stale_open_row_does_not_fail_the_save_that_reopens_a_quest`, `a_dropped_clearing_save_is_sent_again`, `a_save_that_leaves_out_experience_keeps_it_owed`, `a_login_with_an_owed_value_and_a_due_reset_pays_once`, `clearing_touches_no_other_character`. *(open: `a_final_save_after_an_unknown_turn_in_writes_no_quest_row` and `a_save_that_leaves_out_experience_keeps_it_owed` not found)*
- [ ] **Step 2:** implement; `cargo sqlx prepare`; mutation-check the two conditions (remove each: a named test fails). *(open: implemented (8102812e4, merged e433cb6e9); the mutation check is not recorded)*
- [x] **Step 3:** CI `affected`; commit. *(done: merged e433cb6e9; green in the p5 batches)*

---

## Wave 2

### Task 9a: Accept rules, abandon and the quest lists (7 rows)

**Written** on `phase-5-ahead`; report `p5-main-report.md`. **Build and prove later:** every test, CI.

**As built, where it differs from the text below:**
- `can_accept(player, quest, &place, catalog, &settings, now)`; `QuestSettings { maximum_accepted: 5, script_wait: 2 s }` in code until the mechanics keys change. `QuestEffect` has `Accept` and `Abandon`; later tasks add cases. `quest/context.rs` builds the `QuestContext` for every hook, `instance/quest_scripts.rs` holds the script host and its replacement.
- **A quest has a NetGUID.** The server names a quest by a NetGUID of the instance, exported with its path. Once the client has that export it sends the bare number and no path. So every request (T11, T18 too) reads its quest through `Instance::named_quest`, never through the path alone. `QuestCatalog::by_path` ignores case, because the client's name table keeps the spelling it met first.
- **The lists are bounded:** at most 380 entries go into `UpdateAcceptedCompletedQuests`. A bunch above 64 KiB is refused by the engine, and that would close the connection at every login. `UpdateCompletedQuestInfo` (T13) needs the same bound.
- An accept with an item request of its script is refused until T9b, like a delivery.

Rows (7): `AcceptQuest`, `ClinetNewAcceptQuest`, `ClinetCoplateAcceptQuest`, `ServerGiveQuest`, `ClinetGiveQuest`, `GetServerQuest`, `UpdateAcceptedCompletedQuests`.

**Files:**
- Create: `crates/ro-game/src/quest/{rules,wire}.rs`, `crates/ro-game/src/instance/quest.rs` (`quest/script.rs` comes from T4)
- Modify: `player/rpc_out.rs` (real lists in `quest_state`), `zone/udp_join/calls.rs`, `npc_interaction.rs` (`NpcFunction::Quest`), `effect.rs` (`Effect::Quest(QuestEffect)`), `instance/tick/apply.rs`
- Test: `crates/ro-game/tests/quest_accept.rs`, `quest_wire_golden.rs`

**Interfaces (produces):**

```rust
pub fn eligible(player: &Player, quest: &Quest) -> Result<(), AcceptRefusal>;       // step 2 only; the wheel uses it alone
pub fn can_accept(player: &Player, quest: &Quest, place: &AcceptPlace, catalog: &QuestCatalog, rules: &QuestSettings,
                  now: Timestamp) -> Result<(), AcceptRefusal>;
pub struct AcceptPlace { pub npc: NpcId, pub zone: ZoneId }   // the instance has already passed the NPC gate
// QuestScripts, QuestHook, ScriptAnswer, QuestAction, QuestContext, QuestNeeds, DataOnlyScripts: T4, quest/script.rs
pub enum QuestEffect { Accept{..}, Abandon{..}, Progress{..}, TurnIn{..}, Expire{..}, Reset{..} }
```

**The way through Lua:**

| Hook | When | Runs for | May |
|---|---|---|---|
| `CanAccept` | after the Rust checks | quests with that hook | refuse |
| `Accepted` | while the accept is planned | **every quest** | give and take items, progress, say |
| `Killed` | after the Rust credit | quests with that hook | progress, say |
| `CanTurnIn` | after every other check, before the tasks are checked | quests with that hook | refuse, waive a task |
| `TurnedIn` | while the turn-in is planned | **every quest** | give and take items, say |

The answer is `Standard(requests)`, "do what the data says and these besides", or `Refuse(text)`. For a plain quest `quest.simple` answers `Standard` with no request, and the data-driven Rust function does the accept or the turn-in. `GiveItem` and `TakeItem` join its transaction, `Say` and `AddProgress` are applied after the commit, all are dropped on a refusal. A quest with an item request always takes the transaction path. A reload between plan and commit changes nothing: the requests are already values.

**No answer:** `Failed` or `Missing` refuses the accept or the turn-in, and a kill counts all the same. `OverBudget`: an accept or turn-in waits in the instance, one request per player, and is asked again in the next tick, checks first (`begin_tick` renews the budget); after `Failed` the instance takes `take_rebuild` and runs it on `spawn_blocking`. A waiting request is dropped with the player, or after 2 seconds with a log line (`guessed`). A `Killed` call waits in a queue of 256; beyond that it is dropped and counted.

`Say` is sent as `Client_ReceiveSystemMessage` (implemented, `verified`) with message type 6, as the official bodies do for a notice to one player.

**Quests that are not offered (K219 (3)):** 113 are disabled in the official registration, 98 have none. They are loaded, scripted and tested, and `can_accept` refuses them. Each can be switched on by one row of the server's own table `content.quest_offer_switch` (quest, giving NPC, zone, on or off). `quest_registration.status` cannot be the switch: that table is imported, and the next import would undo a change. A quest without a registration needs the NPC in its row. T2 loads the table, `is_offered`, `offered_by` and `ends_at` use it. Test here: `a_switched_off_quest_is_refused`; the rest is T2's. The client builds its dialogue from its own registrations, so an official quest that is off there may stay invisible in the NPC's list until the client is told: seen in the live test, not promised.

**The NPC gate:** `NpcFunction::Quest` is allowed for every NPC type (the registration decides), within `NpcInteractionRangeCm`.

**Accept order (the official body):**
1. The quest reference resolves to a `QuestId`; the NPC gate passes; that NPC offers the quest in this zone.
2. `IsAcceptQuest`: nation, level, gear score, action points, premium, equipment, monthly battle points. It is the eligibility check, not "already accepted".
3. `HasQuest`: not accepted already. The hash rule of `quest_progress.md` is checked with it, `friend_quest_hash` included.
4. `HasFinishQuestLock`: the hash of `lock_quest_id` is finished. This lock ignores repeat times.
5. `HasFinishQuest` (`has_finished`, T8): not finished, or `is_repeatable_quest` (18 quests, all with `repeat_hours` 0), or `repeat_hours` above 0 and `repeatable_at` passed. The rule covers the quest and every completed quest with the same hash (0x1455C8150).
6. Server rules: fewer than `quest.max_accepted` accepted quests (setting, 5, `guessed`: no client code enforces a limit, but the quest list has the text "You can have 5 quest at max"); not in the disabled hash list.
7. Delivery quests: T9b. Until it is merged they are refused.
8. Append: empty counters, `accepted_at` now, `expires_at` from `quest_expiration_minute`, the group; send `ClinetNewAcceptQuest`.

**`ClinetCoplateAcceptQuest(Index)`** belongs to the turn-in, not to the accept (capture of 2026-12-22, `docs/phase-5/re-turn-in-answers.md`; T11 sends it).

**Abandon:** `ServerGiveQuest` finds the quest, removes it from the list, and sends `ClinetGiveQuest(index before the removal)`, then the refreshed lists. A quest with a turn-in under way cannot be abandoned.

A refusal sends nothing (`guessed`): the client has checked the same rules.

- [x] **Step 1: Failing tests:** `a_finished_quest_cannot_be_taken_again` (every quest that may not be repeated, vacuum guard), `the_other_nations_copy_counts_as_finished`, `two_accepts_in_one_tick_take_one`, `every_accept_asks_the_script_once`, `a_script_without_an_answer_accepts_nothing`, `an_accept_over_the_budget_runs_in_the_next_tick`, `a_waiting_accept_ends_with_the_player`; one per refusal above (named `accept_refuses_<reason>`), `the_order_of_the_checks_is_the_official_one`, `accept_appends_with_fresh_counters`, `abandon_sends_the_old_index`, `abandoning_an_unknown_quest_does_nothing`, `the_limit_setting_holds`, `a_repeatable_quest_can_be_taken_again_at_once` (also after a relog), `a_finished_quest_of_the_same_hash_blocks`, `an_npc_that_does_not_offer_the_quest_is_refused`, `the_list_after_login_equals_the_log`, `apply_checks_again_after_two_accepts_in_one_tick`. *(done: 33bc97e99)*
- [ ] **Step 2: Wire tests:** round trip and malformed input; the quest object is written as its asset path; `QuestHash` and `QuestGroup` guard test against the prototype's error. *(open: the round trip and malformed tests of the quest records were added by the close audit (D-2, 5d6d2b548), not yet run)*
- [x] **Step 3:** implement; CI; commit. *(done: 99c6470d5, 8e9cdf5d0)*

### Task 9b: Delivery accept, script items and the nation change

**Write now:** everything. **Build and prove later:** DB tests, mutation checks.

No row of its own; it completes `AcceptQuest`.

**Written** on `phase-5/t9b-t11-turn-in`, with Tasks 11 and 14; report `p5-t9b-t11-t14-report.md`. **As built, where it differs from the text below:** the rules of the row are Rust functions both repositories ask (`ro-db/src/repo/quest_txn.rs`), over a locked row; `ItemTxn::with_quest` carries `ro_db::QuestWrite`; an item counts as held wherever it lies (bag, worn, bags, bank); an accept without an item that moves stays without a transaction; the tests are in the binary `quest_accept` (`delivery.rs`, `turn_in.rs`, `wheel.rs`), in `save` and in `ro-db::quest_repo`, not in files of their own.

**Files:** modify `item/{txn,planner,reason}.rs`, `ro-db/src/repo/item_pg.rs`, `quest/rules.rs`, `instance/quest.rs`, the nation change; Test: `crates/ro-game/tests/quest_delivery.rs`, `quest_delivery_db.rs`

**The body `QuestAcceptSucces`** (the 33 quests with `is_other_npc`): no empty slot gives `Inventory  Full`; fewer empty slots than bring tasks gives `Inventory Emty Slot Min N`, both through `InventoryFullError` (implemented). Otherwise each bring item the player holds none of is **given**, in the amount to bring.

- `ItemTxn::with_quest(QuestWrite)`, carried by `ItemTxnRecord` and `Outcome::carry_out` like `with_awake`. `QuestWrite::Accept { quest, accepted_at, expires_at }`: no row, insert; a completed row that may be taken again, update where `completed = 1 AND count = <memory>`; anything else refuses the transaction. T11 adds `QuestWrite::Complete`.
- The quest is a `pending_accept` until the commit; the client sees item and quest together after it. It cannot be accepted, abandoned or turned in meanwhile.
- An abandon does not take the item back (the body does not). So accept, bank, abandon, accept could give it again without end. All 20 items were checked in the build: they sell for 0, are not countable, no other quest wants one, and no recipe, shop, exchange or dismantling table names one. The given item also carries flag 21, `ITEM_FLAG_NOT_TRADEMERCHANTBANK` (`guessed`, our rule).
- **An item a script gives at the accept** follows the same rule: only when the player holds none, and with flag 21. So abandoning and accepting again earns nothing.
- A nation change is refused with code 4 while a quest is accepted or pending (G-P4-152; official: all quests must be abandoned first), and also while another character of the account has an unfinished one (K252 (2)): judged in the transaction, the scroll is kept, a chat line says whose quest it is. A GM's nation change is not refused.

- [ ] **Step 1: Failing tests:** `a_delivery_quest_gives_its_item_once`, `a_delivery_item_already_held_is_not_given`, `a_full_bag_accepts_nothing`, `the_missing_slots_are_named`, `a_script_item_joins_the_transaction`, `repeated_accepts_make_no_gold`, `a_script_item_is_given_once_over_repeated_accepts`, `a_script_cannot_reopen_a_quest`, `a_pending_accept_counts_for_the_limit`, `a_nation_change_with_a_quest_is_refused`. *(open: `repeated_accepts_make_no_gold` not found)*
- [x] **Step 2: DB tests:** `item_and_quest_commit_together`, `an_unknown_outcome_gives_at_most_one`. *(done: tests `item_and_quest_commit_together`, `an_unknown_outcome_gives_at_most_one`)*
- [ ] **Step 3:** implement; mutation-check the row condition; CI `affected`; commit. *(open: implemented (1a13b5687, 1b3261dee); the mutation check is not recorded)*

### Task 16: Skill quests and skill transfer (5 rows)

**Written:** the paid part and the class change by T8, the Skill Recovery Scroll on `phase-5/t12b-t16-t18`. **K232 replaces K230 (1) below:** a change of nation closes the skills and keeps them; `Server_CharacterSkillTransferRequest` (the OK of the client's dialog 31) uses the scroll 389046000, which moves every row of the other nation to its counterpart. Codes: 0 done, 1 no scroll, 2 nothing to move, 3 busy, 4 not written.

**Write now:** everything. **Build and prove later:** DB tests, the skill matrix.

Rows: `ClinetRecvSkillOpen`, `NativeServerPlayerSkillQuest`, `OpenClinetPlayerSkillQuest`, `Server_CharacterSkillTransferRequest`, `Client_CharacterSkillTransferRequestResult`.

**Files:** create `crates/ro-game/src/quest/skill.rs`, `crates/ro-game/src/instance/skill_quest.rs`, `crates/ro-db/src/repo/skill_unlock.rs`; one game migration, the page of `character_skill_quest`; modify `item/txn.rs`, the character load, `player/load.rs`, the Phase 4 transfer stub, the class change and the nation change; Test: `crates/ro-game/tests/skill_quest.rs`, `skill_quest_db.rs`

**What is known:**
- 140 skills have a skill quest: 22 for each mage master class, 20 priest, 16 rogue, 12 warrior, in both nations. All of them carry `TargetAction` 1, and so do 5 skills without a quest.
- The price: level 60 to 85, 10 to 65 million gold and 10 to 40 "Skill book" (389044000), or one "Tome of ability" (389045000) without gold (`content.skill_quest`, `skill_quest_cost_item`).
- **There is no NPC** (R14 revised; the user remembered it, K230 (4)): the player right-clicks a skill book, and the client sends `NativeServerPlayerSkillQuest(skill quest asset, payment)`. Books drop in dungeons (389044000 is a grade 1 dungeon drop).

**The unlock, from the database to the cast (K228 (2)):**

| Question | Answer |
|---|---|
| Where | `game.character_skill_quest`, one row per character and skill; the key makes a second unlock impossible |
| Who loads it | the character load, in the snapshot of T8's `load_entry`; `player/load.rs` fills `Player::unlocked_skills`, which is empty today. If the rows cannot be read, the entry fails: never an open skill, never a silently closed one |
| Who writes it | only the transaction that takes gold and books: a rider `ItemTxn::with_skill_unlock`, carried like `with_awake`. No save writes this table, so a late save cannot change it. Memory follows the commit; an unknown outcome takes the player off (K145) and the next login reads the truth |
| Who checks it | the gate that exists (K221, player-helper branch: `MagicBase::needs_unlock` against `unlocked_skills`), at **every** cast, by hand, from the bar or by the assistant. T16 adds no second gate and no setting. Until it is merged all 140 stay refused |
| What the client gets | `ClinetRecvSkillOpen` is written from the same `unlocked_skills` field, at login (`GetServerQuest`), after every unlock, transfer and nation change; so its window and our gate cannot differ |
| Change of class (K232 (2)) or nation (K232 (1)) | a class change: as many quest skills are open as were open before, lowest level first, free of charge (below); a nation change closes the old nation's skills and keeps them, and only the Skill Recovery Scroll moves them (below) |
| Which rows the client gets | those of the present class and nation; the gate asks for the class too |
| Skill reset, by the player, at load or by a GM (K184) | gives back points only; unlocks stay. A skill needs both its points and its unlock |
| Skills with `TargetAction` 1 but no quest (5) | nothing can unlock them, so as a player's own skill they are closed; where a mount, a pet or an item gives the skill, that entry decides, not the unlock (K221) |

**New columns (approved, K230 (3); the table is empty):** `unlocked_at` timestamptz not null default now(), and `unlock_source` smallint not null (1 gold and books, 2 tome, 3 change of class or nation) with a check: a paid skill can be told from a given one.

**Rules:**
- **Opening a skill** (`NativeServerPlayerSkillQuest`) checks class, nation, level, that it is not open yet, that the player is alive, not busy and not changing zone, and the payment: 1 takes the items of group 1 and `GoldReward`, 2 the items of group 2 and `SecondaryGoldReward` (`QuestRobItem`, 0x1455CF2F0: the gold is **taken**). Any other value is refused. The class must match exactly and the level reach `QuestPlayerLvl`. One Exchange transaction removes the items and the gold and inserts the row. Then `ClinetRecvSkillOpen` with the whole list. A refusal changes nothing and is told by a system message (`guessed`).
- **The window (R19 answered):** the player chooses the skill in the skill tree (`SkillMenusuUI_C`, a locked skill opens its quest view); the book is only the price. The request names the `SkillQuest` **asset**, an object, not a skill id (T1 read its registration record); the handler reads it so. Whether it opens by itself or waits for `OpenClinetPlayerSkillQuest(SkillId)` is not proven (rest of R19). The server needs neither: it checks the skill named in the request. The record is built and tested, and nothing sends it until that is known.
- **Change of class (K232 (2), our own rule; K230 (1) for the nation is replaced):** in the transaction of the change itself. N = the number of quest skills open for the old class. Skills of the new class whose level is reached are opened, lowest level first, then by id, until N are open; what is open there already counts and stays. Free.
- **Change of nation (K232 (1), as in the official game):** the old nation's rows are closed and kept for a return; nothing is opened in the new nation by the change itself. The Skill Recovery Scroll moves them (next rule).
  - **The rows of the old class and nation are not deleted.** They are not sent and the gate refuses them, but a player who changes back has them again. Otherwise a mage with 22 skills who tries the warrior (12 in all) would lose 10 paid ones for ever.
  - No way to gain by changing back and forth: no class ever gets more than the most that was open.
- **`Server_CharacterSkillTransferRequest`** (K232 (1); it replaces the K230/K209 transfer that changed nothing) comes from the OK of the client's dialog 31 after a nation change. It uses the Skill Recovery Scroll 389046000, which moves every unlocked quest skill of the other nation to its counterpart of the present one and is used up in the same transaction. Codes: 0 done (with the list of the present class and nation), 1 no scroll, 2 nothing to move (the scroll is kept), 3 busy, 4 not written.
- The client's `GetOppositeQuestedSkillBySkillNum` is not used; T1 corrects the gap row G-P4-153, which planned a translation. The official text (skills do not carry over to the other nation) is not followed: the user decided otherwise.
- **G-P4-24:** the appearance values a nation change keeps or resets are checked against what Phase 4 T34 does and closed or sent on to Phase 8.

- [x] **Step 1: Failing tests:** `a_skill_opens_once`, `the_chosen_group_is_paid_not_the_other`, `missing_items_open_nothing`, `each_refusal_names_its_reason`, `an_opened_skill_can_be_cast_and_a_closed_one_not` (all 140, vacuum guard), `an_unlock_survives_a_relog`, `gold_books_and_unlock_commit_together`, `two_openings_in_one_tick_pay_once`, `an_unknown_outcome_does_not_open_twice`, `a_late_save_changes_no_unlock`, `a_failed_unlock_load_refuses_the_entry`, `the_client_list_equals_the_gate`, `a_skill_of_the_former_class_is_refused`, `a_skill_reset_keeps_the_unlocks` (player, load repair, GM), `a_class_change_opens_as_many_from_the_lowest_level`, `a_nation_change_opens_as_many`, `no_skill_above_the_level_is_opened`, `changing_back_and_forth_gains_nothing`, `a_smaller_class_loses_no_paid_skill`, `a_change_without_an_open_skill_opens_none`, `a_transfer_request_changes_nothing`, `the_transfer_never_answers_zero_with_an_empty_list`. *(done: 30803ce07 and the T16 tests; the planned names map to the tests below)*
  *The planned names and the tests that stand for them (close audit D-15):* `missing_items_open_nothing` → `a_refused_payment_opens_nothing`; `each_refusal_names_its_reason` → `every_check_refuses_with_a_line_and_takes_nothing`; `gold_books_and_unlock_commit_together` → `gold_books_and_unlock_go_in_one_exchange` (game) and `gold_and_unlock_commit_together_and_a_skill_is_paid_once` (`ro-db` `quest_repo.rs`); `two_openings_in_one_tick_pay_once` → `two_requests_of_a_quest_path_in_one_tick_count_once` (`anti_dupe/quests.rs`); `a_class_change_opens_as_many_from_the_lowest_level` → `a_class_change_gives_as_many_skills_from_the_lowest_level_up` (`quest_log/unlocks.rs`) and `a_new_job_opens_as_many_skills_as_the_old_one_had`; `no_skill_above_the_level_is_opened` → `a_skill_above_the_level_is_not_given`; `a_change_without_an_open_skill_opens_none` → `a_new_job_without_an_opened_skill_gives_nothing`; under K232 `a_nation_change_opens_as_many` → `the_old_nations_skills_are_closed_and_kept`, `a_transfer_request_changes_nothing` → `the_scroll_moves_every_skill_of_every_class_and_is_used_up`, `a_second_use_takes_no_second_scroll`, `no_scroll_no_state_and_no_commit_move_nothing`, `an_unknown_outcome_uses_one_scroll_at_most`, and `the_transfer_never_answers_zero_with_an_empty_list` → `a_scroll_that_would_open_nothing_is_kept` (`skill_quest/recovery_scroll.rs`). The other names stand as planned.
- [x] **Step 2:** implement; CI; commit. *(done: 8102812e4, ea36aee4a)*
- [x] **Step 3: The skill matrix (K224):** regenerate it. The 140 skills carry "needs its skill quest"; the 5 flagged skills without a quest (two of the Red Dragon, two "Onslaught 2", one Mana Infusion) get a line of their own. *(done: dc7047c1a; pages e5880252c)*

---

## Wave 3

### Task 10: Kill progress and credit (2 rows)

**Written** on `phase-5/t10-t13-t17`; report `p5-t10-t13-t17-report.md`. **Build and prove later:** every test, CI.

**As built, where it differs from the text below:** `CreditPlace` also holds the quest areas of the level and the moment; `CreditReason` also has `Attacker` (a killed player, a monster without an owner). A kill of a **player** counts for one quest of each credited player, the first of its list that is not full (official: several player-kill quests do not count at the same time). A damager that left the instance owns no kill and no loot. The quest areas are a new table of the content, `Content::quest_areas`. The instance part is `instance/quest_kill.rs`.

Rows: `SendClinetUpdateQuestTask`, `ClinetUpdateAcceptedQuest`.

**Files:** create `crates/ro-game/src/quest/progress.rs`; modify `combat/ledger.rs`, `loot/owner.rs`, `instance/loot.rs` (`loot_owner` chooses the owner there), `instance/death.rs` (the quest stage of `kill_credit`; `pvp_reward` returns nothing today and gets the return value `rewarded: bool`); Test: `crates/ro-game/tests/quest_kill.rs`

**Interfaces:** `pub fn credit(victim: Victim, place: &CreditPlace, credited: &[QuestCredit], catalog: &QuestCatalog, logs: &dyn QuestLogs) -> Vec<Progress>`, pure. `Victim::{Monster(NpcId), Player(Nation)}`; `QuestLogs` looks up a player's `QuestLog`; `Progress { player, quest, task, new_value }`. `CreditPlace { zone: ZoneId, hour: u8 }`, the hour of the server zone; `QuestCredit { player: PlayerId, by: CreditReason, position: Vector, in_party: bool }` with `CreditReason::{TopDamager, Damager, PartyMember}`.

**Who is credited (read from `OnDeathNative_Implementation`, 0x1457A2840):**
- Monster, `quest_task_up_type` 0: the **top damager** (the loot owner, `DamageLedger`), not the last hitter, and that player's party. No owner: the attacker. With parties the owner is chosen by **party sums** (0x145787800, mode 0): the damage of party members within 50 m of the monster is added up by the `PartyView` at the death; the owner is the winning party's member with the largest own damage. `loot_owner_mode0` counts every player alone today; it is changed here, and the same owner serves loot and quest credit. Phase 6 T6 only checks it.
- Monster, type 1: every damager in the ledger, and each one's party.
- A party member must be alive and within **60 m** of the victim (3D, linear; metres are proven: `GetActorDistance` 0x145608F40 returns centimetres × 0.01). It is measured **from the victim** to each member, for monsters and players alike (R13); **100 m** in a dungeon room (the constant is ready, the room comes in Phase 7).
- Victim a player: the attacker and the party by the same range. More than 50 kills of the same victim in a row: nobody. The counter exists since Phase 3 (`death::pvp`); the quest credit of a player kill runs after `pvp_reward` and uses its `rewarded` answer.
- A player is credited once per victim, whatever the number of reasons.

**Server rules, `guessed` (G-P5-03, the official gate is only in a dead client body):**
- `is_party` and `is_only_solo` matter only for wheel quests (`quest_system_type` 2); the class default of `IsParty` is true and means nothing elsewhere: on ordinary kill quests the kills of party members count (official for Death Valley, patch 10.0.1). A party wheel quest counts only while the player is in a party. A solo wheel quest counts only the player's own credit, never a party member's.
- Player victims count by nation (targets 1 and 2).
- Gates from the data (R9): the zone in `quest_required_zone` (4 rows); the region of `map_region` with the quest's `regional_limit`, where the player must stand (20 quests); the hour window of the kill task (hours 1 to 6 in the data; server zone, both ends included, `guessed`). `quest_zones` is display text, not a gate.
- A counter stops at `number_of_kills`; a full counter sends nothing. **Records (R4):** `SendClinetUpdateQuestTask(Index, state)` to the credited player, one per quest that changed, `Index` = its place in the accepted list. `ClinetUpdateAcceptedQuest(Index, state)` replaces an entry outside a kill (a script's `add_progress`, the GM operation).

- [x] **Step 1: Failing tests:** `the_top_damager_counts_not_the_last_hitter`, `any_of_the_alternative_targets_counts`, `every_damager_counts_for_type_one`, `a_member_in_range_counts`, `a_member_out_of_range_dead_or_elsewhere_does_not`, `a_solo_quest_ignores_the_party`, `a_party_quest_ignores_a_lone_player`, `killer_and_member_at_once_count_once`, `the_counter_stops_at_the_target`, `a_kill_after_expiry_does_not_count`, `one_death_credits_once`, `membership_at_the_death_decides`, `sixty_metres_is_inside_and_beyond_is_not`, `the_fifty_first_kill_of_one_victim_does_not_count`, `an_npc_quest_ignores_the_party_flag`, `a_party_beats_a_stronger_single_player`, `the_index_is_the_place_in_the_accepted_list`, `a_kill_over_the_script_budget_still_counts`, `a_kill_outside_the_required_zone_does_not_count`, `a_kill_outside_the_region_does_not_count`, `the_hour_window_includes_both_ends`, `a_plain_quest_never_enters_lua_on_a_kill`. *(done: 8f2b972c5)*
- [ ] **Step 2:** implement; no database call in the path (test with a repository that fails on any call). CI; commit. *(open: implemented (91f31f040, d07286513); no test with a repository that fails on any call found)*

### Task 11: Turn-in and rewards (2 rows)

**Write now:** everything. **Build and prove later:** DB tests, mutation checks, the anti-dupe suite.

Rows: `TurnInQuest`, `UpdateCompletedQuestInfo` (sent by T13).

**Written** (see Task 9b). **As built, where it differs from the text below:** a second turn-in while another exchange of the player waits is held for up to two seconds instead of lost; with the client's experience switched off a quest gives and owes no experience, decided once at the request; protected, sealed, expired and test shop pieces do not count as brought; **above the level range of a quest it is not turned in** (official forum, thread 20483; a quest of a single level can be, `guessed` for the eight whose lowest and highest level are the same); there is no `QuestEffect::TurnIn`, the request is already served in the apply phase (`instance/quest_turn_in.rs`); no migration was needed.

**Files:** create `crates/ro-game/src/quest/turn_in.rs`; modify `item/{txn,planner,reason}.rs`, `ro-db/src/repo/item_pg.rs`, `instance/items/`; one game migration if the economy log's check lists its reasons; Test: `crates/ro-game/tests/{quest_turn_in,quest_turn_in_db}.rs`, a case in `anti_dupe_db.rs`

**Interfaces:** `pub fn plan_turn_in(player: &Player, req: TurnInRequest, answer: &TurnInAnswer, catalog: &QuestCatalog, items: &ItemTable, now: Timestamp) -> Result<TurnInPlan, TurnInRefusal>`. It adds `QuestWrite::Complete { quest, accepted_at, expected_count, completed_at, repeatable_at }` to the field of T9b. The instance has passed the NPC gate and `ends_at` before the call. `TurnInAnswer { waived: Vec<TaskIndex>, requests: Vec<QuestAction> }` holds what `CanTurnIn` and `TurnedIn` asked for.

**Order (the official body):** valid quest; `IsRemote` only with `IsAutoCompleteQuest`, otherwise the NPC gate and `QuestCatalog::ends_at`; both ways: alive, not busy, no transfer under way (524 quests can skip the NPC gate); the quest is accepted; not past `expires_at`, and past `repeatable_at` where one is set (`IsHourlyQuestsAndTurnableQuest`); **`CanTurnIn`** for a quest that has it; every task is done (kill counters full, bring items in the bag), except a waived one, for which nothing is taken; rewards fit; **`TurnedIn`, the Lua entry of every quest**; then the transaction. A plain quest's entry asks for nothing, and the Rust function below does everything.

Each party member turns in alone; there is no shared turn-in.

**Rewards:** `is_all_item_give` true gives every reward that fits the class; false gives the one the player chose, and an index out of range or of another class is refused with `RewardSelect` (4). When no reward of the list fits the player's class, an empty list included, the index is ignored and no item is given: 119 choose-one quests have no reward item at all, 73 of them startable (`guessed` for a class without a reward, G-P5-04). Economy reasons: T3's table. `experience_with_premium` replaces `experience` when the account has premium and the value is above 0. `battle_point` goes through the Phase 3 loyalty change, total and monthly. **Reward items (R11):** `expiration_time` 0 = never, below 10,000,000 = minutes from now, from there on Unix seconds; `give_flag` 10 `ITEM_FLAG_NOT_TRADEMERCHANT` and 21 `ITEM_FLAG_NOT_TRADEMERCHANTBANK` are written to the item.

**Status codes** (`EQuestTurnStatus`): 0 success, 1 inventory full, 2 weight, 3 unknown, 4 reward selection, 5 disabled, 6 requirement failed. It is the output of the native `QuestGiveItemPlayer`; no record carries the number (R15). **The player reads the reason in the combat log** (`AddInfoLogWindow`): the official body has one red line for each of 1 to 5 (`docs/phase-5/re-turn-in-refusal.md`). Its line for 6 is empty, and a busy player and the gold cap have no line of their own: these read a system message of ours (`Client_ReceiveSystemMessage`, type 6, `guessed`), because silence would look like a fault. The numbers of the enum are the catalog's; the peer reads them once more in the next live sitting.

**Transaction (one commit):** remove the bring items, add the rewards, add the gold, write the completion, and the economy log lines. The completion is an upsert, because a fresh accept may not have been saved yet:
- no row: insert it completed with `count` 1, only when `expected_count` is 0;
- a row: update it only where `count = expected_count` and either `completed = 0` or the new `accepted_at` is later than the stored `completed_at`.

The same statement writes the experience and battle points to `owed_experience` and `owed_battle_points`, and requires that both were 0. So a quest taken again is turned in only after the save that cleared the first turn-in has committed; until then the instance holds the request: one per player, a second one is ignored. When the mark is confirmed the request is checked again from the start; it is dropped when the player leaves or the quest is abandoned. If the clearing save was dropped, a new one is queued at once. Without this rule a snapshot queued between the two turn-ins would save the first amount while its clearing misses the raised `count`, and the next login would grant that amount twice.

It must change exactly one row, otherwise the whole transaction is refused. A second turn-in finds `count` already raised and changes nothing.

**Outcomes:**
- Committed: apply the items; the quest leaves the accepted list and enters the completed list with `count` + 1, `completed_at` now, `accepted_at` kept. A quest with `is_repeatable_quest` is not put in the completed list that is **sent** (the body only removes it); its row keeps `completed` = 1 and `count`. Then the experience and battle points are granted, and a snapshot is queued.
- **Owed points (ruling 1):** the save that holds the granted values clears them **in the same database transaction**: by the rules of T8 ("Owed values and marks"). It can be repeated safely. The battle points are cleared by the save that carries them, also when Phase 6 T12 saves them as a difference (T8). At load an owed value above 0 is granted once and cleared by the first save. So a crash, a dropped save or an unknown outcome neither loses nor doubles them. No points rider is built here (Phase 7 T7 builds its own for prices).
- Refused: the quest is `Open` again, nothing changed.
- Unknown: the quest is `Unknown`; the player is taken off the instance by the existing rule for unknown item outcomes, and the final save leaves the row and its owed values out (T8); the next login grants them if the commit went through.

**Records:** the official order (`docs/phase-5/re-turn-in-answers.md`): the items taken, one `ClientReceiveLoot` per reward, `ClinetCoplateAcceptQuest(Index)`, the gold (type 2), the battle points (place `guessed`), the experience. No list follows. `UpdateCompletedQuestInfo` carries the completed list alone and is sent when only that list changes (T13).

- [ ] **Step 1: Failing tests:** one per status code, `remote_needs_auto_complete`, `the_wrong_npc_is_refused`, `rewards_of_another_class_are_not_given`, `the_chosen_reward_only`, `a_full_bag_takes_nothing`, `freed_bring_slots_count_for_the_rewards`, `premium_experience_replaces_the_normal_one`, `experience_can_raise_the_level`, `battle_points_are_given_once`, `the_starting_npc_takes_an_ordinary_quest`, `a_quest_without_reward_items_ignores_the_index`, `a_class_without_a_reward_still_finishes`, `a_dead_player_turns_in_nothing_remotely`, `a_reward_with_minutes_gets_its_end_time`, `a_finished_quest_cannot_be_turned_in_again` (at the NPC, remotely, by auto-complete), `two_turn_ins_in_one_tick_pay_once`, `every_turn_in_asks_the_script_once`, `a_waived_task_takes_nothing`, `a_script_without_an_answer_takes_and_gives_nothing`, `a_refusal_names_its_reason_once_and_changes_nothing` (all six). *(open: `rewards_of_another_class_are_not_given`, `battle_points_are_given_once`, `a_quest_without_reward_items_ignores_the_index`, `a_refusal_names_its_reason_once_and_changes_nothing` not found under these names)*
- [ ] **Step 2: DB tests:** `two_turn_ins_pay_once`, `a_relog_right_after_the_turn_in_keeps_it_finished`, `a_turn_in_before_the_first_save_of_the_accept_works_once`, `turn_in_then_abandon_pays_once`, `a_crash_after_the_commit_keeps_the_completion`, `an_unknown_outcome_pays_at_most_once`, `an_unknown_outcome_gives_the_experience_at_the_next_login`, `a_crash_before_the_save_gives_the_experience_once`, `a_repeated_save_does_not_clear_a_newer_turn_in`, `a_second_turn_in_waits_for_the_clearing_save`, `a_held_turn_in_ends_with_the_player`, `a_trade_of_the_bring_item_in_the_same_tick_pays_once`. Mutation-check the row condition. *(open: six DB tests not found under these names (`a_crash_after_the_commit_keeps_the_completion`, `an_unknown_outcome_pays_at_most_once` and four more))*
- [x] **Step 3:** implement; CI `affected`; commit. *(done: 1a13b5687, 1b3261dee, a9c3528ab)*

### Task 12a: The scripts of the 727 quests

**Written** on `phase-5/t12-quest-scripts` (40e11e92): 50 files `scripts/lua/quests/<zone>/<group>.luau`, one commented call per quest, all 727 with `quest.simple`; the generator and the check in `tools/quest-scripts/` (Python, no database, no build); `docs/tools/scripts.md`. It replaces the planned `ro-import` subcommand. The generator takes zone and group from the asset path and never overwrites a file somebody changed; a new quest of such a group goes to `<group>_added.luau`.

`special/` stays empty: no quest needs more than the data. `Buy_a_weapon` wants item 120110001, which does not exist; it stays switched off and gets no script (K228 (4)).

- [ ] **Step 1 (later):** the nine tests of the tool run in CI scope `quick`, and every file is compiled by the host's own compiler. *(open: the tool's Python tests are not in the CI scope `quick`)*
- [x] **Step 2 (now, small):** `tools/quest-scripts/check.py` and `docs/tools/scripts.md` follow version 2 of the API: the hook `can_turn_in`, `ctx:waive_task`, `ctx:take_item`, and a link to `docs/tools/script-functions.md`. *(done: `check.py` reads the hooks and `ctx` functions from `docs/tools/script-functions.md`; `scripts.md` names `can_turn_in`, `waive_task`, `take_item`)*

### Task 12b: The script host in the instance

**Written** on `phase-5/t12b-t16-t18`; report `p5-t12b-t16-t18-report.md`. As built: `ro_script::ScriptDesk` holds the scripts in use with a number; every instance looks at the number at the start of its tick (`ScriptFeed`), so there is no list of instances and no inbound message. Setting `quest_scripts_dir`. Two tests wait for T9b: `a_script_item_that_does_not_fit_accepts_nothing`, `a_reload_between_plan_and_commit_keeps_the_answer`.

**Write now:** everything. **Build and prove later:** the first load of all files, `quest.d.luau`, CI.

**Files:**
- Modify: `crates/ro-server/src/{wiring,boot,admin_commands}.rs`, the instance inbound message, `docs/tools/scripts.md`, spec §12 where the built host differs
- From T4: `scripts/lua/types/quest.d.luau` and `docs/tools/script-functions.md`, made from its function table by `cargo run -p ro-script --example script_api_files`; compared here
- Test: `crates/ro-server/tests/{admin_commands,quest_scripts}.rs`

**A plain quest is one call**, `quest.simple("<asset key>")`. A quest that needs more has its own file in `special/`:

```lua
quest.define("<asset key>", {
    accepted = function(ctx) ctx:say("...") end,
})
```

`<asset key>` is `content.quest_map.asset_path` without `/Game/MMO/Quests/` and without the repeated name after the dot, e.g. `Haddar/85Quest/Kesme/SweepingUndeads`: 727 different keys (202 asset names alone exist more than once). Former paths are not accepted.

**The API** is `lua-api.md`; what the quests need is `lua-needs.md`: `quest.simple` alone. The hooks and the other functions are for quests the operator writes later. **Left out on purpose:** giving or taking gold, experience and battle points. A later phase that adds one must put it into the same transaction as the turn-in, and points into the owed columns of T8; anything else can pay twice or lose them.

**Loading:** every quest of the catalog is registered exactly once. Missing, unknown or duplicate registrations fail the boot and the reload with the list of keys.

- [ ] **Step 1: Failing tests:** `every_catalog_quest_is_registered_once`, `a_duplicate_registration_names_both_files`, `a_script_error_refuses_only_its_quest`, `a_script_item_that_does_not_fit_accepts_nothing`, `reload_swaps_at_the_tick_boundary`, `a_reload_between_plan_and_commit_keeps_the_answer`, `a_failed_reload_keeps_the_old_scripts_and_reports_the_line`, `an_undeclared_item_is_a_script_error`, `an_instance_started_during_a_reload_ends_with_the_new_set`. *(open: `reload_swaps_at_the_tick_boundary` and `an_undeclared_item_is_a_script_error` not found)*
- [x] **Step 2:** implement: `ScriptSet::compile` once at boot, `LuaScripts::new` for each instance instead of `DataOnlyScripts`; the current set lives beside the content; wire `reloadlua`. The `QuestIndex` is built from the catalog **and its broken quests**, otherwise their registrations count as unknown keys. *(done: 815590751)*
- [ ] **Step 3:** read `docs/tools/scripts.md` again against the finished host; CI; commit. *(open: the re-read of `scripts.md` against the host is not recorded)*

---

## Waves 3 and 4: the tasks beside the turn-in

### Task 13: Repetition, expiry and the daily reset

**Written** on `phase-5/t10-t13-t17`; report `p5-t10-t13-t17-report.md`. **Build and prove later:** every test, CI.

**As built:** `game_day.rs` is the one place of the reset hour and the server's zone. `quest/reset.rs` is not needed: the rules are in `quest/schedule.rs`, the instance part in `instance/quest_time.rs`, the write in `ro-db/src/repo/quest_reset.rs`. The reset is one job with its day, whole or not at all. It clears only quests that date from before the present day, so a character without such a quest is not written. The tests are in `save/quest_days.rs` and `quest_accept/times.rs`, not in a binary of their own.

**Files:** create `crates/ro-game/src/game_day.rs`, `crates/ro-game/src/quest/{schedule,reset}.rs`; modify `helper/mod.rs`, `instance/tick/players.rs`, the load, `quest/wire.rs`; Test: `crates/ro-game/tests/quest_time.rs`

- **The game day (ruling 2):** one setting `daily_reset_minute_utc` = **1140** (19:00 UTC = **22:00 Turkish time**, K219 (5)) and one function `pub fn game_day(now: Timestamp, reset_minute_utc: u16) -> GameDay`. The player helper's own day calculation is replaced by it. Phases 6 and 7 use it. It holds for the ROW Assistant and every daily reset; the quest wheel has its own waits (T14), the dungeon entries their own hour (K226 (1)). The assistant has 0 free hours a day (K219 (6)), so at the reset it has nothing to give; the setting stays.
- `repeat_hours` counts from the completion (107 quests): `repeatable_at = completed_at + repeat_hours`. When it passes, the quest leaves the completed list and can be taken again.
- An accepted quest past `expires_at` is removed as an abandon. Checked at load and once per second per player.
- Daily reset at the change of the game day (K219 (5)): quests of `content.quest_reset_hash`, once per character or account, kept in the two reset tables. The hash table is empty in this build, so the reset changes nothing until rows exist; the test inserts one.
- **Dates on the wire:** stored in UTC, but the four dates of `QuestTaskStatus` are written in the server's zone, UTC+3, through the setting `quest.wire_utc_offset_minutes` = 180 (`guessed`; `quest_progress.md` decision 6). The client compares them with its own local clock (0x141464850); in UTC a Turkish client would show a 240-minute wheel quest as expired after 60. `Client_UpdateServerTime` is not touched. G-P1-25 stays open for the official server's zone.
- Expiry, daily reset and GM reset skip a quest whose accept or turn-in is pending **or whose owed value is not confirmed yet (T8)**, and run again once that has settled. A turn-in just before the reset is normal and disconnects nobody.
- A daily reset deletes finished rows only of the hashes in its list.

- [x] **Step 1: Failing tests** with the injected clock: `a_repeat_opens_exactly_at_its_time`, `an_expired_quest_is_removed_online_and_at_login`, `the_reset_runs_once_per_day_after_a_restart`, `a_character_offline_for_three_days_resets_once`, `an_account_reset_covers_all_its_characters`, `the_game_day_changes_at_22_turkish_time`, `the_helper_uses_the_same_day`, `the_wire_dates_carry_the_server_zone`, `an_expiry_during_a_turn_in_waits`, `a_reset_waits_for_the_clearing_save`, `only_a_reset_deletes_a_finished_row`, `a_repeat_that_opens_sends_the_completed_list` (`UpdateCompletedQuestInfo`). *(done: 91a53a2a1)*
- [x] **Step 2:** implement; CI; commit. *(done: 91f31f040, 831c982c5)*

### Task 14: The quest wheel (5 rows)

**Write now:** everything. **Build and prove later:** DB tests, CI.

**Written** (see Task 9b). **As built, where it differs from the text below:** `QuestJob::Spin` is `QuestChange::Spin`; it may run twice, so only a dead writer leaves its outcome unknown; a leaving player is not kept for it, because the final save is queued behind it; the wait after an expiry counts from the quest's end, not from the moment it is noticed; the abandon of a wheel quest is `QuestChange::AbandonWheel`, chosen by `Instance::abandon_quest` itself, so T13 calls that and nothing else. The 40 quests name four premiums themselves (Farm, XP, Battle, Craft), so Royal passes the condition and still finds the wheel empty.

Rows: `Server_CanSpinRandomDynamicQuest`, `Client_CanSpinRandomDynamicQuestStatus`, `Server_GetRandomDynamicQuest`, `Client_GetRandomDynamicQuestRequest`, `RandomizeQuestAccept_Client`.

**Files:** create `crates/ro-game/src/quest/wheel.rs`; modify `ro-db/src/repo/quest.rs`, `zone/udp_join/calls.rs`; Test: `crates/ro-game/tests/quest_wheel.rs`

**Read (Q5):** the player picks only party or solo; the server rolls one quest; there is no choice and no reroll. The client adds the quest itself when `Client_GetRandomDynamicQuestRequest` arrives, so `ClinetNewAcceptQuest` is **not** sent as well. `RandomizeQuestAccept_Client` belongs to another system (`IsRandomizePoolQuest`) that is off in all 727 quests: its encoder is built and tested, and nothing sends it.

**Server rules:**
- **The official conditions (K227 (4)), all settings:**

| Setting | Value |
|---|---|
| `quest.wheel_minimum_level` | 84 |
| `quest.wheel_premium_types` | every premium but Elite |
| `quest.wheel_wait_hours_after_success` / `_after_failure` | 24 / 48 |
| `quest.wheel_excludes_player_kill_quest` | true: no spin while another player-kill quest is accepted |

- The spin is free. Party and solo share one wait. No spin while a wheel quest is accepted.
- **The earliest next spin** is stored in `player_event_timing.dynamic_wheel_time` (Unix seconds, `data_type` 1; `guessed`, our own use of the column). The spin itself writes "end of the quest + 48 hours", as if it failed. The turn-in writes "now + 24 hours" **in its own transaction** (`QuestWrite::Complete` carries it); an abandon or an expiry writes "now + 48 hours" with its `QuestJob`. So a crash at any point never gives an early spin.
- A party spin rolls an `is_party` quest, a solo spin an `is_only_solo` quest. Candidates: active wheel quests of that kind that pass `eligible` (the only check of the read body) and whose hash is not accepted now, all with the same chance (`guessed`): `Content::wheel_quests(party, serves)`, built once per instance with the served zones and logged when a quest is left out: **10** per nation and kind, 8 while Narun Tower is not served. A completed wheel quest **may come again** (`guessed`; otherwise the wheel is empty after 10 quests of a kind): the wheel is the only way that reopens a quest whose own data has no repeat, and `AcceptQuest` still refuses it. It uses the reopen rule of T8; the lock, friend and finished rules of T9a do not apply.
- Only the player who spins gets the quest. Party mates spin for themselves; their kills then count together by T10.
- No candidate, a full quest list or a condition not met: the check answers false and the spin gives nothing.
- The quest ends 240 minutes after the spin (official: 4 hours for every quest).
- The spin locks itself in memory and is queued as `QuestJob::Spin` (time and quest in one transaction). The quest and `Client_GetRandomDynamicQuestRequest` follow **only after the commit**. Refused: the lock is released, the spin is still free. Unknown: the player leaves by the K145 rule and the final save leaves the quest out. A leave waits for the job as for a pending Exchange.

- [ ] **Step 1: Failing tests:** `level_83_cannot_spin`, `an_elite_premium_cannot_spin`, `the_wait_is_24_hours_after_success_and_48_after_failure`, `an_abandon_counts_as_a_failure`, `a_player_kill_quest_blocks_the_spin`, `no_spin_while_a_wheel_quest_is_accepted`, `a_relog_does_not_give_a_second_spin`, `a_crash_after_the_spin_keeps_the_wait`, `a_wheel_quest_cannot_be_taken_from_an_npc`, `every_eligible_quest_of_the_nation_can_come` (fixed seed, 10 of 10 per nation and kind, 8 of 8 without Narun Tower), `a_finished_wheel_quest_can_come_again`, `an_unknown_spin_gives_no_second_one`, `two_spin_requests_in_one_tick_roll_once`, `a_full_list_does_not_use_the_spin`, `a_party_spin_gives_a_party_quest`, `a_mate_gets_nothing_from_another_players_spin`, `no_second_accept_record_is_sent`, `the_quest_expires_after_240_minutes`, `an_npc_quest_type_is_refused`. *(open: `the_wait_is_24_hours_after_success_and_48_after_failure` and `a_crash_after_the_spin_keeps_the_wait` not found)*
- [x] **Step 2:** implement; CI; commit. *(done: 75dba06e3, 1b3261dee, 85f4327cb)*

### Task 15a: Where the quest items come from

**Written:** the list, the Skill Book's chance (content 0250), and the test of step 1, which stands in `crates/ro-server/tests/all_quests.rs` because it shares the sources with Task 19. The event NPCs too: content migration 0240 (data only, approved in principle after K219 (4); values `guessed`), `SpawnTable::event_npcs`, `ro-game::event_npcs`. **One difference from the text below:** the gate has no second path. An event NPC is a level actor with a dynamic NetGUID and spawn information, so its spawn entry, `InitNpcClinet`, the gate and the view work as for a placed NPC, and nothing can fight it. The switch is read when a zone server starts. **Build and prove later:** CI.

Every item with its sources stands in `docs/data/quest-item-sources.md`. The sponsor letters are **252 different items** without a source (111 of them stand in two pools no monster uses); their 33 quests are off. Beside them only gathered items are left (T15b) and `CollectingMaterialsI` (Phase 7 T11). The 20 items of the delivery quests are no problem: the accept gives them (T9b).

**Files:** create `docs/data/quest-item-sources.md`; one content migration for drops and the two event NPCs; modify `crates/ro-content/src/spawn.rs`, `npc/spawn.rs`; Test: `crates/ro-content/tests/phase5_quest_items.rs`, `crates/ro-game/tests/event_npcs.rs`

| Items | Source |
|---|---|
| 616100000, 616200000, 616300000, 616400000, 616500000, 616800000, 616900000, 617000000 (herbs, shells, mushrooms) | the placed gathering nodes (T15b). By the levels that name them, 616100000 grows only in Narungard (open with T5b), 616400000 and 616800000 only in Darkness Cavern and the clan dungeon: exceptions until Phase 7 opens those |
| 650004110, 650005020, 650005030 (cooking ingredients) | fishing or gathering, by the node and fish data (T15b) |
| 910253000 (Dorion Sigil) | **no drop**: `WeaponQuest` gives 1 every 23 hours, `WeaponQuestMonthly` 7, the wheel quests `WheelQuest7…` 1 or 2; `ObtainBookofDorionSigil` asks for 7. A drop would devalue them |
| 201005001 (Leather Boots +1) | sold by the armour merchants |
| 389044000 (Skill Book) | the four mini bosses of Death Valley at the official 15 % (K236 (1)): migration content 0250 and `ro-import copy-drops` |
| 252 sponsor letters | none. All 33 sponsor quests are switched off by rows (K230 (2), K236 (2), T2), also at the event NPC 8100 |

**Dorion's two event NPCs (K219 (4)):** 8100 `[Quest] Darcia` (27 quests, 18 of them only with this NPC) and 8325 `[Quest] Ramazan` (3 cooking quests). They are in the monster data and on no level.
- **Where the switch lives: `content.spawn_point.is_enabled`, an existing column, one row per placement.** No new column is needed. An NPC that is not in the client's level file cannot be a placed actor (`map_replicated_actor`), it must be spawned, and the spawn tables are the server's own: the seed keeps an operator's extra row. Each NPC gets one operator point (`spawner_class` `server`, no `source_reference`) with one entry, `is_enabled` false, at a spot in the town (`guessed`), and its init row in `npc_stat`.
- **The NPC gate does not know a spawned NPC:** `npc_interaction::resolve` finds only placed actors of the level file. This task adds the second path: an actor of the instance that was spawned from an operator point, with the same distance, type and life checks. **How the client names it (R18):** it holds a pointer to the live `NPC_C` actor that was clicked, so the request carries that actor's network id, and it works for a spawned NPC as for a placed one. So the event NPC is opened as class `NPC_C` with its `SpawnSSid`, not as the monster class, and the gate resolves the network id to the instance's actor. Proven at the live test.
- `SpawnerClass::Operator` is "out of Phase 3" today; this task lets it spawn, as a peaceful NPC without respawn or wandering.
- Off means: not in the world, not on the wire, its quests refused by the NPC gate. The switch is read at the boot of the zone; Phase 7 T8 makes it work at runtime for its events.
- Tests: `an_event_npc_is_off_and_not_visible`, `an_enabled_event_npc_stands_there`, `a_spawned_npc_passes_the_gate_by_distance_and_life`, `an_event_npc_is_opened_as_npc_c_with_its_ssid`, `an_enabled_event_npc_offers_its_quests`, `the_sponsor_quests_stay_off_with_npc_8100_on` (all 27 of that NPC); `a_seed_run_keeps_the_event_npcs`.

- [x] **Step 1: Failing test** `every_bring_item_of_a_startable_quest_has_a_source`: walks monsters, exchange, shops, crafting, nodes, fishing, upgrades and the delivery accept. Exceptions are one constant list, each with its reason and gap row. *(done: test in `ro-server/tests/all_quests.rs`)*
- [x] **Step 2:** the list document and the drops. *(done: `docs/data/quest-item-sources.md` (4d746b152), content 0250)*
- [x] **Step 3:** CI; commit. *(done: green in the p5 batches)*

### Task 15b: Gathering (1 row, G-P4-112)

**Written**, joined into `phase-5-ahead` with its clock and its two waits wired; report `p5-t15b-report.md`. **Build and prove later:** every test, CI. **As built, where it differs from the text below:** a node that lists several items draws one of its entries, each with the same chance (`guessed`, K70 D2), instead of refusing with 0x15; the codes follow the client's enum; the nodes are replicated actors, or they would never disappear on the client. `Effect::Gathered` is not built: Phase 7 adds it and raises it in `Instance::gathered`.

Row: `Server_PossesObject(PossesObject)`. Its own reviewer. `Client_ObjectEventLogMessage` (phase 7 row, stub) is sent here with the codes below; its other uses stay with Phase 7.

**Files:** create `crates/ro-content/src/gathering.rs`, `crates/ro-game/src/gathering/{mod,rules,node}.rs`, `crates/ro-game/src/instance/gathering.rs`; modify `craft/mod.rs`, `instance/craft.rs` (the stub's place); Test: `crates/ro-game/tests/gathering.rs`, a case in `anti_dupe_db.rs`

**Read** (0x145686370, 0x145674780, 0x1457CB380; `re-professions-server.md`, R7): the order and codes: more than 2000 cm away 6; `maximum_player_count` reached 5; already gathering 7; class 2; inventory full 4; wrong slot 0x0c; tool level too low 0x0d; wrong tool type 0x10; level 0x11 and 0x12; action points 0x16 and 0x17; no drop data 0x15; success 0. After a channel change, a teleport skill or another profession the player waits 120 seconds each. Stealth ends and the resting state becomes the node's.

**Values from the data:** one turn lasts the tool's `drop_time` (2 to 36, taken as **seconds**, `guessed`); profession experience `gain_experience` per turn; a node gives `turn_item_maximum_count` turns, then is gone for `spawn_time` (seconds, `guessed`). The class, premium and set percentages shorten a turn as in fishing, `w / (1 + sum / 100)`, at least 1 second (patch notes 15.0.0; `rules::TURN_BOUNDS_S`, `docs/phase-5/re-gathering.md` section 1d).

**Server rules, `guessed`:** the item comes from the node's list in `map_gathering_node_drop`, or from the operator's chances in `content.gathering_item` where a rule names the node (empty, K70 D7). **K298 (2) (2026-12-24; replaces U7, built by the Phase 5 close audit C-1, `gathering::yields`):** a turn always yields something: the list's entries without an item are no outcome, an ordinary item comes in 1 to 3 pieces (`guessed`); a quest item (one a quest asks for that no recipe takes and no shop sells: the herbs, shells and mushrooms of the collecting quests; Potato, Tomato and Carrot are ordinary) comes in one piece by a chance of 80 % (`guessed`, "usually high, but it can miss"); a missed quest item leaves the turn to an ordinary item of the list, so only a list of quest items alone can give nothing. Moving more than 0.5 m, a hit, death or a zone change ends the gathering, as for fishing. Each turn is one transaction with the reason `EGiveItemType::ObjectDrop` (T3's table); the turn is taken from the node before the item is given, and given back on a refusal.

**Produces for Phase 7 (ruling 8):** `Effect::Gathered { player: PlayerId, object: i32, item: ItemId, count: u32 }`, raised after the commit. Quests themselves need no counter for it: they look in the bag.

- [ ] **Step 0:** settle G-P4-14, G-P4-15 and the gathering half of G-P4-04: the units of `spawn_time` and `drop_time`, the sub-group drops, and whether `gathering_tool_bonus` and `item_list` are used at all. A table nothing reads is dropped only with the user's approval. *(open: G-P4-14 and G-P4-15 still stand open in `docs/phase-0/gap-list.md`)*
- [ ] **Step 1: Failing tests:** one per code (`gathering_refuses_<reason>`), `a_turn_takes_the_tools_time`, `the_node_is_gone_after_its_turns_and_returns`, `two_players_on_the_last_turn_get_one_item`, `moving_ends_the_gathering`, `an_unknown_outcome_gives_at_most_one`, `another_profession_waits_two_minutes`, `a_gathered_item_raises_the_hook_once`. *(open: `moving_ends_the_gathering` and `a_gathered_item_raises_the_hook_once` not found)*
- [x] **Step 2:** implement; CI `affected`; commit. *(done: merged 43e75d23a, b0d53cd79, 2c21def38)*

### Task 17: GM quest operation (1 row)

**Written** on `phase-5/t10-t13-t17`; report `p5-t10-t13-t17-report.md`. **Build and prove later:** every test, CI. The tests are in `gm_phase3/quests.rs` and `save/quest_days.rs`. A reset that meets points which are not saved yet is accepted, asks for a save and runs when that is confirmed.

Row: `Server_GmQuestOperation(strPlayerName, OpType)`.

**Files:** modify `crates/ro-game/src/gm/{rpc,execute}.rs`; Test: `crates/ro-game/tests/gm_quest.rs`

- Authority check as every GM call; the action is written to the GM log. The target must be online; otherwise the GM gets the usual text.
- `OpType` 1 `UpdateKillCounters`: fills the kill counters of the target's accepted quests (the client says only "force the update", R10; the amount is `guessed`). 2 `ResetQuests`: removes accepted and completed quests, in one durable write. 0 and any other value are refused. The quest log uses the types of the official body: 1 accept, 2 abandon (R10).
- `TestRandomizeQuestPool` (phase 8 row): the official body is GM-gated and calls the pool functions; it stays in Phase 8, noted there.

- [x] **Step 1: Failing tests:** `a_player_is_refused`, `counters_are_filled_not_exceeded`, `a_reset_survives_a_relog`, `a_reset_during_a_turn_in_is_refused`, `a_gm_reset_right_after_a_turn_in_disconnects_nobody`, `an_unknown_operation_is_refused`. *(done: 91a53a2a1; `a_reset_survives_a_relog` stands as `a_gm_reset_survives_a_relog`)*
- [x] **Step 2:** implement; CI; commit. *(done: 91f31f040)*

### Task 18: The quest slot teleport (1 row)

**Written** on `phase-5/t12b-t16-t18`. Differs from the text below: a bring task has slots too (`MonsterId` 0), the slot is the **nearest** one, and the price is an Exchange with the official body's reasons (`docs/phase-5/re-quests.md`, "Q1 read again"). The cooldown starts with the teleport, not with the request; the pending payment stops a second request.

**Write now:** everything. **Build and prove later:** DB tests, CI.

Row: `Server_TeleportQuestSlot(QuestData, QuestIndex, MonsterId)`.

The quest dialog has two buttons (Q1). One **walks** the character and is client only: nothing to build. The other, "Teleport (Coin)" or "Teleport (Item)", sends this request.

**Files:** create `crates/ro-game/src/quest/slot_teleport.rs`; modify `zone/udp_join/calls.rs`, `instance/quest.rs`; Test: `crates/ro-game/tests/quest_slot_teleport.rs`

**Order (the official body):** the cooldown has passed, otherwise the text with the remaining seconds; the quest is valid and `is_teleportable_slot_quest`; `MonsterId` above 0 and `KillTasks[QuestIndex]` exists; its slot names give a position; coins if `slot_teleport_cost_price` is above 0, one item if `slot_teleport_item_id` is above 0; the character is placed at the slot with a spread of 5.0; the cooldown is now plus `slot_teleport_add_cooldown` **seconds** (30). In this build all 378 quests cost one Monster Tracker Scroll (910352000) and no coins.

**Server rules, `guessed`:** the quest is accepted; the monster belongs to that task; the player is alive, not busy and not changing zone; the slot is in the current level, otherwise the request is refused **before** anything is taken (341 slot names have no spawner, G-P5-05). The spread of 5.0 is centimetres and the player faces a random way (observed, `docs/phase-5/re-slot-teleport.md`). The target stands on the ground grid.

The cost is a transaction; the character moves when it has committed, through the same path as every server move, so the movement check does not correct it. The cooldown lives in memory and starts with the request, so two requests in one tick use one scroll.

- [x] **Step 1: Failing tests:** `the_scroll_is_used_and_the_player_stands_at_the_slot`, `the_cooldown_is_thirty_seconds`, `two_requests_in_one_tick_use_one_scroll`, `a_missing_scroll_moves_nobody`, `another_quests_monster_is_refused`, `a_slot_without_a_position_takes_nothing`, `a_slot_in_another_zone_takes_nothing`, `a_dead_or_busy_player_is_refused`, `an_index_out_of_range_is_refused`, `an_unknown_outcome_moves_nobody_and_uses_one_scroll_at_most`. *(done: `quest_accept/slot_teleport.rs`; the refusals are cases of `a_refused_request_takes_nothing_and_moves_nobody`, the first as `the_scroll_is_used_and_the_player_stands_at_the_nearest_slot`)*
- [x] **Step 2:** implement; CI; commit. *(done: 6add0a1fe, 798dc39d5)*

---

## Wave 5

### Task 19: All 727 quests, one by one

**Written:** `crates/ro-server/tests/all_quests.rs` with its folder, and the table `docs/phase-5/quest-coverage.md`. Two differences from the text below: the test itself renders and compares the table, so `ro-import` needs no subcommand and no dependency on `ro-content`; the script kind has no column, because all 727 scripts are the plain `quest.simple`. It needs `phase-5/maps` and `phase-5/t5c-narun-tower` merged. **Build and prove later:** the whole run.

**Files:** create `crates/ro-server/tests/all_quests.rs` (`heavy`; there, because it needs `ro-game` and `ro-script` together and `ro-game` must not depend on `ro-script`, R-ARCH-5), the `ro-import` subcommand `quest-coverage`, which writes `docs/phase-5/quest-coverage.md`

- [x] **Step 1:** for each of the 727 quests a simulated player of the right class, nation and level, with real scripts and data: accept → progress by the real credit function or the bring items → turn in → check items, gold, experience, completion → relog → check again → try to accept and turn in once more: refused unless the data allows the repeat. Quests without an active registration start through a test-only registration. The test asserts exactly 727 runs. `Buy_a_weapon` cannot be finished with the official data (its item 120110001 does not exist): its run asserts the refused turn-in and it is named in the report; it stays switched off (K228 (4)). *(done: 33af010cf; `ro-server/tests/all_quests.rs`)*
- [x] **Step 2:** separate assertion `startable_quests_can_be_finished_in_a_served_zone`: every gate of T10 can be met and items have a source: the required zone is open to players, the region exists in a served level, a target spawns inside it, and an hour window is not empty. Quests of a closed required zone (Sevenfold 7500) are exceptions with their Phase 7 task. Allowed exceptions are one constant list with a reason and a gap row (the 2 elite quests: Phase 7 T11; the 2 Christmas quests: Phase 7 T6; quests of items that grow only in dungeons: Phase 7 T11; the quests of the two event NPCs: they wait for their switch, K219 (4); Haddar 422 and 423 and Hagard 498 and 499, whose monsters live in the clan dungeon: Phase 7 T11). Each of those tasks removes its lines. The work list by quest is section 3 of `p5-t2-report.md`; `Content::quest_report()` gives it from the server's own data. *(done: test `startable_quests_can_be_finished_in_a_served_zone`)*
- [x] **Step 3:** the coverage document: per quest its zone, state (playable, not offered, waits for a zone, waits for its event NPC) and script kind. CI `all`; commit. *(done: `docs/phase-5/quest-coverage.md`, f3d468b8c)*

### Task 20: E2E on the real client

- [ ] **Step 1:** switch the development server to a CI-green build (backup and import first). *(open: the switch of the development server to the Phase 5 tree is not recorded)*
- [ ] **Step 2:** the user follows the list "In-game test list". Each failed line becomes a fix with a test, then is tried again. *(open: the in-game list is still to be played)*
- [ ] **Step 3:** wire dump of one accept, kill, turn-in and party round as goldens, without personal data. *(open: no golden of an accept, kill, turn-in and party round yet)*

### Task 21: Final review and acceptance

- [ ] **Step 1:** three independent reviewers: (a) dupe and save paths of T3, T8, T9b, T11, T14, T15b, T16; (b) protocol and rows; (c) scripts, tick budget and party. Fix wave with tests. *(open: the close review (this audit) and its fix wave are in progress)*
- [ ] **Step 2:** acceptance list (below) checked line by line, with the evidence of each. *(open: the acceptance list is still to be checked)*

### Task 22: Closing scan and gate report (K215)

- [ ] **Step 1:** `graphify update .`; regenerate the protocol matrix and the **skill matrix (K224)**; compare every phase 5 row with its test. *(open: T22 runs at the close)*
- [ ] **Step 2:** scan both matrices for anything missing: rows not implemented and tested, open gap rows, deferred tests, `guessed` values with a possible proof, `unwired:` log lines, blocked steps. *(open: T22 runs at the close)*
- [ ] **Step 3:** enter each one into the Phase 6 plan's first task, or into the phase that owns it. Nothing stays only in this plan. *(open: T22 runs at the close)*
- [ ] **Step 4:** the gate report: done, missing, carried and where, tables and settings added, the Phase 6 summary. Wait for the user's approval, then the squash to `main` and the privacy scan before the push. *(open: the gate report and the user's approval are still to come)*

---

## Carried by the Phase 4 closing scan (2026-12-23, K215)

Task 1 step 1 works through this list too; where each line comes from: [`docs/phase-4/closing-scan.md`](../../phase-4/closing-scan.md). A line that Phase 4 closed after all is struck with its commit. P4-C41 to P4-C69 are the lines of the Phase 4 closing audit (closing scan section 8) that name Phase 5; P4-C45, C54, C55, C56, C63 and C68 name later phases and are not repeated here.

| Id | What is carried | Task here |
|---|---|---|
| P4-C1 | **The rest of the switch to client 17.0.0** (Phase 4 T41, K238 (3), K248): the values of the native tables (items, skills, shops, levels, quests) need the new client running on **our** server and the user's go; then the snapshot 2026-12-17 is imported, `migrations/build-2026-12-17/content/0171_zone_levels.sql` moves into `migrations/content`, the constants of `npc_spawn_real/shop_items.rs` and the shop texts of products 184, 275, 290 change with it (50, 40, 30 %), `client_build` changes, and the quest progress is reset after a backup (K242 (1)). Since then (closing scan 2026-12-24): the dev database already runs 17.0.0 (K261) and the 17.0.0 usmap is in use; the repository moves here (K272 (2)); the migration `9002` of the 2026-12-17 drop chances is renumbered when it moves; `map_anvil.cell` (K297) then comes from the import; the old/new comparison of the snapshot is still owed to the user | T1c, below |
| P4-C2 | 35 foods and scrolls for gathering (`BuffType` 182 to 206 without fishing): experience and speed. The item is refused and kept until then. Their skill matrix rows are `stub`, phase 5 | T15b: one percent each on time and experience; test `a_gathering_food_shortens_the_turn`. **Closed** by 3c23cc567 (verified 2026-12-25): `buff::profession` gives each of the 48 foods and scrolls its percent, `gathering::rules::turn_s` and `turn_experience` add it (`profession_buff_percent`); the item is used, not refused (`every_profession_food_adds_its_columns_percent_and_is_used`); the planned test stands as `the_speed_foods_shorten_a_turn` and `an_experience_food_raises_what_a_turn_teaches` (`tests/item_services/gathering.rs`); register section "The foods and scrolls of the professions" |
| P4-C3 | Tome of Destruction (336, 475) and Skill Recovery Scroll (315, 486) are on sale and refused without being used up (K241). K293 (2): the right-click of a skill book does nothing, as on the official server; skills open only from the skill window (today the right-click is refused with the line of K287 (2)) | T3 and T16; then the rows of `shop_items` move to the working list |
| P4-C4 | The quest skills of the class trees stay closed until their unlock can be stored; a cast is refused without a violation. K295 (batch 4-E, 3538e4b44): skills a character has already unlocked load from the database and work; new unlocks stay here | T8 stores, T16 opens; the skill matrix is regenerated there |
| P4-C5 | The merge of Phase 4's official values: the `SKILL_BOOK` constants of `drops/seed.rs` fall away, `content/0111` writes 0 into the level limits, and the generator runs once more without inputs. `phase-4-item` keeps its own copy of `tools/drop-list-chances/generate.py`; Phase 5's change is taken when Phase 4's chances are generated again | T5b, T15a |
| P4-C6 | The level 88 bosses of Death Valley kill with one plain hit (about 6,160) by their guessed values | T6, step 15 of the in-game list; K244 (3) and K245 (4) give the rule |
| P4-C7 | `zone_definition` still names 3000 "Hagard or Haddar (conflict)", and the two Hagard levels are candidates of 3000 | T5. **Closed** by `migrations/content/0110_haddar_hagard_zones.sql` (fa2ca98db; verified 2026-12-25): zone 3000 is "Haddar Lighlands" with its observed rules, zone 4000 "Hagard Castle"; the two Hagard levels move from 3000 to 4000 (`zone_map`, `zone_spawn_group`) |
| P4-C8 | A quest with both "repeatable" and `repeat_hours` can be taken at once, but its turn-in is refused until the wait is over; whether such rows exist was not counted | T13. **Closed** by T13 (91f31f040; verified 2026-12-25): the accept follows `quest::rules::may_come_again`, the turn-in `IsHourlyQuestsAndTurnableQuest` (`quest::turn_in`, refused with status `Time` while the wait of the last completion runs; test `a_repeat_waits_from_the_turn_in`). Counted: of the headers of `scripts/lua/quests`, 107 carry "again after" and 18 "again at once", none both, so no row of the data has the two together |
| P4-C9 | The hook for a killed monster (`instance/death.rs`, "unwired: the on_unit_killed hook") | T10. **Closed for the quests** by T10 (91f31f040; verified 2026-12-25): `Instance::kill_credit` calls `quest_credit_of_monster` after the loot, a player kill `quest_credit_of_player`, and a quest script with a `Killed` hook is asked (`instance/quest_kill.rs`). The debug line "unwired: the on_unit_killed hook (spec 8)" stays in `instance/death.rs` for the general hook of spec section 8, which nothing else needs yet |
| P4-C32 | **The skill matrix of Phase 4 Task 38a** lives on the unmerged branch `phase-4/p4-skills` (the tool, its pages, its CI check, the 38b verdicts in `data/skill-matrix/reviews/`). Merge it, regenerate it over batch 4-E, the skill gaps (K280 to K282), the placed skill actors (K290) and K295, and let its check run; each row still `none` or `stub` goes to its owner (`docs/phase-4/closing-scan.md` section 4) | T1, step 1; before T16 step 3 regenerates it |
| P4-C33 | **Phase 4 play rows not yet played** (`.superpowers/sdd/plans/PLAY-TEST-PHASE-4.md`), played before this phase's list: the list "Next build to try (7dd978a3e)" (Fortune Teller and every chest one item, K294; emote right-click; unlocked quest skills, K295; the anvil by its cell, K297; shop home pages; placed skill areas; landing on the ground, K306; the pet's name at the first summon); Phase 4 Task 19 steps 1 to 7 and its skill tree box (points at level 80, activation, reset, tree gate); the pet at the owner's death, logout and zone change (G-P4-83); play rows 11 to 25 (audited, not played) and 32 to 58 not yet confirmed; the user's skill ticks (Phase 4 Task 38d); the play fixes of 2026-12-23 that no session ran (P9-312, closing audit D-1): (a) a place-chosen area skill (Stunning Bolt and every area skill whose place is chosen) lands at the chosen place (fix ecf4d400f, K287), (b) one right-click of a stacked chest uses exactly one chest on client 17.0.0 (the 0x29 right-click is routed to the chest's use; if a recording shows the client also sends its normal open, the server opens only one: test `a_right_click_and_a_wheel_request_for_one_chest_in_one_tick_use_one_chest`, `crates/ro-game/tests/loot/right_click.rs`), (c) the anvil shows its spark (`ShowAnvilFx`); the unplayed parts of play rows 8, 29 and 30 (P9-330, closing audit D-2): row 8, a premium with less than 3 hours left stays open to its end (the free-reset rule of K189 (4) and its time zone); row 29, after a gate and after a town return the character is still on the mount (Phase 4 Task 39 box 2, "Mount: survives a teleport"); row 30, a registered emote is used: the character makes the move, the item is used up, and the emote stays in the list | T20 |
| P4-C37 | Gathering spawn points and respawn times from the recordings, kept by the statistics engine, in `content.gathering_point_seen` and `content.gathering_respawn_measured` (K285, K288); written on the Phase 5 side | T15b. **Closed** (verified 2026-12-25): the two tables are `migrations/content/0182_gathering_observed.sql` (636cce66b), filled by the generated `9007_gathering_observed.sql` of `tools/gathering-stats`; `ro_content::load::gathering` takes the median of `gathering_respawn_measured` where a sample exists (7bf09e460), else the level's `SpawnTime`; `gathering_point_seen` is evidence only, the server does not read it |
| P4-C41 | P9-301 (Phase 4 closing audit): Register rows for c2s 0x33 `mount_change_type` and `ServerUprageItemBp.TypeValue`; `TypeValue` 1 marked verified (play) | Closed in T1: merged as `phase-5/audit-g4` (6cb3abdc7) |
| P4-C42 | P9-302 (Phase 4 closing audit): `Expiration::Minutes` of a chest lot maps to the opening time + minutes in `loot::chest::expiry`; a test of a timed chest lot | Closed in T1: merged as `phase-5/audit-g1` (f7ba83674) |
| P4-C43 | P9-303 (Phase 4 closing audit): The type-18 dash end grounded with `GroundGrids::player_stepped`; `NoDestination` refused before the charge; real-grid tests | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C44 | P9-305 (Phase 4 closing audit): Three tests: a trade ends with the no-room text on the gold cap, the weight and the slots; nothing written | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C46 | P9-307 (Phase 4 closing audit): The portal exit grounded at placement, an exit without ground refused before the charge; register row; real-grid test | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C47 | P9-308 (Phase 4 closing audit): `NO_TELEPORT` applied to the dash, the portal (cast and pulse) and the Swap target; tests | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C48 | P9-309 (Phase 4 closing audit): Escape's town-return refusals and the placed-actor cap judged before the MP and cooldown charge; same-pass tests | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C49 | P9-310 (Phase 4 closing audit): Instance-level real-grid tests for skill warps, Escape, the cross-zone gate, the GM zone transfer and the channel move | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C50 | P9-311 (Phase 4 closing audit): A missing ground grid for a level with town or arrival points is a boot error; boot messages; boot test | Closed in T1: merged as `phase-5/audit-g2` (ac556130e) |
| P4-C51 | P9-312 (Phase 4 closing audit): (a) to (c) added to P4-C33; a test of 0x29 and `Server_ExchangeItemRun` for one slot in one tick | The test: closed in T1, merged as `phase-5/audit-g4` (6cb3abdc7). The play part stays with T20 (P4-C33) |
| P4-C52 | P9-313 (Phase 4 closing audit): Register rows 39 and 104 rewritten or struck to K294; the opening and `ChestOpening` doc comments fixed | Closed in T1: merged as `phase-5/audit-g1` (f7ba83674) |
| P4-C53 | P9-314 (Phase 4 closing audit): The 17.0.0 played marks entered; the 55 wrong and 64 text-against-data verdicts judged again after the `p4-skills` merge | T1 with P4-C32: **open**, it waits for the skill-matrix job |
| P4-C57 | P9-318 (Phase 4 closing audit): `IsResetQuest` renamed `IsOnlyGradeUpdate` in the RE note and the register row | Closed in T1: merged as `phase-5/audit-g4` (6cb3abdc7) |
| P4-C58 | P9-319 (Phase 4 closing audit): A Rearrange with `weight_in` > 0 that does not fit at apply is refused; a test of two moves in one tick | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C59 | P9-320 (Phase 4 closing audit): The stale serial holder is kicked or reloaded, not the committer; a test that the owner enters again | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C60 | P9-321 (Phase 4 closing audit): One test per trade offer refusal: `StackFull`, `Full`, refused items, gold | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C61 | P9-322 (Phase 4 closing audit): Zone transfer, stall, gathering and enemy-nation cases in the trade-end test | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C62 | P9-323 (Phase 4 closing audit): A test of the bank's `inventory_full` refusal and its order against `too_heavy` | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C64 | P9-325 (Phase 4 closing audit): Refused expiry serials remembered until the next entry; test | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C65 | P9-326 (Phase 4 closing audit): The injected clock passed to the start-item expiry and the deletion of an animal entry; fake-clock test | Closed in T1: merged as `phase-5/audit-g3` (9304050ca) |
| P4-C66 | P9-327 (Phase 4 closing audit): The anvil's paid chance in exact integer arithmetic; boundary tests | Closed in T1: merged as `phase-5/audit-g1` (f7ba83674) |
| P4-C67 | P9-328 (Phase 4 closing audit): `is_busy` and the zone-transfer check applied in `open_chest`, answered `BusyOrDead`; test | Closed in T1: merged as `phase-5/audit-g1` (f7ba83674) |
| P4-C69 | P9-330 (Phase 4 closing audit): The unplayed parts of play rows 8, 29 and 30 added to P4-C33 | The list: closed in T1, merged as `phase-5/audit-g4` (6cb3abdc7; P4-C33 holds them). The play part stays with T20 |

### Task 1c: Switch the server to client 17.0.0 (P4-C1)

**Needs the user** (one session with the new client on our own server) and a backup first. Nothing else in this phase waits for it: the quests run on both builds.

- [x] The list for the user's session, from the hand-over of the snapshot: start the new client against our server, load the read-only dumper, export the native tables. No official session is read. *(done: `data/builds/2026-12-17`, hand-over of the snapshot (P4-C1))*
- [x] `data/builds/2026-12-17` complete; `ro-import check-mappings` and `import` on a scratch database; the comparison old/new shown to the user. *(done: e15f31f96; the comparison page 6944c6dc4)*
- [ ] The migration of the zone levels, the tests that name old paths, the changed percents and shop texts. The rules of the patch that come with rows: no attack on sight in five maps, the new pause between hits (`MeleAtackSpeed` only once its meaning is read, R-PROTO-1). *(open: zone levels and paths done (content 0171, 0175, 0176); no attack on sight in five maps and the new pause between hits are not recorded)*
- [ ] The quest reset script on a restored copy, then the switch: backup, reset, `client_build`, import, start. Going back is one setting and a new build (K248). *(open: the quest reset and the switch of the development server are not recorded)*
- [ ] Every matrix row that says "to check again (17.0.0)" is tried or stays marked (K254, K256). *(open: many rows still say "to check again (17.0.0)")*

---

## New tables, columns and settings (proposal; approval is separate)

**Two new tables, four new columns, one index, all additive and approved (K230 (3)).** The third approved table, `skill_quest_offer`, is not needed: no NPC opens a skill quest. All other quest tables were approved with K61. Parties are in memory only.

| Object | Change | Reason |
|---|---|---|
| `content.quest_offer_switch` (new, server-owned) | `quest_id` integer FK `quest_map`, `npc_id` integer, `zone_base_id` integer, `quest_type` smallint (1 start, 2 end, 10 and 11 wheel with NPC 0), `is_offered` boolean default false, `updated_at`; PK (`quest_id`, `npc_id`, `zone_base_id`, `quest_type`). Created by T2 | switch on each of the 211 quests singly; an import would undo a change of `quest_registration` (K219 (3)) |
| `content.quest_rule_override` (new, server-owned) | `quest_id` integer PK FK `quest_map`, `repeat_hours` integer NULL check > 0, `reason` text not empty. Created by T2, 2 rows from the import command | K228 (3); an import would undo a change of `content.quest`. When Phase 8 builds its general override table, these rows move there |
| `game.character_skill_quest` | `unlocked_at` timestamptz not null default now(), `unlock_source` smallint not null, check 1 to 3 | when and how a skill was unlocked (K228 (2)); the table is empty |
| `content.spawn_point` | rows only: the two event NPCs, `is_enabled` false | K219 (4); the column exists |
| `game.player_event_timing` | unique index `(character_id, data_type)` where `character_id` is not null | one row per character: the earliest next spin of the wheel |
| `game.quest_progress` | `owed_experience`, `owed_battle_points`: `bigint not null default 0`, check `>= 0` | points of a turn-in survive a crash or an unknown outcome (T11). Additive: may be built, shown to the user in the morning (K213 (2)) |
| economy log | nothing new: the client's own reasons (T3's table) | K133 |
| `content.zone_map`, `zone_spawn_group`, `npc_stat`, drops, `spawn_group` | rows only | T5, T6, T15 |
| `content.zone_map.landing_level_number` | `integer NULL` (NULL = the zone's own number), appended by content 0300; approved (K270 (1)) | T5b package 0: the `LevelNumber` of the town points a zone lands on, where a level's points carry another zone's number (`docs/phase-5/maps.md` section 6, `zone_map.md` decision 8) |
| `content.zone_entry_closed` (new, server-owned) | the zones only a GM enters until the named task opens them; content 0310; approved (K271) | T5b: dungeons, arenas, Exile Island, Sevenfold and the provisional zones (`docs/data/tables/zone_entry_closed.md`) |
| `content.map_floor_gate`, `content.map_floor_gate_destination`, `content.map_sublevel` (new, server-owned seeds from the client's level file) | Narun Tower's floor gates, their menus and its 20 streaming sublevels; content 0280; approved (K326) | T5c (`docs/data/tables/map_floor_gate.md`, `map_floor_gate_destination.md`, `map_sublevel.md`) |
| Settings | script limits (T4); party vitals interval; accepted quest limit; party size, invite and disconnect time; credit ranges (2, read values); `daily_reset_minute_utc`; `quest.wire_utc_offset_minutes`; the wheel conditions of T14 (5); removed rune bonuses | every guessed value stays changeable |

## RE questions for the peer

None is open.

Only a capture or the official server can answer, and nothing waits for it: which monsters credit every damager and how `IsParty` and `IsOnlySolo` act (R9, G-P5-03); the failure codes of the skill transfer (R8); what fills the disabled hash list (R12, G-P5-06); the units of the gathering times (R7).

Answered and worked in: R1, R2, R3, R4, R5 to R18, R20, the distance unit. R19 is answered too: the skill is chosen in the skill tree, the book is only the price.

## Questions only the user can answer

| Id | Question | Options | Recommendation |
|---|---|---|---|
| U7 | The chance to get a quest item from a gathering node is in no source | always one / a chance | **always one** |
| U8 | Rune values: success 60, 70, 80, 90 % by quality (client and official text agree); fees and removal from the client's table (writing on a Common item: 1 million there, 2 million in the official list) | accept / 2 million for Common / always succeed | **accept** |

None of these stops a task: each changes a setting. **Answered:** U1 to U5 (K219), U6 and U13 (K230), U9 (K223), U10 and U12 (K216), U11 (K227).

To tell, not to ask: quests need no NPC dialogue scripts, because the client builds the dialogue itself; every accept and turn-in runs the quest's own Lua line, which hands over to one Rust function, and killing monsters never runs Lua; quest skills are closed until skill quests can be done.

## In-game test list for the user

1. Dorion: talk to a quest NPC, accept a kill quest. It appears in the quest list once, not twice.
2. Kill one of its monsters: the counter goes up by one. Log out and in: the counter is the same.
3. Finish it and turn it in: items, gold and experience arrive once. The quest is in the finished list. Log out and in: the NPC does not offer it again.
4. Accept a quest and cancel it: it disappears, and stays away after a relog.
5. Accept five quests, then a sixth: refused. If you know another limit from the official server, say so.
6. Turn in a quest with a full bag: refused with a message, and no quest item is lost.
7. A quest where you choose the reward: only the chosen item arrives.
8. A bring quest: collect the items and turn them in; they leave the bag.
9. Two players: invite, accept, look at both frames; change the leader; kick; invite again; leave.
10. In a party, one player kills a quest monster near the other: both counters go up. Far apart (over 60 m): only the counter of the one who did the most damage.
11. Below level 84 or without a premium (Elite does not count) the quest wheel refuses. With both, spin once: a quest arrives and shows about four hours left. Spin again: refused.
12. A quest skill you have not opened cannot be used, also not through the assistant. Right-click a skill book, choose the skill, pay with books and gold: the skill can be used. Relog, use it again. Say what window opened, or that none did. Reset your skill points: the skill needs its points again, not the books. Change the class: as many skills of the new class are open, from the lowest level.
13. Open a slot on a weapon with a Tome of Genesis and put a rune in: the bonus shows in the tooltip and in the stats. Remove it with a Tome of Destruction: the slot is empty and the bonus gone.
14. Go to Haddar with a Lunaskar character and to Hagard with a Protean one, accept a quest there, kill its monster, die once, return.
15. Death Valley: accept a kill quest and finish it. Say which monsters are far too strong or too weak: their values are guessed.
16. In the quest window use the walk button of a target: the character walks there. Use "Teleport (Item)" with a Monster Tracker Scroll: one scroll is used and you stand at the monsters. Again at once: refused for 30 seconds.
17. Accept a delivery quest: its item is in the bag at once. Bring it to the other NPC.
18. Wear a full item set: the set bonus shows in the stats and goes when one piece is taken off.
19. Move an item from one extra bag to another; relog: it is where you put it.
20. Open the last chest of a stack: the item arrives and the stack is gone.
21. Pick a quest herb or shell with the right tool: one item arrives, and after some turns the plant is gone for a while.
22. Narun Tower: go through the gate, change floor three times: the floor appears, you stand on it, monsters are there. Finish one of its quests.
23. Narungard and Arden Valley: enter, walk around, fight, die once, return.

## Acceptance

- All rows of phase 5 are `implemented` with a test (K112): 45 once the three streaming records go to Phase 8 (K320). Two of them are built and never sent, with the reason in the matrix: `ClinetPartyInviteUI`, `OpenClinetPlayerSkillQuest`. `ClinetCoplateAcceptQuest` is sent since T11 and `verified (recording)` (corrected at the close audit, D-15).
- `all_quests` runs 727 of 727, each through its Lua entry.
- Every line of the table "Finished stays finished" has its test, seen red once; the same for the unlock table of T16.
- Every test of a task written ahead has been seen red once (section "Two stages").
- CI `all` and `full` are green on the integration branch.
- The anti-dupe suite covers turn-in, rune, delivery accept, skill quest, slot teleport, wheel and gathering; each guard is mutation-checked.
- A test with 100 players sending quest requests in one tick: the scripts stay within their steps per tick and every request is answered in that or a later tick.
- The in-game list has passed.
- The closing scan is entered into the Phase 6 plan; the gate report is approved.

## Coverage

**Rows (46 of 46):**

| Task | Rows |
|---|---|
| T5c (6) | `ClientAckUpdateLevelVisibility`, `ClientFlushLevelStreaming`, `ClientUpdateLevelStreamingStatus`, `ClientUpdateMultipleLevelsStreamingStatus`, `ServerUpdateLevelVisibility`, `ServerUpdateMultipleLevelsVisibility` |
| T3 (3) | `rune_socket_request`, `rune_socket_result_success`, `rune_socket_result_failure` |
| T7 (13) | the 8 + 4 + 1 party rows listed above |
| T9a (7) | `AcceptQuest`, `ClinetNewAcceptQuest`, `ClinetCoplateAcceptQuest`, `ServerGiveQuest`, `ClinetGiveQuest`, `GetServerQuest`, `UpdateAcceptedCompletedQuests` |
| T10 (2) | `SendClinetUpdateQuestTask`, `ClinetUpdateAcceptedQuest` |
| T11 (2) | `TurnInQuest`, `UpdateCompletedQuestInfo` |
| T14 (5) | `Server_CanSpinRandomDynamicQuest`, `Client_CanSpinRandomDynamicQuestStatus`, `Server_GetRandomDynamicQuest`, `Client_GetRandomDynamicQuestRequest`, `RandomizeQuestAccept_Client` |
| T15b (1) | `Server_PossesObject` |
| T16 (5) | `ClinetRecvSkillOpen`, `NativeServerPlayerSkillQuest`, `OpenClinetPlayerSkillQuest`, `Server_CharacterSkillTransferRequest`, `Client_CharacterSkillTransferRequestResult` |
| T17 (1) | `Server_GmQuestOperation` |
| T18 (1) | `Server_TeleportQuestSlot` |

Moved out: Collection Race Plus (10) → Phase 7; the 8 `NPC_C` copies → Phase 8 (K207).

**Gap rows:**

| Gap | Task |
|---|---|
| G-P1-25 server time | T13 (stays open for the official zone) |
| G-P5-01 progress encoding | T1, T8, T9a |
| G-P5-02 reset list and wheel | T13, T14 (K227) |
| G-P5-03 kill credit | T10 (guessed rules) |
| G-P5-04 units and flags | T11 |
| G-P5-05 slot positions | T18 |
| G-P5-06 disabled hashes | T9a checks the list; what fills it needs a capture |
| G-P5-07 data errors | T2, T19 |
| sponsor letters without a source (33 quests off), wheel monsters placed under another number (8 quests, with Narun Tower), `VisitThroktheMiner` without an end NPC (new, from T2's report) | T2; reopened by a source or a place |
| G-P5-08 who opens a skill quest: the book, no NPC | T16 (closed; the window: rest of R19) |
| G-P3-140 Death Valley's monsters | T6 |
| G-P4-06 item 120110001 | T2, T19 |
| G-P4-24 | T16 |
| G-P4-112 | T15b |
| G-P4-04 (gathering half), G-P4-14, G-P4-15 | T15b |
| G-P4-151, G-P4-153 | T16 |
| G-P4-152 | T9b (the clan half: Phase 6) |
| G-P4-171 | T3 |
