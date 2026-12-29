# Phase 7 — Event: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development to run this plan task by task. Each task's steps use checkboxes (`- [ ]`).

**Goal:** events, dungeons, PvP rooms, the duel, world bosses, castle war, rankings and titles, the daily systems and Collection Race Plus run from start to finish on the real client, with every reward granted exactly once.

**Architecture:** one `EventDirector` in the World layer owns every schedule, registration, queue and run, and the state that all channels share (castle war, Sevenfold, server-wide draws). A room or a dungeon is an `Instance` of its own, opened at runtime behind an existing endpoint, with an event module attached. The flow of an event is Lua over data; the engine under it is Rust. The director and the instances talk only by messages. Rewards, money and records are Rust transactions with a claim that can be used once.

**Tech stack:** the workspace as it is (Rust, tokio, sqlx and Postgres, Luau through `ro-script`, socketioxide in `ro-social`). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` §8 (instances and EventModules), §9.3 (two-phase tick), §11.4 (anti-dupe), §12 (Lua), §17 and §20.

**Branch:** `phase-7-event`, from `main` after Phase 6 is accepted and the user says go. Worktrees `.superpowers/wt/p7-<task>`. Code is written before that, unbuilt, on branches of its own: see "Working ahead" (K225).

**Binding sources (R-PROC-1), named in every subagent prompt:**
- `docs/rules/code-and-architecture-rules.md`
- `docs/brainstorm/2026-12-06-decision-log.md`. This phase: K7, K12, K15, K34, K52, K64–K69, K77, K82, K83, K88, K90, K113, K131, K132, K138–K140, K145, K150, K161, K171, K205, K207, K213–K226
- the spec, this plan's task text, `docs/superpowers/plans/2026-12-06-roadmap.md` (Phase 7), `docs/superpowers/plans/future-phase-row-coverage.md`
- `docs/research/web/2026-12-22-open-rules.md` sections 5, 7, 8, 9 and the value tables under `docs/research/web/tables/`
- `docs/data/event-spawn-model.md`, `docs/data/tables/` (groups 14g, 14h), `docs/phase-7/`, `docs/phase-4/re-blueprint-server-bodies.md`, `docs/phase-3/hdko-towers-time-bosses.md`

**Status of the numbers.** A value marked *guessed* has no proof and is registered under R-PROTO-10. A table or column marked *proposal* needs its own approval before its migration merges. Migrations are named without a number: the controller gives out every migration number of all phases at the merge. A change that is not purely additive is marked and asked separately.

**Corrected 2026-12-22** after the plan reviews and the controller's rulings. The interfaces of Phases 5 and 6 below are the names in their plans. **Second correction the same day:** the public sources (`docs/research/web/2026-12-22-open-rules.md`) are worked in; see "Public values". **Third correction the same day:** the RE peer's answers 7-01 to 7-35 are worked in; see "RE answers". They are facts about the client only; what the server decides stays `guessed` or open. **Fourth correction the same day:** an independent review and the user's answers of K226 (room runs, restart rules, Lua, who gets a reward).

---

## Global constraints

- **Protocol:** catalog first, generated code never hand-edited, no magic numbers (R-PROTO-4/5). A field whose meaning is open is not coded (R-PROTO-1/2); the section "RE answers and what is still missing" says what waits. The entity writes its own packet (R-PROTO-6). Decoding never panics and never trusts the client (R-PROTO-7). Every record gets a round trip and a malformed-input test; a captured record gets a byte golden (R-PROTO-8). No replay (R-PROTO-9).
- **Architecture:** nothing awaits or blocks in the tick (R-ARCH-1). State changes only in the apply phase, by an `Effect` (R-ARCH-2). World, director and instances share nothing mutable (R-ARCH-3). Clock and RNG are injected (R-ARCH-8); every deadline goes through `ro_game::deadline`. Addresses and ports come only from the game-server tables (R-ARCH-9). Lua returns Effects only (R-ARCH-11).
- **Database (K171):** scores, counters, queues and votes live in memory. The database is written when a run starts, changes its durable state or ends, when a character enters or leaves a room, and when something is claimed or paid. Never per kill or per score.
- **Time:** the calendar is Turkish time, fixed UTC+3 (`event_time_zone` = `Etc/GMT-3`, K64). Daily resets are at 22:00 Turkish time = 19:00 UTC (K219 (5)), except the **dungeon entries: 12:00 Turkish time = 09:00 UTC** (K226 (1), a setting). Phase 5 T13 makes the setting `daily_reset_minute_utc` = 1140 and the function `game_day(now, reset_minute_utc)`; this phase calls it with that setting, and for dungeons with its own setting `dungeon_reset_minute_utc` = 540 (Task 10). A stored day only moves forward: `DayCount` (Task 7).
- **Rust:** no `unwrap` in production code; checked or saturating arithmetic for money, points, scores and counts (R-RUST-2/3); files of about 500 lines (R-RUST-12).
- **Tests:** test first, no soft-skip, vacuum guard on every loop over loaded rows, no arbitrary tolerance (R-TEST-1..4).
- **Build and test only through the queue.** Each merge: `quick,db,golden,codegen,deny`; every fifth merge and the acceptance: `all,full` (K117). `graphify update .` after each merge.
- **HDKO** is a design reference; a value taken from it is *guessed*.

## Anti-dupe and save rules of this phase

These bind every task that moves items, gold, experience, battle points or a counter that is worth something.

1. **Two claim paths, one set of keys.**
   - **Rider:** one online player takes or buys something. `ItemTxn` gets `claim: Option<RewardClaim>` (Task 7), written by the item repository in the same database transaction as the items and gold.
   - **`ClaimBatch`:** the director pays many players at once, or players without an instance: the end of a room, lucky draw winners, rank rewards, refunds. One database transaction writes the claim rows and `game.pending_reward` rows, never a bag. The player's instance is told (`InstanceInput::RewardParked`) and delivers by the normal pending delivery; an offline player gets it at login.
   - Both use the same claim keys. The primary key or a conditional UPDATE makes a claim single-use; a conflict changes nothing and is answered "already taken".
2. **Lock, commit, apply (§11.4).** Items, gold and points a player pays are locked when the request is accepted; the Effect is applied when the commit message arrives.
3. **Unknown outcome (K145).** The operation is not retried. The player is disconnected and the next entry loads what the database holds.
4. **Points and experience as a price** travel in the item transaction, by the `PointChange` rider that Phase 6 Task 12 builds. The character save writes these values as absolute numbers, so it must not undo them: while such a transaction is pending, and in every later save of that session after an unknown outcome, the save leaves out level, experience, `loyalty` and `loyalty_monthly`. **A save that leaves them out settles no owed row either** (rule 5).
5. **Points and experience as a reward** are owed, not paid at once (the pattern of Phase 5 T11 on `game.quest_progress`). They are rows of `game.pending_reward`, written with the claim. The instance grants them in memory; the next save that holds the granted values marks these rows delivered **in the same database transaction**, conditional on `delivered_at IS NULL`. At load an owed row is granted once. A crash, a dropped save or an unknown outcome neither loses nor doubles them.
6. **Not online, or no room in the bag:** the item reward becomes rows of `game.pending_reward` in the same transaction as the claim. Delivery is its own transaction: mark delivered and insert the item. A second delivery finds no undelivered row. This store holds the rewards of this phase only; `game.market_claim` (Phase 6) holds sold, bought, cancelled, expired and clan shop goods.
7. **Drawing.** Random results (spin, lucky draw, pool rewards) are drawn once on the server before the transaction is built and are part of it. A refused transaction throws the draw away; the client never sees a result that was not committed.
8. **Entering is a claim too.** The dungeon entry count and the `character_event_room` row are one transaction, committed before the teleport is issued. It is given back only while the player has not arrived (`arrived_at` is NULL, K226 (4)).
9. **A duel's stake** stays in the bag, locked (Task 19). Party and clan stakes, which would leave it, are closed (Task 14b).
10. **Leaving.** While a character is in a room its save keeps the zone and position it came from; `character.zone_id` never points into a room (event model rule).
11. **The end of a room is one transaction** of the director: `ended_at` and the result, the claims and `pending_reward` rows of everybody who gets something, and the deletion of the room's `character_event_room` rows. Before it nothing was paid; after it nothing is refunded.
12. **A payment that starts on a socket** (spin, lucky draw) goes socket → World → the player's instance → `ItemTxn`. A character in a transfer or without an instance is refused. The director only holds a seat before and confirms after the commit.

## Review focus

Conditions the spec implies and that are most likely to bite. Each is pinned by a test in the task named.

1. The server stops, or one room panics, while people are in rooms: everybody is back in the old zone and can log in, a run is paid or not, never half (Task 4c, 5).
2. The same reward claimed twice: double click, two sessions, reconnect during the commit (Task 7).
3. The last player leaves or disconnects from a dungeon or a queue: no room, row, reservation or lock stays behind (Task 4b, 4c, 14).
4. A full bag at the end of an event: the reward waits, it is not lost; a full bag is no way to avoid paying a stake (Task 7, 19).
5. A schedule that is due while the same event still runs, or that passed while the server was down: exactly one or no run, never two; an event of days or weeks goes on after a restart (Task 5).

---

## What exists and what is new

Checked in the code and the migrations on 2026-12-22 (branch `phase-4-item`); Task 1 checks again after Phases 5 and 6.

### Tables that exist (approved: K64–K67, K82, K88)

| Table | Content today | State for this phase |
|---|---|---|
| `content.dungeon` | 9 | imported from the client |
| `content.dungeon_difficulty` | 38, of which 4 "NOT ACTIVE" | imported (level ranges as text, `80-85`) |
| `content.dungeon_feature` | 48 texts such as `120% XP Bonus` | imported; the bonus percent is read from the text by the loader (Task 3) |
| `content.dungeon_displayed_drop`, `dungeon_quest` | 1101, 10 | imported; display only |
| `content.event_calendar`, `event_calendar_reward` | 21, 51 | imported |
| `content.event_default_skill` | 9 (`L_MountRace`) | imported |
| `content.deathmatch_character_data` | 48 | imported |
| `content.npc_agree_mode`, `npc_agree_spawn` | 589, 144 | imported, inert (K140 U-1) |
| `content.rank_reward` | 10 (zone 6000) | imported |
| `content.specific_title_bonus`, `specific_title_bonus_effect` | 21, 160 | imported; the recalc reads them, no character holds a title (G-P4-27) |
| `content.collection_race` | 1 | imported (old asset) |
| `content.map_region_skill_rule` | 8 | loaded and enforced; the shape is open (G-P3-34) |
| `content.event_definition` | 23, ids −1 … −23 | seeded (`ro-import level-spawner`) |
| `content.event_schedule` | 28: 5 time boss, 21 calendar, 1 window, 1 once | seeded; calendar, window and once rows are disabled |
| `content.event_spawn`, `event_completion_reward` | 8, 146 | seeded (121 from the client, 25 from web research) |
| `content.spawn_group`, `spawn_point`, … | 2494 points, 237 of them towers | seeded |
| `game.event_run`, `event_state`, `character_event_room`, `character_event_ban`, `character_dungeon_entry`, `character_event_reward`, `collection_race_run`, `character_collection_race` and its three counters | runtime | empty, no repository code |
| `game.player_event_timing` | runtime | not of this phase: Phase 5 T14 uses it for the quest wheel |

### Empty: the operator or this phase must fill it

| What | Proposal for the start | Who |
|---|---|---|
| `event_schedule.is_enabled` of the 21 calendar rows | the client's hours, confirmed by the official page but for two rows (see "Public values"); enable per sub-project when it is accepted; user question U1 | Tasks 5, 15, 17, 18, 22 |
| castle war date | a second schedule row, `interval` 20160 min, anchored at the seeded date, Saturday 21:30 | Tasks 5, 23a |
| the times of the window bosses (−4) | 20:00–22:00 Turkish time daily, guessed (not in the client, RE 7-15; needs a capture) | Task 21 |
| registration and announcement leads | registration opens 15 min before the start, notices at 15, 5 and 1 min, guessed | Task 5 |
| priorities | 100 for rooms, 50 for zone events, guessed. **No exclusive group for room events**: two of them may overlap; "one character in one room" is the key of `character_event_room` and the `RegistrationView` | Task 5 |
| `event_stage` | stays empty: no seeded event has stages; the loader accepts rows | Task 3 |
| `zone_bonus` | stays empty = no bonus; 0 = no bonus and 100 = +100 % (guessed, see Task 24) | Task 24 |
| `zone_requirement` | Blood Valley: 10,000 battle points (client text) | Task 15 |
| `event_calendar_reward_server_setting` | rank columns NULL, `chance_basis_points` 10000 = always, shown = granted, guessed | Task 7 |
| dungeon entry limits, key dungeons, group minimum, time inside (`event_definition.configuration`) | from the public dungeon table (Task 10) | Task 10 |
| Sevenfold reward | client data: 385053000 × 1 for the winner | Task 22 |
| `collection_race_scenario` and its rules | one Dorion hunting scenario, user question U11 | Task 31 |
| sign-in, spin board, bingo, lucky draw, king titles, election, rank periods | no table exists; proposals below, start content from the public tables (next section) | Tasks 25–30, 36 |

### Public values

The official site and forum answer many numbers the client lacks. Their value tables are documented in full under `docs/research/web/tables/`, one Markdown file and one CSV or more per topic. The rows of the fan guide are kept apart, outside the repository, in `docs/research/local/guide-tables/` under the same file names (K220 (4)). **No task reads a web page.**

| Topic in `docs/research/web/tables/` | Goes to | Task |
|---|---|---|
| `02-clan-rules.csv` (the building tables are Phase 6 T12b's) | clan dungeon rules (36 rows; 3 more in the local folder) | 11c |
| `03-ranking-bonuses.csv`, `03-king-election-rules.csv` | check of `content.specific_title_bonus`; `content.king_title_bonus`; election settings. Only local: `03-king-titles.csv` and 11 of 17 election rules | 25, 26, 36 |
| `06-event-calendar.csv`, `06-event-rules.csv`, `06-event-rewards.csv` | schedule check, scores, leave rule, castle war. Only local: 1 calendar row, 18 rules, 7 rewards | 5, 14–18, 22, 23a |
| `07-dungeons.csv`, `07-dungeon-rules.csv` | entry limits, keys, minimum size, time inside. Only local: Darkness Cavern, Svaland and Kaleb's Dungeon, and the time inside of the others | 10, 11a–11c |
| `08-daily-rules.csv`, `08-spin-rewards.csv`, `08-new-year-drops.csv` | spin board, bingo, lucky draw. The sign-in list comes from the capture (K217). Only local: 101 of 113 spin rewards, 20 of 28 New Year drops, 7 daily rules | 28–30a |

Rules for all of them (controller's ruling 14):
- The CSV is the import source: `ro-import` gets a mapping file per table with a row check, like every other source. Item names are resolved to item ids by the import; a name without an id is **listed as an error row and not imported**, never guessed.
- Each row keeps its source: official = the row's status is `observed` with the source key; a player report is not imported.
- **Guide rows (only in the local folder) never enter the repository (K220 (4)):** no import file, seed, migration, fixture or golden holds them. Each such value needs another source (an official text, the client, the recording of K220 (2)); without one the repository has our own default, marked `guessed`, or the function stays closed. For our own server the operator may keep the rows in a **local values file outside the repository** (`RO_LOCAL_VALUES_DIR`, unset = none), which `ro-import` reads after the seed and marks `guessed`. Where a task below says "guide", it means: from that file, never typed into code or a migration. Task 3 builds the reader and the test `no_tracked_data_file_names_a_guide_source` (scope `quick`).
- Data of our own client stands where the client shows it to the player. A public value that differs is written into the import report. Known: two hours in the calendar (below), the entry levels of Inferno Temple (client 79–85, official 84) and Deathmatch (client 70–85, official 84, PN 9.5.0).
- What the user already decided is not changed (K214).

**Calendar.** The official page of 2026-12-22 has the same hours as the client's 19 rows without Sevenfold (that one is in PN 16.0.0 and F 21636, see Task 22), except: Lucky Draw 14:00 (client 14:30) and the last Mount Race 03:00 (client 06:00). The client's window shows its own hours, so those run (U1). The page also proves that `EventDay` 1 is Monday: rows 3, 5 and 7 of Blood Valley are Wednesday, Friday and Sunday. Castle Defence War runs every two weeks on Saturday at 21:30; Titan's Arena shares that date but is closed since 13.0.0 and stays off.

### Code that exists

- **World:** `ro-game/src/world/` with `Registry`, `ChannelKey`, `ChannelOpen`, `WorldHandle::open_channel`, `TransferRequest`, `TransferKind`, `TransferPort`, slot reservation and TeleportHash. Channels open only at boot, one instance per endpoint. There is no room, no second instance on an endpoint, and a transfer's final save writes the destination zone.
- **Instance:** `ro_game::spawn_instance`, `InstanceInput`, `Effect`, `npc/spawn.rs` (`SpawnManager`, by level), `npc/boss.rs`, `npc/schedule.rs`, `ai/`, `death/pvp.rs` (battle points of a kill), `trade/` (`ETradeType` handshake, Normal only), `item/txn.rs` (`ItemTxn`, `EconomyReason`, `Counterpart`), `Player::titles` (always empty).
- **Content:** `SpawnerClass` knows dungeon, wave, event-room, tower, monument, portal and hour-window spawners and gives them the verdict "Phase 7"; `SkillArea::contains` returns `Option`; `TitleBonusTable::title`. There is **no** loader for any `event_*` or `dungeon*` table.
- **Social component:** `SocialSystemComponent` is already opened under the controller and named by its own NetGUID (`zone/udp_join/actors.rs`, `PlayerActors::social`); server calls on it work today. Of the client's calls on it only the GM panel's are served (`zone/udp_join/receive.rs`).
- **Social:** `ro-social/src/subevent.rs` is a stub: it answers the sign-in, sends an empty list and echoes the client's keys.
- **Matrix:** 14 stub rows: the 11 `socketio:subevent.*` rows, the two event status map rows and `ClientExternalBonusInfo`. Everything else is `none`.

### What Phases 5 and 6 deliver

Names from `2026-12-22-phase-5-quest.md` and `2026-12-22-phase-6-social.md`. Task 1 checks each in the code; a missing one becomes a task of the first wave.

| Interface | From | Used by |
|---|---|---|
| `PartyId`, `PartyMember`, `PartyView`, `PartyUpdate`; `WorldHandle::{party_command, party_of, subscribe_party}`, `Instance::party_of` | P5 T7a | Tasks 10, 14, 31 |
| `game_day(now, reset_minute_utc)`, `daily_reset_minute_utc` | P5 T13 | Tasks 10, 25, 27, 28 |
| the script host (`ro-script`: sources, limits, one VM per owner, `reloadlua`) and its registry of functions; the reserved table `event` (`.superpowers/sdd/ahead/lua-api.md` §7) | P5 T4, T12 | Task 6 |
| `quest::credit(victim, &[QuestCredit], &catalog, &logs) -> Vec<Progress>`, a pure function called from `instance/death.rs`; the party range is 100 m in a dungeon room (constant ready) | P5 T10 | Tasks 11, 31 |
| gathering and its hook `Instance::gathered` (`ro-game/src/instance/gathering.rs`), called once per committed turn with `Gathered { player, object, item, count }` (test `a_gathered_item_raises_the_hook_once`). **Phase 5 left it a debug line:** Task 31 adds `Effect::Gathered` and raises it there (audit C-9) | P5 T15 | Task 31. The fishing hook is **not** there: Task 31 builds it |
| the owed columns of `game.quest_progress`, cleared by the save | P5 T11 | Task 7: same pattern, other table |
| the exception list of `startable_quests_can_be_finished_in_a_served_zone` | P5 T19 | Tasks 6 and 11 empty their part |
| the packages of all event and dungeon levels: zone row, ground, start point, spawns off, boot test (`docs/phase-5/maps.md`); Death Valley's stats and enabled spawns | P5 T5b, T6 | Tasks 4, 10, 11a–11c, 15–18, 21, 22, 23a open them |
| `ClanHandle::command`, `ClanRight`, `InstanceInput::Clan(ClanUpdate)`, `Instance::clan_of -> Option<&ClanTag { id, name, authority, grade, cape, alliance, bonuses, version }>` | P6 T4, T10 | Tasks 11c, 14, 22, 23a, 23b |
| `trait ClanService` and the clan socket router (`ro-social/src/clan/`) | P6 T11 | Tasks 11c, 28, 30b, 36 |
| `SocketIdentity` (verified session of a socket) | P6 T5 | Task 30 |
| `Client_ResetPointCallback`; the action point reset; **the monthly reset setting** (day 1, 22:00 Turkish time until U13 is answered). Phase 6 T18 owns it; P9-442 created it as `SeasonResetDayOfMonth` = 1 (migration `content/0901`), at the time of `daily_reset_minute_utc`; Phase 7 only reads it | P6 T18 | Task 25 |
| the market tax (3 %, out of the seller's income) and where it is booked | P6 T16, T17 | Tasks 23b, 26 |
| the cast path of monsters and their skills (G-P3-51, K224) | Phase 4 T38c | Task 13 |
| `ClanBonuses`, buildings and warehouse (K220 (3)) | P6 T12b | Tasks 11c, 36 (clan level) |
| `ClientExternalBonusInfo` as a stub on entry | Phase 4 | Task 26 fills it |

There is no mail: `docs/phase-6/re-mail.md` shows that the client has none. No interface of Phase 5 grants items and experience in one transaction.

---

## Decisions of this plan

**D1. Who owns what.**

| State | Owner | Durable copy |
|---|---|---|
| schedule, registration, queue, occurrences, room runs | `EventDirector`, one task beside World | `game.event_run`, `game.event_room_run` |
| castle war: phase, owner, tax rate, next date, balance | `EventDirector`, once for the whole server. The balance goes up only by the director's delta and down only by the withdrawal in the leader's transaction (Task 23b); nothing writes it absolutely | `game.event_state`, `channel_number` 0 |
| Sevenfold gate: state, owner clan and nation | `EventDirector`, once | `game.event_state`, `channel_number` 0 |
| score, timer, votes, participants inside a room | the room's instance (event module) | result row at the end |
| boss, tower and portal actors | the channel's instance | none |
| rankings, title holders, king election and vote | `RankingService` task in World | proposal tables, Tasks 25, 26 and 36 |
| lucky draw rounds | `EventDirector`; `ro-social` and the zones are only fronts | `game.lucky_draw_*` |

**Castle war is one event for all channels.** The director runs its state machine and publishes `CastleWarSnapshot` to every instance when it changes. The fight happens in one war instance (zone −4, `L_CastleDefenceWar`) that receives the participants of every channel. An instance never changes the owner: it reports `ObjectiveHeld { clan, since }` and the director decides, commits and publishes. The war instance is not split into channels (spec §20), so it has a cap: 500 players (K34), seats per clan a setting, 30 (guessed).

**D2. An event's flow is Lua over data; the engine is Rust (K16, K226 (2)).** As with the quests:
- Every event of the catalog is registered in Lua exactly once. A plain event is one call, `event.simple("<code>")`: the Rust module of its kind runs it from the tables.
- A special event has a script, `event.define("<code>", { … })`. Its hooks add to the module's steps or replace the ones that are flow: when stages change, waves, notices, scoring, who wins.
- Rust keeps, in every case: schedule, registration, matching, rooms, who may enter, combat rules, clocks and limits, and every reward, price and record. **No Lua function gives an item, gold, points or a claim.** A script says who won; the tables say what that pays.
- The table `event` and its functions: section "The Lua table `event`".

**D3. A room is an instance, and it has a run of its own (K226 (4)).** It has its own actor ids, NetGUIDs and tick. Its wire zone number is that of its zone definition; `room_id` in the 0x31 block tells rooms apart. Several rooms share one endpoint; the TeleportHash decides which one (K12).
- **Occurrence** = `game.event_run`: one per due schedule, admin start or script start. It holds the schedule key and the exclusive group and says nothing about rooms. Its columns `room_id`, `room_unique_tag`, scores and winner stay empty for room events.
- **Room run** = `game.event_room_run` (P26): one per opened room, with number, state, scores, winner, end. A dungeon that a party opens is a room run without an occurrence.
- An event may open any number of rooms, up to `maximum_open_rooms`; ten parties open ten dungeon runs.

**D4. Life of a room.** Opened by the director; closed when the module finishes, at the run's end time, or when nobody has been inside for `empty_room_grace_s` (120, guessed). Closing first commits the end (rule 11), then sends everybody home. After `room_close_force_s` (30, guessed) whoever is still inside is disconnected, and the instance ends in any case.

**D5. Disconnect (G-P7-08, K226 (3)).**
- **War event** (team rooms, Deathmatch, race, castle war): the place is kept for 60 s, a setting. Back in time: nothing happened. Later: the place is given up, it counts as a leave, no reward (that it counts as a leave is guessed).
- **Dungeon:** a player may come back to the room until it ends (guessed).
- The character selection routes to the room only while its room run is open **and** its instance lives; otherwise to the old zone.

**D6. Who is paid at the end (K226 (3)).** Whoever is connected and inside when the room ends gets the row that matches team and placement, in the end transaction. A player whose connection broke within the last 60 s keeps the room row; back in time, the player gets the same claim by a batch of their own and goes home; not back, the row is deleted without a reward. Leaving on purpose pays nothing. After a crash in that minute the late player gets nothing (guessed).

**D7. Restart and panic.** Each module says what a stop of the server means for it:

| Kind | At the boot |
|---|---|
| room runs (dungeons, team rooms, Deathmatch, race, castle war's fight) | closed with `server_stop`, players released, nothing paid; the castle keeps its owner |
| events attached to a zone or the server whose end lies in the future: collection race, Christmas, Sevenfold, bonus event, lucky draw | **resumed**: the row stays open, the module is attached again from `event_run`, `event_state` and its own tables |
| attached, end already passed | closed; a lucky draw whose time has come is drawn first, a race pays nothing more |

A room whose instance panics gets the same as the boot, for this one room, with `instance_failed`. The boot has one owner, the director, and one order: (1) release the rows of rooms that did not end, (2) close these room runs, (3) refund the tickets of stopped rounds, (4) close or resume the occurrences, (5) look at missed schedules, (6) let players in.

**D8. What a death costs in a room** (guessed until U19):

| Room | Experience loss | Wear | Battle points of a kill | Own potions and scrolls | Revive |
|---|---|---|---|---|---|
| dungeon | as outside (4 %) | as outside | – | used up | at the room's start, as outside |
| team rooms, castle war | none | none | as in a war zone, limit 50 | used up | at the team's point |
| Deathmatch, Snowball | none | none | none | the room's own, never the bag | at a random point |
| mount race | cannot die | none | none | none allowed | – |

### The Lua table `event`

Owner of the host: the author of `ro-script`; owner of these functions: Task 6. They follow the rules of `.superpowers/sdd/ahead/lua-api.md`: registered while the file loads, requests that Rust checks and applies after the hook, no globals, no state between calls, an error drops the call's requests. Files: `scripts/lua/events/<code>.luau`; an event missing or registered twice stops the boot or the reload.

```lua
event.simple("crystal_fortress_war")

event.define("kaleb_dungeon", {
    stage = function(ev, number) ev:notice("wave", number) ev:spawn("wave_" .. number) end,
    unit_killed = function(ev, unit) if unit:is_boss() then ev:win_team(1) end end,
})
```

| Hook | When |
|---|---|
| `started(ev)` | the run begins |
| `stage(ev, number)` | a stage of `event_stage` or one set by the script begins |
| `timer(ev, name)` | a timer set with `ev:timer` is up |
| `player_entered(ev, who)`, `player_left(ev, who)` | after the fact |
| `unit_killed(ev, unit, who)` | once per death, in the apply phase |
| `object_used(ev, object, who)` | after Rust accepted the use |
| `decide(ev)` | the time is up or the score reached: who won. Missing or failed: the module's rule by data |
| `ended(ev, result)` | after the end is committed; notices only |

| Function of `ev` | Kind | Meaning |
|---|---|---|
| `ev:code()`, `ev:stage()`, `ev:time_left()` | read | seconds |
| `ev:score(team)`, `ev:players(team?)`, `ev:alive(group)` | read | team 1 or 2 |
| `ev:config(key)` | read | a number or text of the event's configuration |
| `ev:get(name)`, `ev:set(name, n)` | read, request | up to 32 whole numbers kept by Rust for this run; for a resumed event they are in `event_state.data` |
| `ev:add_score(team, n)`, `ev:set_stage(number)`, `ev:timer(name, seconds)` | request | score −1,000 to 1,000 a call; 16 timers |
| `ev:spawn(group)`, `ev:despawn(group)` | request | only groups that `event_spawn` lists for this event |
| `ev:notice(key, …)`, `ev:notice_team(team, key, …)` | request | a text of the event's text list, no free text of players |
| `ev:open_door(name)`, `ev:close_door(name)` | request | world objects of the level |
| `ev:win_team(team)`, `ev:win_player(who)`, `ev:draw()` | request | in `decide` or before: ends the run; the first one counts |

`who` and `unit` are read-only values without a name or account: `who:team()`, `who:class()`, `who:level()`, `who:nation()`; `unit:id()`, `unit:is_boss()`, `unit:group()`.
Limits as for quests (1 ms a call, 4 ms a tick), 32 requests a call (guessed). A room's scripts run in the VM of its instance; those of server-wide events (Sevenfold, castle war phases, collection race) in one VM of the director.

---

## Dependency map and waves

### Sub-projects

Each one can be shown to the user and accepted alone, after 7A.

| Sub-project | Tasks | Needs |
|---|---|---|
| 7.0 Intake | 1, 2 | Phase 6 accepted |
| 7A Event core | 3, 4a, 4b, 4c, 5–9 | 7.0 |
| 7B Dungeons | 10, 11a, 11b, 11c, 13 | 7A; 13 also Phase 4 T38c |
| 7C Team rooms | 14–18 | 7A; 14 also 19 |
| 7D Duel and anger gauge | 19, 20 | 7.0 only |
| 7E World events | 21, 22, 23a, 23b, 23c, 24 | 7A and 13; castle war also 11a, 14, 25 |
| 7F Ranking, titles and the king | 25, 26, 36 | 7, 9 |
| 7G Daily systems | 27, 28, 29, 30a, 30b | 7, 9; bingo and lucky draw also 5; lucky draw also 26 |
| 7H Collection Race Plus | 31 | 5, 6, 7 |
| Exit | 32–34 | all |

### Tasks

| Task | Depends on | Still missing after RE (blocks only the named part) | Waits for the user |
|---|---|---|---|
| 1 Intake and re-tag | – | – | – |
| 2 Client asset export | – | – | – |
| 3 Event content | 1 | – | – |
| 4a Rooms at runtime | 3 | recording: wire numbers of four event zones (7-01) | P26 (approved, K226 (4)) |
| 4b Membership, entry, return | 4a | – | – |
| 4c Release, relogin, boot, panic | 4b, 5, 7 | – | – |
| 5 Director and scheduler | 3, 4a, 7 | – | U1 |
| 6 Event module, Lua and room notices | 4b, 5, 8 | pause limits (7-02): server values; field types of the start notice (stop list) | U19 |
| 7 Rewards and claims | 1, 3 | capture: who gets a pool draw (settles a guess only) | U3, P1 |
| 8 Spawns by zone and channel | 1 | – | – |
| 9 Social calls and game state | 1 | – | – |
| 10 Dungeon entry | 4c, 5, 7 | recording: item ids of the two keys and the reset item | U2, P2 |
| 11a Dungeon frame, solo caves | 6, 7, 8, 10, 13 | – | – |
| 11b Svaland and Kaleb | 11a | – | – |
| 11c Clan and group bosses | 11a | – | – |
| 13 Scripted boss turns | 1, 8; Phase 4 T38c | the turn index (stop list) | – |
| 14 Registration and matching | 4c, 5, 7, 19 | – | U4, P20 |
| 15 Team rooms | 6, 7, 14 | zone number of Blood Valley (Task 4a) | – |
| 16 Votes | 6, 14, 15 | `playerAt` (1 row) | – |
| 17 Death match | 6, 7, 14 | – | – |
| 18 Mount race | 2, 6, 7, 14 | – (checkpoints from the level, Task 2) | – |
| 19 Duel | 1 | two bytes (stop list, 2 rows) | U5 |
| 20 Anger gauge | 1 | the skill that uses it | – |
| 21 World bosses, towers, portals | 5, 8, 13 | window boss hours: server values | – |
| 22 Sevenfold | 5, 6, 7 | – | – |
| 23a Castle war | 4c, 6, 7, 11a, 14, 23c, 25 | zone number (Task 4a) | – |
| 23b Castle share of the tax | 7, 23a | – | U17 |
| 23c Special skill area | 2 | – | – |
| 24 Bonus events | 5, 9 | – | – |
| 25 Ranking and point resets | 3, 7, 9 | the reset time's format (stop list) | U13, P11–P13, P19 |
| 26 Titles | 25 | the width of the title byte (stop list) | P14, P15 |
| 36 The king's election | 26 | reverse engineering: reply containers, whether the window uses the socket at all | U14, P21–P23 |
| 27 Daily sign-in | 3, 7, 9 | – | P3–P5 |
| 28 Spin board | 2, 7, 9 | reverse engineering: what the confirm button sends; reply containers | P6, P24 |
| 29 Bingo | 5, 7, 8, 9 | the number items (item ids) | U16, P7, P8 |
| 30a Lucky draw rounds and tickets | 5, 7, 9, 26 | – | U10 |
| 30b Lucky draw Socket.IO front | 30a | reverse engineering: join result and winners list | – |
| 31 Collection Race Plus | 2, 5, 6, 7 | – | U11 |
| 37 ROW Assistant on PvP maps | 1 | reverse engineering: what the client enforces itself | – |
| 32–34 Exit | all | – | in-game test |

### Waves (order by dependency; tasks of one wave run in parallel)

- **Wave 0:** 1, 2. The user questions go out on the first day.
- **Wave 1:** 3, 8, 9, 19, 20, 23c, 37.
- **Wave 2:** 4a, 7, 13.
- **Wave 3:** 4b, 5, 25, 27, 28.
- **Wave 4:** 4c, 6, 21, 24, 26, 29.
- **Wave 5:** 10, 14, 22, 30a, 31, 36.
- **Wave 6:** 11a, 15, 17, 18, 30b.
- **Wave 7:** 11b, 11c, 16, 23a.
- **Wave 8:** 23b.
- **Wave 9:** 32, then 33, then 34.
- **Behind evidence (no wave):** 14b, and the parts marked "frame only": Titan's Arena, the sub-event service, the native spin results, the king's bonuses, tax and treasury, party arena, mage tournament, Snowball War. Their entry is closed with a message, the client's requests are refused on purpose, logged and tested (K219 (7)); a server record without a proven sender stays open in the matrix. Nothing more is built for them before a source shows their rules.

### Working ahead (K225)

Until Phase 4 is finished a task is **written, not built**: rules in `.superpowers/sdd/ahead/BRIEF.md`. Branch `phase-7/<task>`, commits `wip(unbuilt):`, nothing goes to the test queue, no `ro-codegen`, no migration number of our own. New code lives in new files; what must be added to shared files (`Effect`, the tick, mechanics keys, generated code) is listed in the task's report. "Build and prove later" is everything else of the task, always with its tests seen failing first and then passing, its database tests and the four closing steps.

| Task | Write now | Build and prove later | Start |
|---|---|---|---|
| 1 | list of new catalog rows and struct shapes with their sources | count, tags, `ro-codegen`, matrix | now, as a list |
| 2 | the export's selection code | the export itself; Phase 4's fishing reach | **now** |
| 3 | loaders, types, configuration structs | snapshot test | **running** (`phase-7/t2-t3-content`); the calendar rewards and the 2 room run counts follow this correction |
| 4a | `world/room.rs`, `RoomKey`, `repo/{event_run,event_room_run}.rs`, table pages | changes in `world/{channels,routing,handle}.rs` | **now** |
| 4b, 4c | pure rules: order of the return, who is released | transfer, save, boot | after 4a |
| 5 | `next_occurrence`, restart table, the director's state as a pure machine | wiring, commands, notices | **now** (pure part) |
| 6 | `EventModule`, `RoomState`, registry rows and type file of the `event` table | effects, tick, host | after P5 T4's host is written |
| 7 | `DayCount`, `ClaimBatch` and its SQL, reward choice, the pool draw | rider in `ItemTxn`, save rule | **now** (without the rider) |
| 8 | loader and `attach_group` | population test | **now**, agreed with `phase-5/maps` |
| 9 | the list of request variants | dispatch | later (`receive.rs` moves) |
| 10 | `check_entry`, `EntryRule`, `GroupPool` | transactions, rows | **now** (pure part) |
| 11a–11c | run counter, waves, object checks | everything in the instance | after 6 |
| 13 | loader, `TurnBook` (which turn is due) | effects, casts through Phase 4 T38c | **now** (loader and due rule) |
| 14 | `Queue`, matching, ban rule | trade, transfer | **now** (pure part) |
| 15, 17, 18 | score rules, placement, skill bar reader, checkpoint order | rooms | **now** (skill bar reader, placement); rest after 6 |
| 16 | `Vote` | messages | **now** (pure part) |
| 19 | `DuelBook` without the stake | stake (U5), combat hook | **now** |
| 20 | `combat/anger.rs` | hooks in `death/pvp.rs`, `magic/` | **now** |
| 21, 22, 23a | state machines | actors, snapshots | after 5's pure part |
| 23b | delta rule and SQL | the market's booking (Phase 6) | **now** (rule and SQL) |
| 23c | the box test of a point | gate of the cast | after 2's export |
| 24 | limits and addition of rates | effects | later |
| 25 | `RankingBoard`, period rule | save, reset | **now** (board, period) |
| 26, 36 | title holder rules, `Election` as a pure machine | recalc, socket | **now** (`Election`) |
| 27 | rules, content file, repository | dispatch | **now** |
| 28, 30a | the draw, limits, content import | payment, socket | **now** (draw, limits) |
| 29 | card rules | loot, coupon ids | later |
| 30b | payload types of the known shapes | socket | **now** (types) |
| 31 | `Progress` | hooks of Phase 5 | **now** (pure part) |
| 37 | – | all | after its reading |

### Files that two tasks share

| File or area | Tasks | Rule |
|---|---|---|
| `catalog/udp/rpcs/mmo_player_controller_c.toml`, `mmo_player_state_c.toml`, `modular_player_character_c.toml`, `social_system_component_c.toml` | most | Task 1 fixes shapes and phases once; later tasks change only their own rows' `impl` |
| `crates/ro-game/src/world/mod.rs`, `requests.rs`, `handle.rs` | 4a–4c, 5, 10, 14, 25 | Task 4a merges first, after Phase 6's changes of `world/`; the director keeps its own message enum in `world/event/` |
| `crates/ro-game/src/item/txn.rs`, `ro-db/src/repo/item*.rs` | 7, 27–31 | Task 7 adds every `RewardClaim` variant's shape; later tasks add one arm each; Phase 6's `MarketRecord` and `ClanBankRecord` stay as they are |
| `crates/ro-game/src/effect.rs`, `instance/tick.rs` | 6, 11, 13, 19, 20, 21 | one new module per task under `instance/`; the enum gets one variant per task |
| `crates/ro-game/src/npc/spawn.rs` | 8, 11a, 21 | Task 8 first |
| `crates/ro-social/src/clan/` (Phase 6 T11) | 11c, 28, 30b, 36 | one new file per task; the router gets one line each |
| `crates/ro-db/src/repo/character.rs` (the save) | 4b, 7, 25, 17, 31 | in this order: zone and position; owed rows; period of the points; no save of the room character; race counters |
| the market's tax booking (Phase 6 T16, T17) | 23b, 26 | Task 26 first (who pays), then 23b (who receives) |
| `crates/ro-game/src/trade/` | 14, 14b, 19 | Task 19 first (duel, ready state); Task 14 adds the other trade types and the refusal while registered |
| `crates/ro-content/src/load/` , `snapshot.rs` | 3, 25–31 | one file per area; `snapshot.rs` gets one field per task |
| `content.mechanic_setting` keys (`ro-content/src/mechanic/key.rs`) | most | appended in blocks per task, sorted at Task 33 |

---

## Proposed tables and columns

All are proposals but P26 and P27, which the user approved (K226 (4)). Reason first, then the shape. Types follow the naming standard (K17); every table has `created_at`/`updated_at` only where the standard asks for it.

| # | Table or column | Columns and keys | Reason |
|---|---|---|---|
| P1 | `game.pending_reward` | `pending_reward_id` bigint identity PK; `character_id` bigint FK; `source_kind` smallint (server enum `RewardSource`); `source_id` bigint; `line_number` smallint; `item_id` integer NULL; `item_count` integer NULL; `gold`, `experience`, `loyalty` bigint NULL; `duration_hours` integer NULL; `created_at`, `delivered_at` timestamptz NULL. Check: exactly one kind per row: an item id with a count above 0, or one amount above 0. UNIQUE (`source_kind`, `source_id`, `character_id`, `line_number`); partial index on undelivered rows | a reward for a full bag or an offline winner is kept, once; experience and points are owed here until a save holds them. `loyalty` raises the season points too, in the season in which it is granted. Additive |
| P2 | `game.account_dungeon_entry` | PK (`account_id` FK, `zone_id`); `entry_count` integer CHECK >= 0; `counted_day` date NOT NULL; `updated_at` | the count is per account in the official text and per character in the client's own structure and in the table approved with K64 (`game.character_dungeon_entry`, which has no day): **question U2**. If the answer is "character", this table falls away and the old one gets `counted_day`. Otherwise the old table stays empty and unused. New table, additive |
| P3 | `content.sign_in_event` | `sign_in_event_id` integer PK; `event_name` text; `event_hash` integer UNIQUE; `starts_at`, `completes_at` timestamptz NULL; `is_enabled` boolean | the client's `SequentialRewardModule` asset has these fields; its content is not in the client |
| P4 | `content.sign_in_reward` | PK (`sign_in_event_id`, `reward_index` smallint); `item_id`, `item_count`, `duration` integer (the captured `Duration`: pieces, uses or hours by item); `unused_expiry_minutes` integer NULL (the captured `ExpirationTime`); `is_bound` boolean; `is_extra` boolean | the reward list of P3. `is_bound`: the official text says "not tradable", but all 28 captured rows have flag 0; guessed |
| P5 | `game.account_sign_in` (K250) | PK (`account_id`, `sign_in_event_id`); `next_reward_index` smallint; `last_claimed_day` date NULL; `last_claimed_at` timestamptz NULL | `PlayerSequentialRewards` (G-P7-10) |
| P6 | `content.spin_board_group`, `content.spin_board_item` | group: `group_type` smallint PK, `group_name`, `price_type` smallint (`SpinBoardPriceType`), `price` bigint, `required_empty_weight` integer, `requires_premium` boolean, `required_level` smallint NULL, `daily_spin_limit` smallint NULL, `is_enabled`. Item: PK (`group_type`, `item_number` smallint), `item_id`, `item_count`, `duration_hours` NULL, `drop_weight` integer CHECK > 0 | the `SpinBoardEvent` asset (three groups in the client) |
| P7 | `content.bingo_event`, `content.bingo_reward`, `content.bingo_number_source` | event: `bingo_event_id` PK, `starts_at`, `ends_at`, `number_max` smallint, `draw_ticket_price` bigint, `is_enabled`. Reward: PK (`bingo_event_id`, `row_number` smallint, `line_number` smallint), `item_id`, `item_count`, `duration_hours` NULL; row 0 is what the full card lets the player buy. Source: PK (`bingo_event_id`, `npc_template_id`), `chance_percent`, `farm_premium_chance_percent` smallint | the client has the window, no content; the numbers drop from the Snowman |
| P8 | `game.account_bingo_ticket`, `game.account_bingo_number` | ticket: `bingo_ticket_id` bigint PK, `account_id` FK, `bingo_event_id`, `status` smallint, `background_color` integer, `rewarded_rows` smallint, UNIQUE (`account_id`, `bingo_event_id`). Number: PK (`bingo_ticket_id`, `row_number`, `column_number`), `number` smallint, `registered_at` NULL, UNIQUE (`bingo_ticket_id`, `number`) | one card per account (official); the row bit mask is the claim |
| P9 | `content.lucky_draw`, `content.lucky_draw_cost`, `content.lucky_draw_reward` | draw: `lucky_draw_id` PK, `schedule_number` smallint NULL UNIQUE (the schedule row of event −7 that opens this draw; NULL = GM only), `ticket_cooldown_seconds` smallint, `maximum_participants`, `maximum_tickets_per_player`, `minimum_participants`, `winner_count`, `duration_minutes`, `is_enabled`. Cost: PK (`lucky_draw_id`, `line_number`), `item_id`, `item_count` bigint; gold is written as the Coin item 900000000. Reward: PK (`lucky_draw_id`, `group_number`, `line_number`), `item_id`, `item_count` | `LuckyDrawSettings`; price, prizes, limits and duration differ per draw of the day (official) |
| P10 | `game.lucky_draw_ticket` | PK (`event_run_id` FK, `character_id` FK); `ticket_count` smallint CHECK > 0; `paid_gold` bigint default 0; `paid_items` jsonb (item id and count, checked at load); `winning_group` smallint NULL; `refunded_at` timestamptz NULL | paid tickets survive a restart; a refund gives back what was paid, not today's price, once. Points as a ticket price (the official enums know them) are out of scope |
| P11 | `game.ranking_period` | PK `ranking_period_id`; `ranking_kind` smallint; `started_at`, `ends_at`, `closed_at` NULL. One open period per kind (partial UNIQUE) | next reset time in the ranking window |
| P19 | `game.character.loyalty_period_id` | bigint NULL | the period the season points belong to, so a late save cannot bring them back after a reset. Additive |
| P12 | `game.ranking_result` | PK (`ranking_period_id`, `nation`, `placement`); `character_id`; `battle_points` bigint; UNIQUE (`ranking_period_id`, `character_id`) | the holders of rank titles between two resets, and the base of the rank reward claim |
| P13 | `game.character_ranking_score` | PK `character_id`; `daily_battle_points` bigint; `daily_day` date; `kill_count`, `death_count` integer | the ranking row shows them; the character table has only total and season points |
| P14 | `content.king_title_bonus` | PK (`title_id` smallint, `line_number` smallint); `bonus_type` smallint (`EExternalBonusTypes`); `value` integer; `is_percent` boolean; `rule_key` text NULL (`free_lucky_ticket`, `no_auction_tax`), exactly one of bonus and rule; `required_class` smallint NULL and `required_gender` smallint NULL on line 1 | the bonus of a king title is not in the client; two titles are rules, five are bound to a class or gender |
| P15 | `game.king_title` | PK (`nation`, `title_id`); `character_id` UNIQUE; `assigned_at`; `assigned_by` text | who holds which title (G-P7-10) |
| P16 | `content.collection_race_scenario_profession`, `…_kill_target`, `…_consume_target`, `…_gather_target`, `…_fish_rule`, `…_reward` | all keyed by `scenario_id` and the rule number `kill_id`; kill target: `target_number`, `npc_template_id`, `is_bowl_only`, required counts for solo and party of 2 to 8; consume target: `item_id`, the same counts; gather target: `object_id`, `required_count`; fish rule: `catch_count`, `escape_count`; reward: `line_number`, `reward_type`, `rate`, `item_id`, `item_count`, `duration_hours`, `pool_number` NULL | the scenario header has no rule; the shape is the client's `CollectionRacePlusScenario` |
| P17 | `game.character_collection_race_consume_counter` | PK (`character_id`, `collection_race_run_id`, `kill_id`, `item_id`); `counter` integer | the fourth counter kind, missing beside kill, gather and fish |
| P20 | `game.character_event_ban.banned_after_run_id` | bigint NULL, FK `game.event_run` | the official ban counts events, not minutes: barred until three later **occurrences** of the event have started, however many rooms they opened. No job, no write per run. Additive |
| P21 | `game.king_election` | `king_election_id` bigint identity PK; `nation` smallint; `nomination_starts_at`, `voting_starts_at`, `counting_starts_at`, `reign_starts_at`, `reign_ends_at` timestamptz; `elected_character_id` bigint NULL FK; `closed_at` timestamptz NULL. One open election per nation (partial UNIQUE) | the cycle must survive a restart; the winner is written once |
| P22 | `game.king_candidate` | PK (`king_election_id`, `character_id`); `clan_id`, `nominated_by_character_id`; `created_at`; UNIQUE (`king_election_id`, `clan_id`) | one candidate per clan |
| P23 | `game.king_vote` | PK (`king_election_id`, `account_id`); `voter_character_id`; `candidate_character_id`, with (`king_election_id`, `candidate_character_id`) FK to P22; `created_at` | the key makes a second vote impossible. If U14 is "per character", the key is the character |
| P24 | `game.character_spin_count` | PK (`character_id`, `group_type`); `counted_day` date; `spin_count` smallint CHECK >= 0 | the daily limit of the spin board (official) |
| P25 | – | withdrawn: the clan building tables are Phase 6's (K220 (3)) |
| P26 | `game.event_room_run` | `event_room_run_id` bigint identity PK; `event_run_id` bigint NULL and `event_id` integer, together FK to `game.event_run`; `zone_id`, `room_id` integer; `difficulty` smallint NULL; `opened_by` text (`match`, `player`, `admin`); `state` smallint; `started_at`, `ends_at`, `ended_at` timestamptz NULL; `end_reason` text NULL; `winner` smallint NULL; `team_a_score`, `team_b_score` integer NULL; check as in `event_run` | **approved (K226 (4)).** One row per opened room. A room opened by a player has no occurrence, so the trigger check of `event_run` stays as it is |
| P27 | `game.character_event_room` | `event_run_id` replaced by `event_room_run_id` bigint NOT NULL FK to P26; new `arrived_at` timestamptz NULL | **approved (K226 (4)).** Replaces a column of an empty table. `arrived_at` is written once, when the character first joins the room's instance. `pvp_gold` stays 0: no gold goes into a room before Task 14b |
| P28 | `game.character_event_reward` | `event_run_id` becomes NULL-able; new `event_room_run_id` bigint NULL FK; exactly one of the two; PK replaced by two partial UNIQUE indexes (`character_id` with each) | follows from the split of K226 (4), but the question to the user did not name this table: **to be confirmed**. Not additive, empty table. A room pays by its room run, a collection race or Sevenfold by its occurrence |

P18 `game.event_stake` (Task 14b, closed), the row for a stake that left the bag:

| Column | Shape |
|---|---|
| `event_stake_id` | bigint identity PK |
| `event_run_id`, `character_id` | bigint FK, bigint FK |
| `gold` | bigint NULL, CHECK > 0 |
| `item_serial` | bigint NULL, UNIQUE |
| `created_at` | timestamptz |

Check: exactly one of `gold` and `item_serial`. UNIQUE (`event_run_id`, `character_id`) where `gold` is set. Reason: the leaders change instance when they enter the room, so a lock in the bag cannot hold the stake, and one that exists only in memory is lost in a crash.
**Not purely additive, asked separately (U15):** staked items keep their serial and lie in a new server-only container 102 EventStake of `game.inventory_slot` (slots 0–255), so its slot check is replaced once more after Phase 6's containers 100 and 101. The character load already skips containers of 100 and above.
**Until then** party and clan stakes are refused with a message; P18, container 102 and a serial in `pending_reward` are not built, and the gap is registered.

`game.clan_building` is Phase 6's proposal; Phase 6 T12b creates it. The duel, anger gauge, votes and queues need no table: they stay in memory (K171); a duel's stake never leaves the bags before its commit.

`game.economy_log` gets the server reasons `CastleTaxWithdrawn` and `DungeonKey` in the server range (the stake reasons come with Task 14b); no column changes. Phase 6 changes this table too, so the controller orders the two.

P1 blocks Wave 2; P2–P8, P11–P15, P19–P24 the merge of the task that names them, not its writing. The others are asked with their sub-project. Approved are P26 and P27 only; P28 is needed with them and is asked with the first batch.

---

## Tasks

Every task ends with the same four steps, not repeated below:
- [ ] Set `impl = "implemented"` and add `// covers: <record id>` for each of the task's rows; `ro-codegen generate` and `check` clean.
- [ ] Register every guessed value with its source (R-PROTO-10); update the gap rows the task closes.
- [ ] Submit `-Scope affected` (plus `heavy` for a migration, mapping or import) to the test queue; fix until green.
- [ ] Commit in the worktree, ask for review, merge through the controller, `graphify update .`.

### 7.0 Intake

### Task 1: Intake of Phase 6 and the catalog of this phase (K215)

**Files:** modify `catalog/udp/rpcs/*.toml`, `catalog/implementation-matrix.toml`, `docs/protocol/implementation-matrix.md` (generated), this plan. Create `docs/phase-7/gap-list.md`.

**Produces:** the final row list of the phase; resolved shapes for the array and enum parameters; the list of carried tasks.

**Rows:** none. `Client_AtanPlayerNotify` belongs to Phase 6 T10 (the official body proves that it is the answer to a clan invitation); this task only checks that it is implemented and tested.

- [ ] Read the Phase 6 gate report, its closing scan and the matrix. Enter every carried row, gap and deferred test into this plan as a step of the task that owns it, or as a new task.
- [ ] Count the rows by script against the catalog. The count of 2026-12-22, made before the Phase 4 branches merged, is **135** (see Coverage). A difference is explained row by row, not adjusted.
- [ ] Check the tags, and set the ones that are wrong: the 10 Collection Race rows (re-tagged by Phase 5 T1) and the 7 ranking rows in phase 7; the 3 `NPC_C` copies of this phase and the 7 `NPC_C` Collection Race copies in phase 8 (K207 (1)); the three trade-ready rows, `ClientExternalBonusInfo` and `Client_UpdateClientTicketCount` in phase 7; `Client_AtanPlayerNotify` in phase 6. Test: `ro-codegen validate`.
- [ ] Replace the "unresolved array" parameters by the struct shapes of the SDK dump: `ClientEventsStatus`, `LeaderBoard`, `BeaconRegisterEventUser`, `USER_RANKING`, `PlayersRankTablo`, `SpinBoardSpinGroupInfo`, `LuckyDrawSettings`, `LuckyDrawRollResult`, `BingoEventTicketGenerateResultInfo`, `PlayerSequentialRewards`, `CollectionRacePlusKillProgress`, `CollectionRacePlusClientStatus`. The two level streaming structs are Phase 5 T5c's. Each shape names its SDK source. A round trip test per struct.
- [ ] Verify the table "What Phases 5 and 6 deliver" in the code; a missing item becomes a task of Wave 1.
- [ ] Take the clan socket events that Phase 6 T2 sent here (`guild-boss`, `lucky`, `lucky-message`, `spin-message`, the king events) and check that their catalog rows carry phase 7. Add what RE 7-22 and 7-29 found and the catalog lacks: `spin` (client) with `spin-message`, and `kingdom` (client) with `king-message` and `kingdom-system`. Keys the peer read are `verified`; reply containers are `guessed`. Rows for `guild-boss` and `guild-boss-control` too. New rows are added to the counts of Tasks 11c, 28, 30b and 36 **before Wave 1 ends**: until then the matrix says nothing about these tasks.
- [ ] **`clan-tickets` is not a lucky draw event:** it carries the support tickets of the game (RE 7-26: open, detail, reply). Its row leaves this phase and goes to Phase 8 Task 21 (confirmed).
- [ ] `rpc:NPC_C.MultiCastAlanEmiter` and `MultiCastAlanNiagra` are tagged phase 8. If Phase 4 T38c used them for monster area skills, they were re-tagged there; check, do not move them here.
- [ ] Copy the open gap rows of this phase into `docs/phase-7/gap-list.md` (the list at the end of this plan).
- [ ] Check that each file named in "Public values" is there and has its source column. A missing one is reported to the controller; its task keeps its tests and leaves the content empty.

### Task 2: Client assets of the event systems

**Files:** modify `tools/ro-uexport` (the `assets` selection), `docs/tools/ro-uexport.md`. Output: a new versioned data file under `data/builds/2026-12-04/data/assets/`.

- [ ] Export the three `SpinBoardEvent` assets (`FirstSpinGroup`, `SecondSpinGroup`, `ThirdSpinGroup`), the `CollectionRaceAsset` `Dorion_Kill_Basic`, `DT_CollectionRaceInfo`, `DT_KingTitleIconsLunaskar` and `…Protean`. They are in the client pak; the current export does not select them.
- [ ] Export `BP_SpecialSkillArea_C_1` of `L_CastleDefenceWar` with its spline points and transforms, and the bounds of the static mesh `FishAreaSplineBox` (G-P3-34). The same bounds give the size of a fishing area (G-P4-110): replace the guessed 10 m reach of the Phase 4 fishing code and keep its tests. Test `fishing_reach_follows_the_exported_mesh`.
- [ ] Export the trigger actors (checkpoints, start, finish) of `L_MountRace`; RE 7-13 places them in the level files, not in the data tables. Test: `export_reads_the_race_checkpoints`, with a vacuum guard.
- [ ] Search the pak for any `SequentialRewardModule` or bingo asset. The file list of 2026-12-22 shows only widgets, so an empty result is expected and recorded.
- [ ] Tests: `export_selects_spin_board_groups` (exactly 3), `export_reads_collection_race_asset`, `export_reads_skill_area_spline`; the report pins the new file's hash.

### 7A Event core

### Task 3: Event content

**Files:** create `crates/ro-content/src/event/{mod,definition,schedule,reward,dungeon,config}.rs`, `crates/ro-content/src/load/event.rs`; modify `snapshot.rs`, `load.rs`.

**Produces:**
- `EventTable::definition(EventId) -> Option<&EventDefinition>`, `EventTable::schedules() -> &[EventSchedule]`
- `EventDefinition { id: EventId, module: EventModuleKind, room_type: Option<EevtRoomType>, zone: Option<ZoneId>, level_path, run_mode: RunMode, duration, winning_score: Option<i32>, exclusive_group, priority, config: EventConfig }`
- `EventModuleKind`, an enum with one variant per seeded module name; `EventConfig`, one typed struct per variant, parsed from the JSON
- `DungeonTable::dungeon(ZoneId)`, `Dungeon { max_players: per EDungeonType, difficulties: Vec<DungeonDifficulty { index, level_range: Option<(u8, u8)>, exp_percent: u32, gold_percent: u32 }> }`
- `RewardTable::for_result(EventId, ResultKey) -> Vec<RewardLine>`
- `CalendarRewardTable::for_event(EventId, CalendarList::{Winner, Loser, Draw}) -> Vec<CalendarReward { item, count, ranks, chance_basis_points }>` from `event_calendar_reward` and its server setting (K67, K69)

- [ ] An unknown module, a bad JSON config, a schedule without a definition, or a reward for an unknown item stops the boot with the row named. Tests: `unknown_module_refuses_boot`, `bad_config_refuses_boot`, `reward_with_unknown_item_refuses_boot`.
- [ ] "NOT ACTIVE" loads as `level_range: None`. The bonus texts parse by `(\d+)% (XP|Gold) Bonus`; an unread text refuses the boot. The level cap stays 85 (K139). Test: `kaleb_has_two_active_difficulties`.
- [ ] `Droprate` of a pool reward: weight or percent stays open (G-P7-03; RE 7-04 found no proof for either). Load it as stored; Task 7 gives it a meaning.
- [ ] The reader of the local values file (section "Public values", K220 (4)): off without `RO_LOCAL_VALUES_DIR`, its rows `guessed`. Tests: `without_the_folder_nothing_changes`, `a_local_value_is_marked_guessed`, `no_tracked_data_file_names_a_guide_source`.
- [ ] Calendar rewards: a row without a setting counts as always and for everybody; a chance outside 1 to 10000 refuses the boot. Tests: `calendar_reward_without_a_setting_is_certain`, `bad_chance_refuses_boot`.
- [ ] A test on the real build snapshot (`heavy`): 23 definitions, 28 schedules, 51 calendar rewards, 9 dungeons, 38 difficulties, each loop with a vacuum guard.

### Task 4a: Rooms at runtime

**Files:** create `crates/ro-game/src/world/room.rs`, `crates/ro-game/src/world/event/mod.rs`, `crates/ro-db/src/repo/{event_run,event_room_run}.rs`; modify `world/{channels,routing,handle}.rs`, `ro-server/src/{boot,network}.rs`. Migration: P26 to P28 with their table pages.

**Produces:**
- `InstanceKind::{Channel(ChannelKey), Room(RoomKey)}`, `RoomKey { zone: ZoneId, room: RoomId }`; `Registry` holds both
- `WorldHandle::open_room(RoomOpen) -> Result<RoomKey, RoomRefusal>`, `WorldHandle::close_room(RoomKey)`
- `EventRunRepo::{open, close}`, `EventRoomRunRepo::{open, close, open_ones}`

- [ ] `open_room` starts an instance at runtime behind the endpoint that serves the zone. The endpoint rows for event zones are operator data, added with the existing game-server command; the boot names an enabled event whose zone has no endpoint and leaves that event off. No address is written in code or in a document.
- [ ] Two rooms on one endpoint: the TeleportHash decides. Tests: `two_rooms_share_one_endpoint`, `hash_of_room_a_never_enters_room_b`.
- [ ] One occurrence opens several rooms, a player's dungeon opens one without an occurrence (D3). Tests against the database: `second_room_of_one_occurrence_opens`, `ten_parties_open_ten_dungeon_runs`, `two_team_events_may_overlap`.
- [ ] Limits: `maximum_open_rooms` (100, guessed) and `empty_room_grace_s` (120, guessed). Refusal is answered to the player, never a hang. Tests: `room_limit_refuses_entry`, `empty_room_closes_after_grace`.
- [ ] Wire zone numbers (RE 7-01, G-P7-05). One number serves many rooms. **Dragon's Lair is 15500**, proven by the client's dungeon table; its provisional −5 is replaced. Blood Valley, Mage Tournament, Dark Valley War and Castle Defence War (−1 to −4) have only numbers copied from other zones in the client; a live read of an idle client does not hold them either. They come from entering the event on the official server (the recording, K220 (2)). Until then these four stay closed; everything else of their tasks is built and tested under the provisional id. The renumber is a data migration with the foreign keys. It is not additive and is asked separately. Test: `a_zone_without_a_wire_number_does_not_open`.

### Task 4b: Membership, entry and return

**Files:** create `crates/ro-db/src/repo/event_room.rs`; modify `world/{transfer,join,select}.rs`, `player/load.rs`, `persist/`.

**Produces:**
- `TransferKind::RoomEntry { room_run: EventRoomRunId, team: u8 }` and `TransferKind::RoomReturn`
- `EventRoomRepo::{enter(EnterBatch), arrived, leave}`; `EnterBatch` carries the members and an optional `EntryCharge` (data: count or key; Task 10 fills it)
- `Player::room: Option<RoomMembership { room_run, room, event, room_type, team, old_zone, old_position }>`; the 0x31 block writes it (−1, −1 outside a room)

- [ ] Entry: the room row (and the charge) is committed, then the transfer is issued. `enter` first removes a row whose room run has ended. When the character joins the instance for the first time, `arrived_at` is written once. The final save of the old instance keeps the old zone and position. Tests: `save_in_a_room_keeps_the_old_zone`, `periodic_save_in_a_room_keeps_the_old_position`, `arrival_is_written_once`, `offline_member_can_enter_again_after_the_run`.
- [ ] Leave: its own persist job in the character's queue, **not** a part of the save, because a save can be merged or dropped. Test: `dropped_final_save_still_releases_the_row`.
- [ ] Return, in this order: the old channel, another channel of the zone, the nation's start zone, at last a disconnect with the row released. A dead player is revived with the health of a town revive. Room buffs, team, room skills and a room character are taken off for every kind of room. Tests: `return_lands_at_the_old_position`, `return_when_the_old_zone_is_full`, `dead_player_returns_alive`, `room_effects_end_with_the_room`.
- [ ] Closing (D4): the end is committed first; after `room_close_force_s` the rest is disconnected and the instance ends. Test: `room_closes_when_a_player_never_leaves`.

### Task 4c: Release, relogin, boot and panic

**Files:** modify `world/{select,lifecycle}.rs`, `world/event/`, `ro-server/src/boot.rs`.

**Consumes:** `EventDirector` (Task 5), `ClaimBatch` (Task 7).

- [ ] Release: when the slot reservation of an entry expires and `arrived_at` is NULL, one transaction deletes the row and gives the charge back through the data of `EntryCharge`. **With `arrived_at` nothing is given back**: an expired reservation of a player on the way back only frees the seat, the row stays. Tests: `unused_entry_is_released_with_its_charge`, `release_twice_returns_one_charge`, `expired_reentry_returns_nothing`.
- [ ] Disconnect by D5: 60 s in a war event, until the end in a dungeon. Selection: into the room only while the run is open and its instance lives. Tests: `back_within_sixty_seconds_keeps_the_place`, `later_than_sixty_seconds_is_a_leave`, `relogin_returns_to_the_living_dungeon`.
- [ ] Boot: the order of D7, one function, one owner. The same rule for the charge: only without `arrived_at` (K226 (4)). Tests: `boot_releases_characters_of_closed_rooms`, `boot_returns_only_charges_of_players_who_never_arrived`.
- [ ] Panic: `InstanceClosed { panicked }` of a room makes the director do the boot's steps for this one room with `instance_failed`. Tests: `panicked_room_releases_its_players`, `relogin_after_a_room_panic_lands_in_the_old_zone`.

### Task 5: The event director and the scheduler

**Files:** create `crates/ro-game/src/world/event/{director,schedule,registry,command,status,restart}.rs`; modify `docs/data/event-spawn-model.md` (boot rule), `docs/data/tables/event_run.md` decision 2, `ro-server/src/{boot,wiring,shutdown,admin_commands}.rs`, `ro-game/src/gm/`.

**Produces:**
- `EventDirectorHandle` with `start_run(EventId, RunTrigger)`, `stop_run(EventRunId, StopReason)`, `status_map() -> Vec<EventStatus>`, `subscribe(ChannelKey)`
- `next_occurrence(&EventSchedule, now: DateTime<Utc>, zone: FixedOffset) -> Option<DateTime<Utc>>` (pure)
- `RunEvent::{RegistrationOpened, Started, Ended}` broadcast to the instances
- `RestartRule::{Close, Resume}` per module; `RoomFinished { room_run, result, lines: Vec<PaidLine> }` from a room; `EventRoomRunRepo::finish(FinishBatch)`

**Rows (3):** `rpc:MMOPlayerState_C.ServerGetEventStatusMap`, `rpc:MMOPlayerState_C.ClientRecvEventStatusMap`, `tcp:0x37:event_notify`.

- [ ] `next_occurrence` for daily, weekly, once, interval and window schedules, in UTC+3. Tests with a fixed clock: `calendar_hour_is_turkish_time`, `event_day_one_is_monday` (proven by the official calendar), `midnight_event_belongs_to_the_next_day`, `interval_of_two_weeks_keeps_its_anchor`.
- [ ] Seed the castle war's second schedule row: `interval`, 20160 minutes, `valid_from` = the seeded 2026-01-03 21:30 Turkish time (which of the two weeks is guessed), disabled until Task 23a is accepted. The `once` row stays disabled.
- [ ] Compare the 21 calendar rows with the public event table and print the differences in the import report; the client's hours are kept. Test: `calendar_differs_from_the_official_page_in_two_rows_only`.
- [ ] A due schedule starts exactly one run: the unique occurrence of `game.event_run` is the guard. Tests: `same_event_and_scope_never_runs_twice`, `missed_start_follows_its_rule`, `restart_does_not_repeat_an_occurrence`, `exclusive_group_refuses_the_second_run`. Rooms are no occurrences and never collide here.
- [ ] **Restart (D7):** the table is code, one value per module. Resumed runs keep their row, so the occurrence key is not touched. Orderly shutdown follows the same table before the final saves drain. This corrects the note "every open run is closed at boot" in the event model and in `event_run.md`. Tests: `boot_closes_room_runs`, `attached_run_survives_a_restart`, `collection_race_counters_match_after_a_restart`, `santa_stands_after_a_restart`, `attached_run_past_its_end_is_closed`, `shutdown_returns_everyone_first`.
- [ ] **The end of a room (rule 11, D6):** the room sends `RoomFinished` with result and drawn lines; the director writes `finish` in one transaction and answers; only then the room shows the result and sends home. Members in their 60 s keep the row. An unknown outcome is read back by the run's `ended_at` before anything else happens; it is never sent again blindly. Tests against the database: `crash_after_the_finish_pays_once_at_login`, `crash_before_the_finish_pays_nothing`, `finish_twice_pays_once`, `late_return_is_paid_once`, `leaver_gets_nothing`.
- [ ] Notices: `event_notify` when the registration opens and at the configured leads; the status map answers from memory with `EventId`, name and seconds left, also right after entering the world. Tests: `event_notify_golden_shape`, `status_map_lists_running_events_only`.
- [ ] The provisional negative event ids are never sent as such: the wire id is `event_definition`'s official id when known. Until then the row's positive counterpart (`-id`) is used, guessed (G-P7-01). Test: `wire_event_id_is_positive`.
- [ ] Operator commands: `event list`, `event start <id>`, `event stop <run>`, `event time <run> <minutes>`, `event score <run> <a> <b>`, `event entry-back <character> <dungeon>`; in-game GM forms only for a GM. Every command is logged with its user.

### Task 6: The event module, its Lua and the notices of a room

**Files:** create `crates/ro-game/src/event/{mod,state,module,rules,notice,seasonal}.rs`, `crates/ro-game/src/instance/event.rs`; modify `effect.rs`, `instance/{mod,tick,death}.rs`, `crates/ro-script/src/api/event.rs`; create `scripts/lua/events/*.luau`, one per event of the catalog.

**Produces:**
- `trait EventModule { fn on_attach; fn on_detach; fn on_tick; fn on_player_enter; fn on_player_leave; fn on_unit_killed; fn on_item_used; fn can_attack(&self, a, b) -> Option<bool>; }`; every hook reads and returns `Vec<Effect>`. One implementation per kind, driven by the tables; it is what `event.simple` runs
- `trait EventScripts { fn handles(&self, EventCode, EventHook) -> bool; fn call(&mut self, EventHook, EventCode, &EventView) -> Result<Vec<EventRequest>, EventScriptError>; }`, the same pattern as Phase 5's `QuestScripts`; `EventRequest` is the closed list of requests of the `event` table and has no variant that pays
- `RoomState` with the values of `EEVTRoomStatement` (0–10) and one table of allowed transitions
- `RuleOverrides`, resolved as zone default, then active modules by priority
- `Effect::Event(EventEffect::{Score, State, Notice, Finish})`

**Rows (9):** `rpc:MMOPlayerState_C.ClientEventStartNotify`, `rpc:MMOPlayerController_C.ClientGameEnded`, `rpc:MMOPlayerController_C.ClinetGameEventEnter`, `rpc:MMOPlayerState_C.ClinetEventPause`, `rpc:MMOPlayerState_C.ClinetEventResumeWaitStatus`, `rpc:MMOPlayerState_C.Player_PauseScore`, `rpc:MMOPlayerState_C.OnClientScoreUpdate`, `rpc:MMOPlayerState_C.TeamNotifierWithWidget`, `tcp:0x37:event_score_update`.

- [ ] State machine: WaitingEvent → WaitingTeleport → WaitingStart → Started → WaitingPrepare → Running → Finished → WatitingKickOut → Completed, with Paused and WaitingUnpause from Running. Tests: `every_transition_outside_the_table_is_refused`, `run_ends_at_its_time`, `run_ends_at_the_winning_score`.
- [ ] What a death costs: `RuleOverrides { experience_loss, wear, kill_battle_points, consumables, revive }`, one row per room type from D8, all settings. Tests: one per cell that differs from outside, among them `team_room_death_takes_no_experience`, `team_room_wears_nothing`.
- [ ] Two modules on one instance run independently (K15). Tests: `two_modules_keep_their_own_state`, `higher_priority_override_wins`.
- [ ] A kill is one event consumed in the apply phase; the score changes once per death, also when two hits land in one tick. Test: `one_death_scores_once`.
- [ ] A finished run ignores later scores (latch). Test: `score_after_finish_is_ignored`.
- [ ] Notices: start (duration, both scores, maximum, room type, team names, monster total, own team, difficulty), score to both transports, end with the winner. Late joiners and returning players get the current state. Test: `returning_player_gets_the_running_state`.
- [ ] Pause (RE 7-02): the client sends `Player_PauseScore` from the pause button; the server answers everybody with `ClinetEventPause(paused, player name)` and counts down with `ClinetEventResumeWaitStatus(seconds)` before going on. All three are built on Paused and WaitingUnpause. Who may pause, how often and how long is server data: `event_definition.pause_minutes`, empty = pausing is refused with a message (start value for every event). Tests: `pause_is_refused_without_a_limit`, `pause_ends_at_its_limit`, `resume_counts_down`.
- [ ] `ClinetGameEventEnter` (client to server, no parameters) comes once at the entry into a zone and asks for the event state. In a room the answer is the current `ClientEventStartNotify`; elsewhere nothing is sent (guessed). Test: `entry_question_gets_the_running_state`.
- [ ] Values of the notices (RE 7-03): room type by `EEVTRoomType`, difficulty by `EDungeonDifficulty` (the types of these two parameters are on the stop list), own team 0 none, 1 A, 2 B (1 proven, 0 and 2 inferred). `TeamNotifierWithWidget.MsgType` is a free style text, no enum; which texts the widget knows is checked in the game.
- [ ] New Year (**corrected 2026-12-22 by patch 17.0.0**, [data page](../../data/new-year-event.md)): event −24 `christmas` puts NPC 62019 "Ayaz Ata" into Dorion's town while it runs (official 17 December to 11 January; the spot is guessed). He gives **ten** quests of our build (registrations 657 to 666, disabled in it: the import of the new build switches them on), one of them now for the sleigh; the two quests of 62021 stand in Sevenfold and are others. Seeded without a schedule (content 0542): the operator starts and stops it; it goes on after a restart (D7). A Snowman is hurt by the basic attack alone (`basic_attack_only`). Open: the nine Snowman areas and the Chestmunch groups (new client files, recording). Tests: `santa_stands_only_during_the_event`, `only_a_basic_attack_hurts_a_monster_of_the_season`, `new_year_waits_for_the_operator`, `christmas_quests_can_be_finished`.
- [ ] **Lua (D2):** register every event of the catalog, all with `event.simple` but those that need more; the hooks and functions of the `event` table, each one row of the script registry. A script error drops that call's requests and leaves the run alive; an error in `decide` falls back to the rule by data. Tests: `every_event_is_registered_once`, `simple_event_never_enters_the_vm`, `script_error_keeps_the_run_alive`, `failed_decide_uses_the_data_rule`, `script_cannot_spawn_a_foreign_group`, `first_winner_counts`, `run_values_survive_a_restart_of_an_attached_event`, `no_event_request_pays_anything` (over the enum's variants).

### Task 7: Rewards, claims and the pending store

**Files:** create `crates/ro-game/src/event/reward.rs`, `crates/ro-game/src/item/claim.rs`, `crates/ro-game/src/day_count.rs`, `crates/ro-db/src/repo/{event_reward,pending_reward}.rs`; modify `item/{txn,reason,planner}.rs`, `ro-db/src/repo/{item_pg,memory}.rs`. Migration: P1.

**Produces:**
- `enum RewardClaim { Room { room_run, team, placement, group }, Occurrence { … }, Pending { id }, SignIn { … }, BingoRow { … }, LuckyTicket { … }, CollectionRace { … }, RankPeriod { … }, CastleTax { zone, amount } }` and `ItemTxn::with_claim(RewardClaim)`
- `ClaimBatch { claims: Vec<(CharacterId, RewardClaim, Vec<RewardLine>)> }`, written by `PendingRewardRepo::insert_with_claims` inside the caller's transaction (end of a room, draw, rank period, refund)
- `DayCount { day, count }::on(today) -> u32`: starts again only when `today` is **later** than the stored day; used by Tasks 10, 25, 27 and 28
- `trait TicketRule { fn free_tickets(CharacterId) -> u8 }`, implemented by Task 26, used by Task 30a
- `PointChange { loyalty: i64, loyalty_monthly: i64, exp: i64 }` as a rider of `ItemTxn`, for **prices** only: consumed from Phase 6 Task 12 (first user: donated national points), with the optional point part of `CharacterSnapshot`; this task only adds what a spin needs
- `CharacterSnapshot` with an optional point part (`None` leaves level, experience and points as the database holds them) and the list of owed rows it settles
- `grant(run: &FinishedRun, player: &Player, table: &RewardTable, rng) -> GrantPlan`
- `PendingRewardRepo::{list, insert_with_claims, deliver, settle_points}`; `InstanceInput::RewardParked`

**Rows (3):** `rpc:MMOPlayerState_C.ClientGiftsWidget`, `rpc:MMOPlayerState_C.GiftWidget`, `rpc:ModularPlayerCharacter_C.Client_GiveResultEventCompeteMatchReward`.

- [ ] Claim and lines in one transaction, by rider or batch; the reason is `EGiveItemType::EventReward`. Result reward and pool reward of one player are one claim, planned after the draw. Tests against the database: `second_claim_of_a_run_changes_nothing`, `two_sessions_claim_once`, `refused_commit_leaves_no_claim`, `rider_and_batch_on_one_key_pay_once`.
  - **Note (Phase 9, P9-485, controller ruling under K383):** the rider path (`reward::delivery::plan_claim`, `RewardWrite::Claim`) never had a caller: no flow lets a player take or buy an event reward, every event reward is the server's own write and is delivered from the pending store. It was removed with `rider_and_batch_on_one_key_pay_once` and `refused_commit_leaves_no_claim`; `two_sessions_claim_once` now races the server's own writes.
- [ ] **Which table pays (K67, K69):** an event with rows in `event_completion_reward` (dungeons, Crystal Fortress, Blood Valley, Inferno Temple, Deathmatch, Snowball, Mount Race) pays from it; a calendar event without such rows (Sevenfold) from `event_calendar_reward` with rank range and chance; the lucky draw from its own table. Never two tables for one event. A chance is drawn once, before the claim. Tests: `sevenfold_pays_from_the_calendar_list`, `chance_in_basis_points_is_drawn_once`, `no_event_pays_from_two_tables` (over the catalog, vacuum guard).
- [ ] `DayCount`. Tests: `a_clock_step_back_opens_nothing`, `a_changed_reset_minute_opens_nothing_twice`.
- [ ] Unknown outcome: the player is disconnected, the next entry shows the state of the database, never items without a claim. Test: `unknown_commit_outcome_never_duplicates`.
- [ ] The rider: price and item in one transaction, relative and conditional (`loyalty >= price`). The save rule of rule 4. Tests: `price_in_points_is_taken_with_the_item`, `points_below_the_price_are_refused`, `a_final_save_after_an_unknown_spin_writes_no_points` (once with the commit present, once absent), `a_periodic_save_during_a_pending_price_leaves_the_points_out`.
- [ ] Owed experience and points (rule 5). Tests: `an_unknown_outcome_gives_the_experience_at_the_next_login`, `a_crash_before_the_save_gives_the_points_once`, `a_repeated_save_settles_a_row_once`, `a_save_without_points_settles_nothing`, `an_owed_point_counts_for_the_season_of_its_grant`. The quest turn-in keeps its own two columns and is not changed.
- [ ] The paid chance at the anvil (G-P4-61): experience and battle points are accepted as a price through the rider; a price in experience never lowers the level. Test: `paid_chance_takes_points_with_the_attempt`.
- [ ] A full bag or too much weight: all lines go to `pending_reward` with the claim (U3); delivery when the instance is told, at the next entry to a normal zone and after each freed slot, at most one attempt a minute. The player gets a system message when a reward waits and at login (there is no mail). The life of an item with an expiry starts at the delivery. Tests: `full_bag_reward_waits`, `pending_reward_is_delivered_once`, `offline_winner_gets_it_at_login` (draws and rank rewards; a war event needs presence, D6), `online_player_gets_a_parked_reward_without_a_zone_change`.
- [ ] Rank ranges, level and gear score groups select result rows; those are given, not drawn. Test: `placement_selects_its_range`.
- [ ] Pool rewards (G-P7-03): the count of 3 belongs to the **room** (RE 7-04, corrected), as the official "0–3 players per room" says. After the end the room makes three draws: each takes one line, weighted by `Droprate`, and one participant at random; a participant hit twice is paid once. Weights, choice of the player and the double hit are guessed. One function, one place. Tests: `room_makes_three_draws`, `at_most_three_players_get_a_pool_reward`, `a_player_hit_twice_is_paid_once`, `pool_draw_uses_the_injected_rng`.
- [ ] Blood Valley's winner gift is 2 in the room and 1 in the calendar (G-P7-03). For room events the `event_completion_reward` row is what the server grants (K69), so 2.
- [ ] The gift windows show exactly what was granted, after the commit. Test: `gift_window_follows_the_commit`.

### Task 8: Spawns by zone, level and channel (G-P3-40)

**Files:** modify `crates/ro-content/src/spawn.rs`, `load/spawn.rs`, `crates/ro-game/src/npc/spawn.rs`, `instance/npcs.rs`.

**Produces:** `SpawnTable::for_instance(zone: ZoneId, level_path: &str, channel: ChannelNo) -> impl Iterator<Item = &SpawnPointDef>`; `SpawnManager::attach_group(SpawnGroupId, owner: SpawnOwner)` and `detach_owner(SpawnOwner)`.

- [ ] Load `zone_spawn_group` and both `channel_number` columns; NULL means every channel. Tests: `channel_two_does_not_spawn_a_channel_one_group`, `null_channel_spawns_everywhere`, `disabled_group_spawns_nothing`.
- [ ] The Dorion, Lunaskar and Protean populations stay byte for byte the same set as before. Test: `served_zones_keep_their_population` (compares id sets, with a vacuum guard).
- [ ] A group can be attached and removed at runtime; removal despawns its monsters without loot. Test: `detach_removes_only_its_own_monsters`. Spawner-created NPCs take ids 1024–4095, placed NPCs 257–1023, players from 4096 (K148). A group that would exceed its range is refused as a whole. Test `a_group_beyond_the_actor_range_is_not_attached`.

### Task 9: Calls on the social component, and the social game state (G-P8-11 (d), (e))

**Files:** modify `crates/ro-game/src/zone/udp_join/{receive,calls}.rs`, `instance/view.rs`, the game state writer; `catalog/udp/classes/`.

**Known:** the component is already opened and server calls on it work (system messages, premium, GM replies). Nothing is built for that. Its only replicated game property is `IsAway` (RE 7-05).

**Produces:** the dispatch of the client's calls on the component to `SocialRequest`, one variant per row, used by Tasks 24, 25, 27–30.

- [ ] Extend `on_sub_object` from the GM panel's calls to a typed dispatch; correct the comment there that calls the component one the server does not replicate. If Phase 5 or 6 already did it, only the new variants are added. Tests: `sign_in_call_reaches_the_instance`, `unknown_component_call_is_refused_and_logged`, `malformed_component_call_is_a_violation`.
- [ ] `SocialGameState_C`: the handles are known (RE 7-05): 26 and 27 owner clan and alliance of the Hearth, 28 to 31 king and king's tax per nation, 32 to 63 the 16 title holders per nation, 64 to 71 the castle war options (tax bounds, owner, balance, one rate per nation), 73 the channel list. Setters for Tasks 23a, 23b, 26 and 36; until then they stay at their defaults. The unit of the king's tax is guessed (percent). Test: `castle_owner_reaches_every_connection`.

### 7B Dungeons

### Task 10: Dungeon entry, limits and the group pool

**Files:** create `crates/ro-game/src/event/dungeon/{mod,entry,pool}.rs`, `crates/ro-db/src/repo/dungeon_entry.rs`; modify `world/event/director.rs`. Migration: P2.

**Consumes:** `Instance::party_of`, `Instance::clan_of`, `game_day(now, dungeon_reset_minute_utc)`.

**Produces:** `check_entry(&Dungeon, DifficultyIndex, &EntryFacts) -> Result<(), DungeonRefusal>`; `EntryCount { count, day }::on(day)` per account; `EntryRule::{Daily(u8), Key(ItemId)}` per dungeon; `GroupPool`.

**Rows (7):** `rpc:ModularPlayerCharacter_C.ServerGetDungoenRemainingEntrance`, `…ClientGetDungoenRemainingEntrance`, `…Server_RegisterIntoDungeonMap`, `…ServerGroupDungeonPoolReg`, `…ServerResetGroupDungeon`, `…Server_Dungeon_Reset_Item`, `rpc:MMOPlayerState_C.ClientGroupDungeonPoolNotify`.

- [ ] Entry rules, imported from the public dungeon table; back at **12:00 Turkish time** (K226 (1)); per account or character: U2, the recommendation is written here:

  | Dungeon | Rule | Source |
  |---|---|---|
  | Land of Despair 15000 | closed: no map in the client (Task 11a). Its official 2 a day are only noted | official (PN 2.0.0) |
  | Darkness Cavern 17000 | 1 a day; time inside: local file | official (PN 4.3.0) |
  | Svaland 8500 | local file | guide |
  | Dragon's Lair 15500, Kaleb's Dungeon 9000 | 1 a day, a group of 8 to start; Dragon's Lair time inside: local file | official (PN 2.0.0; Kaleb once in 24 hours, PN 7.0.0) |
  | Clan Boss 8000 | 1 a day, at least 8 people, 30 min | official |
  | Arachne's Den 16500, Abandoner's Cave 17500 | no limit, one key per entry | official (PN 11.0.0) |
  | Titan's Arena 2500 | closed, event only | official |

  **What is marked "guide" or "local file" is not imported and not seeded (K220 (4)).** In the repository such a dungeon gets our own default, one entry a day per account and the seeded time, `guessed`, until the recording or an official text gives the rule; the operator's local values file may replace it.
  A time inside that is not named keeps the seeded one. The minimum of 8 is a setting; a GM can lower it for a test run. Test: `entry_rules_match_the_table`.
- [ ] Key dungeons: the key leaves the bag in the transaction that writes the room row, as a Consume with reason `DungeonKey`; it is an `EntryCharge`; Task 4c gives it back as a `pending_reward` row, only to a player who never arrived. The keys cost 15,000,000 (Arachne) and 10,000,000 gold (Abandoner) at an NPC (official, PN 11.0.0). Their item ids are nowhere in the client's data (RE 7-06, 7-34); they need the recording. Until then both dungeons are closed to players and open to a GM. Tests: `key_and_entry_move_together`, `no_key_no_entry`, `unused_key_comes_back_once`.
- [ ] Premium: without one the entries do not renew (official). The count of an earlier day then stays. A setting, on. Test: `no_premium_keeps_the_old_count`.
- [ ] Remaining entries: known dungeon answers `(true, limit − count)`, an unknown port `(false, 0)`, as the official body does. Test: `unknown_dungeon_answers_false_zero`.
- [ ] Entry checks: dungeon known and enabled, difficulty active, level in range, party size within the type's maximum (solo 1, group 8, clan 50, Titan's Arena 5), alive, not trading, not in a duel, not registered elsewhere, entries left. One refusal per check, each tested.
- [ ] The entry of a group is one transaction for all members: the count of each member's account and the room rows, or nothing. The update is conditional on the limit, and the accounts are locked in id order. The count starts again by `DayCount`. It is an `EntryCharge` of Task 4b. Tests: `group_entry_is_all_or_nothing`, `count_resets_at_the_dungeon_reset`, `unused_entry_lowers_the_count_of_the_same_day_only`, `second_character_of_the_account_has_no_entry`, `two_requests_use_one_entry`.
- [ ] Pool: a player without a party waits alone, a party waits as one; the notice tells current and maximum count; leaving, logout or a zone change takes the player out. Tests: `pool_fills_by_port_and_difficulty`, `leaving_the_pool_updates_the_others`.
- [ ] Reset: the party leader (`PartyView::leader`) only, when nobody of the group is inside; the item reset takes one item as a Consume and lowers the count by one, never below 0 (guessed). `ServerResetGroupDungeon` and `Server_Dungeon_Reset_Item` have no parameters, and the client never sends the second (RE 7-06): which item it takes is open, so it is refused and logged until it is known. A member who is offline but may still return counts as inside. Tests: `group_reset_is_for_the_leader`, `item_reset_without_an_item_id_is_refused`.
- [ ] The remaining-entries window shows the count that U2 decides.
- [ ] **Party and room (K223 (3)):** a member who leaves the party or is kicked is sent home after a 10 s notice (guessed). A member dropped from the party after 60 s without connection may still come back into the room; there the player is asked into the party again by the server, and sent home if the party is full or gone (guessed). Tests: `kicked_party_member_leaves_the_dungeon`, `returning_member_after_the_party_timeout`, `reset_waits_for_an_offline_member`.

### Task 11a: The dungeon frame and the solo caves

**Files:** create `crates/ro-game/src/event/dungeon/{run,objects}.rs`; modify `npc/spawn.rs`, `npc/boss.rs`, `progression/`, `loot/`.

**Rows (6):** `rpc:MMOPlayerController_C.ServerRecvObjeTrigger`, `rpc:MMOPlayerController_C.reducePlayerHak`, `rpc:MMOPlayerState_C.ClientZehirNotify`, `rpc:MMOPlayerState_C.FireTheLight`, `rpc:MMOPlayerState_C.UpdateSwampBigMap`, `rpc:SocialSystemComponent_C.Client_ObjectEventLogMessage`.

- [ ] `dungeonSpawner_C`: the list index is the difficulty; no respawn; the final boss spawns when the room's kill score equals the sum of the counts; the run finishes with its death (verified from the client's Blueprint). Tests: `spawner_uses_the_difficulty_index`, `final_boss_appears_once`, `boss_death_finishes_the_run`.
- [ ] Experience and gold percent of the difficulty apply inside the room only. Test: `hell_gives_160_percent_exp`.
- [ ] Quest kills count inside a room, with Phase 5's 100 m party range. Test: `dungeon_kill_reaches_the_quest_log`.
- [ ] The solo caves: Abandoners Cave (17500), Arachne's Den (16500), Darkness Cavern (17000).
- [ ] The 2 weekly elite quests moved here from Phase 5: their first targets 92005 and 92006 stand in Darkness Cavern. Take each off the exception list of Phase 5 T19 once all its targets can be met; a target that stands only in the clan dungeon follows in Task 11c. Test: `elite_quest_can_be_finished_in_the_dungeons`.
- [ ] A world object checks distance, required item, level and gear score, and answers with `EObjectErrorMessageType`; a used item is a Consume. Tests: one per refusal, `object_is_used_once`.
- [ ] Darkness Cavern notices (RE 7-08, all three belong to the swamp level): `ClientZehirNotify(true)` starts the client's 46 s poison countdown, `false` closes it; `FireTheLight` starts a light effect every 5 s; `UpdateSwampBigMap(name)` marks a defeated source on the map. When the server sends the first two is not in the client: at the run's start and at its end (guessed). The poison's damage has no source and is not built; gap row. Tests: `poison_notice_opens_and_closes`, `defeated_source_is_marked_for_the_room`.
- [ ] `reducePlayerHak` comes with **every** entry into a zone, not only into a dungeon (RE 7-08). The server counts the entry itself (Task 10), so the request is accepted, changes nothing and is never an error. Test: `entry_request_from_the_client_counts_nothing`.
- [ ] `ServerRecvObjeTrigger(actor)`: the player used a world object. The class comes from `EventObjeType`: 0 big crystal, 1 ball, 2 and 3 crystals of team A and B, 4 and 5 towers of A and B, 6 door (G-P3-03, closed). Add the enum to the catalog. Of the ten actor ids without a client template only 4311 is proven (big crystal); the pairing of the others is guessed and marked so in `npc_server_template`. Test: `each_object_type_has_a_class`.
- [ ] Land of Despair (15000, guessed number) has no map in the client: it stays refused with a message and is registered as a gap.

### Task 11b: Svaland and Kaleb

**Files:** create `crates/ro-game/src/event/dungeon/{waves,kaleb}.rs`.

**Rows (2):** `rpc:MMOPlayerState_C.kalebWidget`, `rpc:MMOPlayerState_C.kalebWidgetRemove`.

- **Written (unbuilt, 2026-12-23):** Svaland has no waves: it is a solo dungeon like the caves (38 slots, a final boss) and is open now. Kaleb: the waves (`event/dungeon/waves.rs`) begin when a player stands in the spawner's radius; the window that waits for the group (`kalebWidget`: its codec was read from the property table of `MMOPlayerState.uasset`). **Kaleb stays closed:** its door is not found yet, and the text of the window names a Crystal of Balance that has to be protected, which no source shows. Two slots of Kaleb and one of Svaland (`2ndBoss`, `2ndBoss2`) are switched off in the level; what brings them is not known. The aggression of K205 is Phase 4's.

- **Kaleb's waiting window (2026-12-23, branch phase-7/work-only):** test `widget_lists_the_registered_users` (wire.rs); `empty_wave_goes_on` is `waves_begin_with_the_first_player_in_the_arena_and_an_empty_one_goes_on` (`tests/npc_spawn/dungeon.rs`). `kaleb_monster_ignores_a_passer_by` stays with Phase 4 (K205).

- [ ] Svaland (8500, solo). Kaleb (9000, group) with its waves: `NewMonsterSpawnTime`, `MolaEvery`, `MolaSuresi`, `DoorOpenAfter` from the level. Tests: `next_wave_waits_for_its_time`, `door_opens_after_the_delay`, `empty_wave_goes_on`, `widget_lists_the_registered_users`.
- [ ] K205: monsters that join only when they or their group are hit; the `PawnAtack` trigger is our reading (G-P4-80) and is confirmed or corrected by the game test. Test: `kaleb_monster_ignores_a_passer_by`; the in-game check is step 6 of the test list.

### Task 11c: Clan and group bosses

- **K271 (2026-12-23):** the closed zones come with Phase 5 (`content.zone_entry_closed`, maps stage 2b). A task that opens a zone deletes its row in its own migration: Svaland 8500 (11b) and the clan boss 8000 (11c) once that table is merged; Kaleb 9000 and Dragon's Lair 15500 stay closed.

- **Written (unbuilt, 2026-12-23):** the clan boss (8000): opened by the leader, joined by members, state on the clan socket, a former member goes home (`desk/clan.rs`, `ro-social` `clan/boss.rs`, `ro-server` `bosses.rs`). Eight members of the clan must play when it is opened (guessed reading of the 8 players). Dragon's Lair (15500) stays closed: the keys, boxes and objects of its level are not known, and its event still has the provisional zone. `guild-boss-control` stays refused.

**Files:** create `crates/ro-game/src/event/dungeon/clan_boss.rs`; modify `ro-social/src/clan/`.

- [ ] Clan Boss (8000, 50 players of one clan) and Dragon's Lair (15500; 8 players). Titan's Arena (2500) is closed on the official server since 13.0.0: frame only, `guild-boss-control` is refused. Entry of a clan room asks `Instance::clan_of`; the clan leader opens it, then members join (official). The boss has the clan's level; the highest level needs a clan with 10,000 action points (official; the 2025 text says "held by the clan", so nothing is taken). Tests: `only_clan_members_enter_the_clan_boss`, `a_kicked_member_leaves_the_clan_room`, `only_the_leader_opens_the_clan_room`, `boss_level_is_the_clan_level`.
- [ ] The clan socket events (RE 7-26): `guild-boss` with `action` `open` or `join`; the state goes out as `clan.guild_status` (below 0 starting, 0 not opened) and `clan.guild_boss` (0 = entry not bought). Only the leader may open, also by the client's own check. `store` with `type` `guild_boss` buys an entry: the price is not public, so buying is refused with a message; the free daily entry makes `clan.guild_boss` 1. Reply fields beside these two are guessed. Tests: `guild_boss_state_follows_the_run`, `a_member_cannot_open`, `buying_an_entry_is_refused`.

### Task 12: moved

Narun Tower, level streaming and its 6 rows are Phase 5 T5c (K219 (2)): nothing in them needs a room of this phase. The number stays empty.

### Task 13: Scripted boss turns (G-P3-50)

The monsters' own skills (G-P3-51: which skill each caster has, its numbers, cadence, `npc_stat.magic_1..3`, the proof of `Effect::NpcCast`) are Phase 4 T38c (K224). This task consumes that cast path.

**Files:** create `crates/ro-game/src/npc/turn.rs`, `crates/ro-content/src/npc_turn.rs`; modify `ai/`, `instance/ai.rs`.

**Produces:** `TurnTable::for_template(NpcTemplateId) -> &[TurnDef { mode, start_after, repeat, skill, animation, spawn_group }]`; `TurnBook::due(health, elapsed, rng) -> Vec<TurnIndex>` (pure); `Effect::NpcTurn`.

**Rows (5):** `rpc:NPC_C.MultiCastAgreModePlayAnim`, `rpc:NPC_C.MultiCastAgreeAlanSkill`, `rpc:NPC_C.MulticastAgreeReSpawmEmit`, `rpc:NPC_C.MulticastAgreeReSpawmNiagara`, `tcp:0x84:actor_ai_hp_turn_update`.

- [ ] Load 589 modes and 144 spawns with their foreign keys. Meaning (RE 7-09): start 0 after a time, 1 after a random time, 2 while health lies between `MinHpPercent` and `HpPercent` (fraction; the two rows with 70 and 40 are read as percent, guessed). `MaxTringerCount` limits how often a turn fires in one life. The 20 modes are those of `AIAgreeModeAtack`; summons read `npc_agree_spawn`. A mode without a rule here is loaded, listed in the report and not run.
- [ ] `actor_ai_hp_turn_update`: its value is read from the names only, so the record is on the stop list; the entry record keeps the captured 0. The multicasts carry animation, places and skill of the mode. `DeBuffAgreeMode`, `RandomMaxPlayerAtack` and the scale of `RandomPercent` have no known meaning: not coded, listed.
- [ ] A turn starts once per condition, a dead or reset monster stops its turn, spawned helpers disappear with their master. Tests: `turn_fires_once_per_threshold`, `turn_stops_at_its_maximum_count`, `reset_restores_all_turns`, `helpers_leave_with_the_boss`.
- [ ] The three animals of Lunaskar (55002, 55006, 55007) flee on their 10 s turn. Test: `zebra_flees_when_hit`.
- [ ] A turn that casts uses Phase 4's monster cast. Test: `boss_turn_casts_its_area_skill`.

### 7C Team rooms

### Task 14: Registration, squads and matching

**Files:** create `crates/ro-game/src/world/event/{registration,matching}.rs`; create `ro-db/src/repo/event_ban.rs`; modify `trade/mod.rs`, `world/event/director.rs`. Migration: P20.

**Produces:** `Queue::{join(Entry), leave(CharacterId), try_match(now) -> Vec<Match>}`; `Entry { members: Vec<Member>, accept_unbalanced: bool }`; `RegistrationView` that instances query for the busy state.

**Rows (11):** `tcp:0x37:event_register`, `tcp:0x37:event_unregister`, `tcp:0x41:squad_game_find_match`, `tcp:0x41:squad_game_cancel_find_match`, `tcp:0x41:squad_game_signal`, `rpc:MMOPlayerState_C.EventJoinButtonCallback`, `rpc:MMOPlayerState_C.ClientShowMatchMakingWidget`, `rpc:ModularPlayerCharacter_C.PvpWaitingUI`, `rpc:ModularPlayerCharacter_C.Server_PvpEscape`, `rpc:MMOPlayerState_C.ServerForceResetAndRefundPVP`, `rpc:MMOPlayerState_C.removeAllPartyTournement`.

- [ ] Registration checks: run open, level range, battle points, ban, not in a room, duel or trade. The client's event name is ignored; the id decides. Tests: one per refusal.
- [ ] A squad request names its players: the server takes `Instance::party_of`, never the names in the packet, and refuses a count that differs or is above 4. The role in each entry (`ESquadPlayerRole`) is a wish, checked against the class. Test: `squad_list_from_the_client_is_not_trusted`.
- [ ] `PvpWaitingUI(type, result)`: types 0 to 3 open the 120 s "Matching" window, 4 "Preparing"; the client never reads the result, so 0 is sent. `squad_game_signal` has no body and does nothing in the client: it follows an accepted squad request (guessed). Test: `waiting_window_opens_for_registered_players`.
- [ ] Teams: nations against each other where the event says so, otherwise balanced by class role and gear score; a party stays together. `accept_unbalanced` allows a difference of one group. The rule is the server's own (guessed). The client's structures fit it (RE 7-10): a level bracket, a pool per nation or mixed, and the classes warrior, rogue, mage and priest in each. Tests: `party_is_never_split`, `teams_differ_by_at_most_one`, `match_is_deterministic_for_a_seed`.
- [ ] Too few players at the start: the run ends as `cancelled`, everybody is told and gets a paid cost back. Minimum per event: U4 (no public source).
- [ ] Leaving a running event through `Server_PvpEscape`: back to the old zone, no reward, `escape_count` + 1. A connection that is not back within 60 s counts the same (D5). **Second leave within 7 days of the first: barred from the next 3 occurrences of that event** (official: general rule and Inferno Temple); Deathmatch has no penalty. The bar sets `ban_count` + 1, `escape_count` 0 and `banned_after_run_id` = this occurrence; it holds until three later occurrences of the event have started, which the director counts from its list. Rooms do not count, a cancelled occurrence neither (guessed). A leave older than 7 days starts the count again. Tests: `first_leave_is_free`, `second_leave_bars_three_runs`, `fourth_run_is_open_again`, `old_leave_is_forgotten`, `deathmatch_never_bars`, `back_in_time_is_no_leave`, `pulled_cable_is_a_leave`, `ten_rooms_of_one_evening_count_once`.
- [ ] Party and clan stakes (`ETradeType::Party` 3, `ETradeType::Clan` 2) are refused with a message (Task 14b). Test: `party_stake_is_refused`.
- [ ] The ready state of these trade windows: Task 19 builds the three ready rows and their state for the duel; this task connects the types Clan, Party and Dungeon to it. Test: `ready_state_is_per_trade_type`.
- [ ] Trade refuses a player who is registered (G-P4-79, second half). Test: `registered_player_cannot_trade`.
- [ ] `PC.autoParty` (decoded, limited and logged by Phase 6 T7) asks for the group search: this queue answers it with `ClientShowMatchMakingWidget`. Test: `auto_party_opens_the_group_search`.
- [ ] Logout, disconnect and channel change leave the queue. Test: `disconnect_frees_the_queue_seat`.

- **Level groups (K255 (2), written, unbuilt, 2026-12-23):** Crystal Fortress War and Blood Valley take `match_groups` from their configuration (content/0546). The rooms of the highest group are made first; the free places of its last room are filled from the next lower group only. A party belongs to the group of its highest member (guessed). A player is paid by its own level, also in a room of the higher group.

### Task 14b: Party and clan stake rooms (closed, no wave)

Only the client's windows hint at these fights; no public rule says who may fight, where and for what. Nothing is built before a source shows it and the user says yes to U15. The design then is:
- Start: gold and items leave both leaders' bags and the rows of `game.event_stake` (P18) are written, in one transaction. An item with an expiry, a sealed or an untradeable item cannot be staked.
- End: the finish transaction deletes the stake rows of the room run, conditional on their presence, and gives them to the winner as pending rows; the item moves to the winner's container 102.
- Cancel, `ServerForceResetAndRefundPVP`, the boot and a panic use the same step with each owner as the receiver, before the room run is closed. A row that is gone means paid.
- Tests: `stake_is_refunded_once`, `crash_between_start_and_end_refunds_at_boot`, `panicked_room_refunds_the_stake_once`, `refund_and_win_race_pays_once`.

### Task 15: The team rooms

**Files:** create `crates/ro-game/src/event/team/{mod,crystal_fortress,blood_valley,inferno_temple,arena,mage_tournament}.rs`.

**Row (1):** `tcp:0x84:actor_team_id_update`.

- [ ] Common: team start points 7001 and 7002, own team never attackable, revive at the team's point, team id to everybody in the room before the first hit is possible. Tests: `team_mates_cannot_hit_each_other`, `team_id_reaches_late_viewers`.
- [ ] Crystal Fortress: 8 against 8, 30 min, first to 50 points (client text; PN 2.0.9; the official events page says 100: guessed, a setting). Crystal of Balance 5, enemy crystal 15 (official, PN 2.0.4). The points of a kill are a setting, our own default 1 (guessed). The losing team is rewarded only with at least half of the winner's score (official). Test: `loser_below_half_gets_nothing`.
- [ ] Blood Valley: 20 min, 10,000 battle points to enter. The room's class default is 750 points, the calendar tells the player 1500. **1500 points** (client calendar text, official note 2.0.9; RE 7-11 corrected) and 20 min. The seeded `event_definition.winning_score` is 750, the class default the asset holds: this task changes the row to 1500 with its source, and the import test that pins 750 with it. Test: `blood_valley_ends_at_1500`. Destroyed towers give 50 and come back after 300 s, the crystal 100 after 600 s (level data). The points of a kill are a setting, our own default 1 (guessed); loser and draw are rewarded from 750 points on (official, 2.0.9); a reward needs presence at the end (K226 (3)) and 5 % of the best member's points (official, PN 5.0.0). Test: `below_five_percent_gets_nothing`.
- [ ] Inferno Temple: 40 min, first to 50 kill points; the final boss is worth 100, so its last hit wins; doors open every 10 min; gear score 3000; premium, not Elite; a party of 2 Rogue, 2 Priest, 2 Mage and 2 Warrior, at least 1 Priest and 1 Mage (official). Difficulty and gear score gifts as seeded. Level from the client, 79–85. Tests: `boss_last_hit_wins`, `party_without_a_priest_is_refused`.
- [ ] Party arena 8 against 8 and the mage tournament: frame only, closed. They have no room type in the client (K83), guessed rewards (G-P7-06) and, the tournament, no zone number.
- [ ] End: draw when the time ends with equal scores. **A draw pays the draw rows** (RE 7-11). They are already in `event_completion_reward`, read from the placed rooms: Blood Valley as its loser, Crystal Fortress and Inferno Temple per group and difficulty. Tests per module: `reaches_score_and_wins`, `time_over_higher_score_wins`, `draw_pays_the_draw_rows`; and `every_team_room_has_draw_rows` on the real snapshot, with a vacuum guard.
- [ ] The health banner of a room's boss or crystal goes out through `Instance::room_target_banner` (`ClinetroomTargetMaster`, encoder by Phase 6 T7). `SetFiveClanCrystalClass` (encoder by Phase 6 T12) ties a player or NPC to its crystal in the Five Clan event: sent by that event's room once it is built; until an event of the calendar uses it, a gap row names it. Test: `banner_follows_the_boss_health`.
- [ ] Enable the calendar rows of an event only after its live test (U1).

### Task 16: Surrender and inactivity votes

- **Written (unbuilt, 2026-12-23):** the votes run in the room (`instance/event/votes.rs`): client requests, records, input by movement, hit, target, skill and exchange. `playerAt` stays refused (no known meaning).

**Files:** create `crates/ro-game/src/event/vote.rs`.

**Produces:** `Vote::{new(kind, voters, threshold, deadline), cast(CharacterId, bool) -> VoteOutcome}`.

**Rows (8):** `rpc:MMOPlayerController_C.Server_StartSurrenderVote`, `…Server_ApplySurrenderVote`, `…Client_StartSurrenderVote`, `…Client_ChangeStateSurrenderVoteEnable`, `…Client_SurrenderVoteComplete`, `rpc:MMOPlayerState_C.Team_AFK_Vote`, `rpc:MMOPlayerState_C.Receive_Team_AFK_Vote`, `rpc:ModularPlayerCharacter_C.playerAt`.

- [ ] One vote per team at a time, one voice per player, the first one counts; a player who leaves lowers the number needed. Tests: `second_vote_is_refused`, `player_votes_once`, `leaver_lowers_the_threshold`.
- [ ] Surrender exists in Crystal Fortress and Inferno Temple only and passes when **more than half** of the team agrees (official). The client shows yes, no, the voices needed and the seconds the server sends (RE 7-12). Earliest minute 5, 60 s and again after 3 min are not in the client: guessed settings. Tests: `half_is_not_enough`, `blood_valley_has_no_surrender`.
- [ ] Inactivity vote (RE 7-33), apart from the surrender: `Team_AFK_Vote(target, voters needed, name)` shows the question to the team, `Receive_Team_AFK_Vote(target, voters needed, yes)` brings the vote. **Both buttons of the client send yes**, so a "no" cannot be told from a "yes", and votes alone never remove anybody:
  - The server starts the vote itself, when it has seen no input of the target for 60 s: no movement, attack, skill or item (times guessed; chat runs over another service and does not count). No client can start one.
  - It lasts 30 s (guessed). **Any input of the target ends it at once** and no new one starts against the target for 3 min.
  - The target is removed only if both hold at the end: more than half of the other team members voted, and there was still no input. A closed or unanswered question is no vote. A real `yes = false` counts as no.
  - The target and the voters needed come from the server's own vote, never from the message; the target cannot vote; a disconnected player follows D5, not this vote.
  - Tests: `votes_alone_never_remove_an_active_player`, `input_during_the_vote_cancels_it`, `inactive_player_without_votes_stays`, `inactive_player_with_votes_is_removed`, `a_vote_for_another_target_is_refused`, `target_cannot_vote`.
- [ ] A lost surrender ends the run for the other team with the normal reward; a removed player gets none. `playerAt` has no parameter and nothing in the client's Blueprints sends it (RE 7-33): its purpose is not proven, so it is refused and logged and the row stays open.

### Task 17: Death match and snowball war

**Files:** create `crates/ro-game/src/event/free_for_all/{mod,death_match,snowball,character_swap}.rs`.

**Rows (4):** `rpc:MMOPlayerController_C.sendDeathMatchReset`, `rpc:ModularPlayerCharacter_C.sendPlayerDeathMatchInitPacket`, `rpc:NPC_C.sendPlayerDeathMatchInitPacket`, `rpc:MMOPlayerState_C.Update_DM_LeaderBoard`.

- [ ] In the room the player plays the chosen class and gender from `deathmatch_character_data` (48 rows). The real character is untouched: no save writes equipment, stats, level or skills of the room, and no item can be moved, traded or dropped. Tests: `room_character_is_never_saved`, `death_in_the_room_takes_no_experience`, `room_potions_do_not_touch_the_real_bag`, `items_cannot_leave_the_room`, `real_equipment_returns`.
- [ ] 15 min or 1000 points; places 1 to 10 by kills, then fewer deaths, then earlier last kill (guessed). The board goes out at most once a second. Tests: `placement_order_is_total`, `board_is_throttled`.
- [ ] Snowball War (`L_SnowBall`) (**corrected 2026-12-22 by patch 17.0.0**): it is the Death Match in snowball mode, daily at 19:00 during New Year. Its prizes are official and equal to the seeded rows of its room: place 1 two Ayaz Ata's Winter Chests, 2 and 3 one, 4 and 5 two Christmas Present Boxes, 6 to 10 one. It runs as a Death Match; the schedule is seeded disabled. Open: the Christmas clothes with a Candy Cane in each hand (which room characters, level and skills). Test: `new_year_waits_for_the_operator`.
- [ ] `SkillBarData` as hex (G-P7-09, closed by RE 7-13): 8 bytes per slot, little-endian: bar u8, slot u8, two unused bytes, skill i32; 80 slots. Checked on our data: all 45 hex rows have 640 bytes and only bars 0–7 and slots 0–9. The three JSON rows are read as they are. Tests: `hex_and_json_bars_read_the_same_shape`, `every_preset_has_a_skill_bar` (48 rows).

### Task 18: Mount race

**Files:** create `crates/ro-game/src/event/mount_race.rs`.

**Rows (2):** `rpc:MMOPlayerState_C.ClientEventStartNotifyMount`, `rpc:MMOPlayerState_C.ClientUpdateRaceRank`.

- [ ] 30 min limit, checkpoints in order from the level's trigger actors (Task 2; not in the client's tables, RE 7-13), laps: a setting, 1 until seen in the game (guessed), place by progress then time; places 1 to 3 are rewarded with a Royal Chest (official, F 31140); the places below them as the seeded reward rows say, else nothing (a guide gives a value, local file `06-event-rewards.csv`). The nine race skills of `event_default_skill` replace the bar in the room; dismounting is refused. On this level the client itself keeps the player on foot when a normal mount is used, so the server refuses mounting there (G-P4-87); the race mount comes with the event. `PlayersRankTablo` of `ClientUpdateRaceRank` takes its element from the SDK dump (Task 1); without a shape there the row waits for a capture. Tests: `checkpoint_out_of_order_does_not_count`, `rank_follows_progress`, `race_skills_leave_with_the_player`, `normal_mount_is_refused_on_the_race_map`.
- [ ] A step faster than the race speed allows does not reach a checkpoint (the movement check of Phase 2). Test: `teleporting_racer_gets_no_checkpoint`.

### 7D Duel and anger gauge

### Task 19: The command-mode duel

**Files:** create `crates/ro-game/src/duel/{mod,state,stake,rules}.rs`, `crates/ro-game/src/instance/duel.rs`; modify `trade/`, `death/`, `combat/`.

**Produces:** `DuelBook::{propose, agree, ready, start, end(DuelEnd::{Logout, Hp, Distance})}`; `can_attack` answers for the two duellists.

**Rows (17):** `rpc:ModularPlayerCharacter_C.ServerTradeReady`, `rpc:ModularPlayerCharacter_C.ReadyActivateClinetSend`, `rpc:ModularPlayerCharacter_C.ReadyDecideClinetSend`, `rpc:MMOPlayerController_C.ServerCommandModeAccept`, `…ServerCommandModeIsAgree`, `…ServerCommandModeCancel`, `…ServerCommandModePvpTradeOkey`, `…ServerCommandModePvpTradeReady`, `…ClinetCommandModeIsAgree`, `…ClinetCommandModeCancel`, `…ClinetCommandModePvpTradeOkey`, `…ClinetCommandModeStart`, `…ClinetCommandStop`, `…ClinetPvPCommandModeStartBeginUI`, `…ClinetPvPCommandModeStartUI`, `rpc:ModularPlayerCharacter_C.MulticatCommandModeStop`, `rpc:NPC_C.MulticatCommandModeStop`.

- [ ] Order: propose, popup, both agree, both place and confirm a stake, countdown, fight, stop. Refusals use `PVPDuelError` (RE 7-14): 0 dead or in a shop, 1 health limit, 2 zone without duels, 3 too far, 4 already in one, 5 item, 6 gold, 7 state, 8 event map. Distance 1000 units as in the trade, countdown 5 s and the health limit (full health not needed) are guessed; the numbers are not in the client. Tests: one per refusal, `duel_needs_both_agreements`, `third_player_cannot_join`.
- [ ] The ready state: the three `Ready` rows belong to the event trade windows (`PvpTrade`, `ClanPVP`, `PartyVsTrade`, `ClanDungeon`), never to a normal trade (`docs/phase-4/re-player-trade.md`). `TradeReady` is built once for every `ETradeType` and wired here for PvP (1). `ReadyActivateClinetSend` opens or locks the prompt; `ReadyDecideClinetSend` ends it and has a further byte `Type` whose values are unknown (RE 7-10): this one row is not coded before a capture, and the end is told by the duel's own start or cancel. Tests: `ready_unlocks_when_the_offer_changes`, `ready_is_refused_in_a_normal_trade`.
- [ ] Only the two can hit each other, everywhere a duel is allowed. The loser stays at 1 HP and does not die: no battle points, no experience loss, no kill count (guessed). Tests: `duel_never_kills`, `duel_gives_no_battle_points`, `outsider_cannot_hit_a_duellist`.
- [ ] End: HP, logout, more than 3000 units from the start for 5 s (guessed). A disconnect loses. The multicast carries winner, loser and mode 0, 1 or 2 (`DualWinnerMode`). The `State` byte of `ClinetPvPCommandModeStartUI` is on the stop list: until its type is read, only `…StartBeginUI` is sent.
- [ ] Stake (U5): one item and gold per side, as the record carries them (RE 7-14). At the confirmation the server checks that each side could take the other's stake (slots, weight, gold cap), locks both stakes and reserves the slots until the end; the bag cannot fill them during the fight. At the end one two-party transaction moves the loser's stake, with reason `EGoldLossType::pvpMode` and `DeleteOperationPVP`.
  - A refused commit: both keep their own, both are told, it is logged.
  - The logout of a duellist waits for the commit, as in a trade. An unknown outcome disconnects both (K145).
  - Server stop or both gone: the locks end and nothing moves.
  - Tests: `stake_moves_once`, `a_stake_the_other_cannot_carry_is_refused_at_the_confirmation`, `a_pickup_during_the_duel_does_not_take_the_reserved_slot`, `unknown_stake_outcome_disconnects_both`, `logout_during_commit_moves_once`, `server_stop_returns_the_stake`, `locked_stake_cannot_be_sold`.
- [ ] Trade refuses a duellist (G-P4-79, first half). Test: `duellist_cannot_trade`.

### Task 20: Anger gauge

**Files:** create `crates/ro-game/src/combat/anger.rs`; modify `death/pvp.rs`, `magic/`.

**Row (1):** `rpc:ModularPlayerCharacter_C.ClinetUpdateAngerGauge`.

- [ ] One step per death by a player in a PvP zone, up to 5; empty after a revive, a zone change and the skill that uses it (HDKO's rule, guessed). The record is one raw byte (RE 7-16), so 5 is our limit, not the client's; the skill that empties it is unknown and needs a capture. Until then no skill does. In memory only. Tests: `gauge_fills_on_pvp_death_only`, `gauge_stops_at_the_maximum`, `gauge_empties_on_zone_change`.

### 7E World events

### Task 21: World bosses, towers and portals

**Files:** create `crates/ro-game/src/event/boss/{mod,time_boss,hour_window,tower,monument,portal}.rs`.

- [ ] Time bosses (−1 … −3, 5 schedules, Thunderbreath 21001; G-P3-04): attached to the main channel; spawn at the scheduled time plus a random part of the window; one alive at most; a restart does not store the timer and behaves like Rise (K64). The seeded hours of Thunderbreath (09, 17, 23) are the official windows of 10.0.6. Tests: `time_boss_spawns_once_per_window`, `boss_only_on_the_main_channel`.
- [ ] Thalgor (monster 94011, no place in the client's maps): official text 13.0.0: Wednesday to Saturday 22:00. Seed that schedule disabled; the operator gives the spawn point. Nothing is spawned without one.
- [ ] Window bosses (−4, 12 spawners): alive only between the two times, gone at the end without loot. The hours are one server setting for all of them and are in no source (RE 7-15); the guessed times above, disabled, until a capture. The setting also has a random wait between two spawns, which is `interval_minutes` and `interval_maximum_minutes`. **Written 2026-12-22** (`AttachMode::Window`): a point spawns at once and again when the wait drawn at its last spawn is over; no second one beside a living boss (guessed). Test: `a_window_boss_comes_again_after_its_wait_and_leaves_with_the_window`.
- [ ] Ayaz Ata as an event boss (**added 2026-12-22, patch 17.0.0**): Death Valley, in the middle, every hour (−25), and Narungard, daily at 23:00 (−26); both seeded off (content 0542) because their spawn groups are missing: which of 62018 and 62020 stands where, and the place. Drops: official chances (content 0541); whether both bosses have the same list is open. The Narungard boss gives experience in percent of the level's need (1–60: 100, 61–65: 70, 66–70: 40, 71–75: 30, 76–80: 20, 81–83: 15, 84–85: 10, awake 1–10: 5): a new kind of reward; who gets it is not published. Tests: `new_year_waits_for_the_operator`, `the_new_year_monsters_start_at_the_official_chances`.
- [ ] The spawn of a boss is `event.simple` over its schedule; a boss with phases of its own gets a script (D2).
- [ ] Reward of a boss: the normal loot rule; participation by damage as in Phase 3 (K140 U-2). No second path.
- [ ] Towers (237), monuments and portals (RE 7-15): spawn, health, death and respawn by their class.
  - Field towers fight; what their death gives is unknown: normal death, no reward, gap row.
  - Monuments (12): the type says who revives there (`RiseMonomentType`) and item 508160104 goes to players within 7000 units; when it is given is guessed (once per life of the monument and player). What a destroyed one changes is a gap row.
  - Portals (9): respawn after a random time between `RegTime` and `MaxRegTime` seconds; a boss follows where the turn data names one (65014 → 24413).
  - Tests: `portal_returns_within_its_window`, `portal_boss_follows_its_death`, `monument_gives_its_item_once`.
- [ ] Death Valley is enabled by Phase 5 T6 (its question U1, G-P3-140). Here only the check `death_valley_population_matches_its_rows` (92 field slots, 11 boss points, 4 skill book points). If the user said no there, it stays closed.

### Task 22: Sevenfold

- **Found 2026-12-23:** the way in is `event-action` with `event_name` `sevenfold`, `action` `travel_request` on the clan socket (`docs/phase-7/re-dungeons.md`). **Not wired:** neither the monument nor the gate is among the classes of our level export, and how a hit on the monument reaches the server is not known, so nobody could ever win the zone; `is_built` stays false.

**Files:** create `crates/ro-game/src/event/sevenfold.rs`.

**Row (1):** `rpc:MMOPlayerController_C.Client_SevenFoldStatusUpdate`.

This is a world event, not the seven-day sign-in: `ESevenFoldState` says who may enter the Sevenfold zone (7500).

- **Written:** the state machine `event/sevenfold.rs` (who may enter when, the 20 %, restart, one owner). **Waits for Phase 6:** the clan of a player, the way into zone 7500 by it, and with them the module, the status row and `is_built`.
- [ ] State: WaitingEventTime → WaitingDestroy → Destroyed → owner's clan → owner's nation → all players → Completed → WaitingNextEvent. The clan whose member lands the last hit on the gate object owns it (official, PN 11.0.0 and 11.0.1: the object is the Monument of Order, the last hit counts). It is the placed actor `BP_SevenfoldMonument_C` (RE 7-17). Official (15.0.0, the newest text): of 120 minutes the first 5 belong to the clan, minutes 5 to 10 to its nation, from minute 10 on everybody enters. RE 7-17 has the older 30 minutes (PN 11.0.0); not taken. How long the monument may be attacked before the event is cancelled is server data: 30 min, guessed. A nation may exceed the other by 20 % at most (official); a player beyond that is refused. A GM stop, or the time in `cancel_at`, leads to Cancelled, then WaitingNextEvent. The director owns the state (D1), in `event_state` with channel 0. Tests: `only_the_owner_clan_enters_first`, `enemy_nation_enters_from_minute_ten`, `larger_nation_is_held_at_twenty_percent`, `gate_opens_for_all_at_the_end`, `state_survives_a_restart` (resumed, D7), `saved_in_the_closed_zone_enters_at_the_start_zone`, `kill_in_two_channels_has_one_owner`, `cancelled_event_goes_back_to_waiting`. The owner's clan is read from `Instance::clan_of` at the kill.
- [ ] Every channel sends the same status, also to a player who enters later. Schedule: Tuesday 22:00 and Saturday 00:00 as the calendar rows say (G-P7-02: the text field says 14:00; the hour field is used, and the official note 16.0.0 confirms Tuesday 22:00). The second one is Saturday 00:00 in the client and **Sunday 00:00** in the official text (U1).

### Task 23a: Castle Defence War

- **Written (unbuilt, 2026-12-23):** the war as a state machine (`event/castle_war/war.rs`). **Not wired:** the monument, the doors and the levers are not among the classes of our level export, how a hit on the monument reaches the server and how a player gets in are not known, and the zone has only its provisional number -4.

**Files:** create `crates/ro-game/src/event/castle_war/{mod,state,objective}.rs`, `crates/ro-game/src/world/event/castle.rs`.

**Produces:** `CastleWarState { phase: ECastleDefenseWarStatement, owner: Option<ClanId>, alliance, next_change, tax_percent }` in the director; `CastleWarSnapshot` to the instances.

**Row (1):** `rpc:MMOPlayerController_C.Client_CastleDefenseWarStatusUpdate`.

- [ ] One war for all channels (D1). 60 min including 10 min preparation; the attacker who holds the Hearth of Castle monument for 30 min wins, otherwise the owner keeps the castle (seeded configuration). Tests: `one_war_for_all_channels`, `owner_changes_only_in_the_director`, `holding_time_restarts_when_the_holder_changes`, `defender_wins_at_the_end`, `restart_during_the_war_keeps_the_owner` (the war is not resumed, D7).
- [ ] Who may enter: members of registered clans (`ClanTag`), the alliance on the owner's side. Phase 6 builds alliances without a war effect; it starts here. A disbanded owner clan leaves the castle without an owner. Not split into channels; 500 players at most (K34), 30 seats per clan (guessed), the owner's side the same; a full side is told so. Tick time is measured at this cap (Task 33). Tests: `ally_cannot_attack_the_defender`, `full_war_refuses_entry`, `disbanded_owner_leaves_the_castle_free`.
- [ ] Status to every player of every zone at each phase change and at login: phase 0 to 11 of `ECastleDefenseWarStatement`, the next date as date-time ticks, the owner's name (RE 7-18). The monument is the placed `BP_CastleDefenseWarCrystal_C`; doors and levers (8) are world objects as in Task 11a. The client shows no way to register: a clan is registered by its members entering during the preparation (guessed).
- [ ] Every two weeks, Saturday 21:30 Turkish time (official), by the interval row of Task 5. No clan, no entry; the first 15 clans of the clan ranking may enter (official, PN 10.0.0); names and chat are hidden during the war (official). Without a registered clan the run is cancelled and the owner stays. Tests: `war_runs_every_second_saturday`, `clan_sixteen_is_refused`.

### Task 23b: The castle owner's share of the tax

- **Written (`tax.rs`, `EventStateRepo::collect_tax`); not wired:** a castle gets its first owner by a war, so before Task 23a runs there is nobody to pay.

**Files:** create `crates/ro-game/src/event/castle_war/tax.rs`; modify the market's tax booking (Phase 6 T16, T17), `world/event/castle.rs`.

The owner receives **a share of the tax that is collected in Dorion anyway** (official). Nobody pays more because of the castle. The official text names both "5 %" and a weekly "3 % tax share"; U17. Our reading: the share is that many percent **of the tax**, so 3 of 100 gold tax; until the answer 3 (guessed).

- [ ] The base is the market tax that Phase 6 books with reason `MarketTax`. The client also knows a shop tax (`GameShopTax`), which our merchants do not take; they do not count (guessed).
- [ ] G-P4-12: settle the unit of `zone_definition.tariff` before the tax is taken, and list the bits of `m_zoneFlags` that stay unproven.
- [ ] What the client shows (RE 7-05, 7-18; both the client and the official text mean a share, not a surcharge): the castle options hold a rate per nation between a least and a highest value, the balance and its cap. The message with which the owner sets the rate is not known, so both rates and both bounds show the share of U17 and the owner cannot change it. The balance shows `gold_balance`; the cap is a setting, 0 = none. How the official server counts the share is not known. Test: `client_shows_the_share_and_the_balance`.
- [ ] After the commit of a taxed sale its amount is reported to the director, which adds the share up in memory as a **delta** and writes it once a minute and before a withdrawal: `gold_balance = LEAST(cap, gold_balance + delta)`. The delta is taken out of memory when the write starts and put back only if the write certainly failed; with an unknown outcome it is dropped. Gold can go missing, never appear. No sale touches `event_state`. The rest of the tax stays destroyed.
- [ ] Withdrawal by the leader of the owner clan: `gold_balance = gold_balance − n WHERE gold_balance >= n AND owner_clan_id = <the clan>` inside the leader's Exchange, as `RewardClaim::CastleTax { zone, amount }`, `economy_log` reason `CastleTaxWithdrawn`.
- [ ] Tests: `buyer_pays_the_same_with_and_without_an_owner`, `share_follows_the_setting`, `no_owner_collects_nothing`, `two_withdrawals_never_exceed_the_balance`, `former_owner_cannot_withdraw`, `refused_sale_reports_nothing`, `flush_after_a_withdrawal_does_not_restore_the_balance`, `an_unknown_flush_adds_nothing_twice`, `balance_stops_at_the_cap`.

### Task 23c: The special skill area (G-P3-34)

**Files:** modify `crates/ro-content/src/skill_area.rs`, `load/`, the first gate of the cast validation.

**Produces:** `SkillArea::contains(Vec3) -> bool` (no longer `Option`).

- [ ] The shape from Task 2 as a list of oriented boxes along the spline; the 8 rules then apply inside only. Tests: `point_inside_the_spline_box`, `point_outside_the_spline_box`, `area_rule_blocks_the_skill_inside`.

### Task 24: Game bonus events

**Files:** create `crates/ro-game/src/event/bonus.rs`; modify `progression/`, `loot/`, `gm/`.

**Rows (3):** `rpc:SocialSystemComponent_C.Server_GmActiveGameBonusEvent`, `rpc:SocialSystemComponent_C.Server_GmGlobalActiveGameBonusEvent`, `rpc:SocialSystemComponent_C.UpdateZoneBonusByZoneID`.

- [ ] Five kinds: experience 1, coins 2, battle points 3, gathering experience 4, crafting experience 5. One zone or the whole server, for a number of minutes. GM only, checked on the server, logged. The king may start such events too (official); that trigger is Task 36's. Rate 1 to 1000 percent, time up to 1440 min (guessed bounds). It is an `event_run` and goes on after a restart until its end (D7).
- [ ] Rates **add** to the premium (proven 2026-12-22 by the official recording: 1 + 5 + 3 = 9), in the one existing place; for the dungeon bonuses this is guessed. New Year has four of its own for the whole server (patch 17.0.0, picture 7): experience 300, battle points 15, gathering 20, crafting 10 percent (−27 to −30, content 0542, started by the operator); whether 300 is on top or in all is open. The rate is a percentage on top, 100 = double, 0 = no event. That reading comes from our own seed, not from the client: guessed, checked in the event window. Tests: `non_gm_is_refused`, `bonus_ends_on_time`, `global_bonus_reaches_every_channel`, `gold_bonus_uses_checked_math`.

### Task 35: struck

Clan buildings and the clan warehouse are built in Phase 6 as its Task 12b (K220 (3)). The clan boss stays in Task 11c.

### 7F Ranking and titles

### Task 25: Ranking and the point resets (G-P3-102, G-P6-04)

**Files:** create `crates/ro-game/src/world/ranking/{mod,board,period,reward}.rs`, `crates/ro-db/src/repo/ranking.rs`, `crates/ro-game/src/instance/ranking.rs`; modify the character save and the character deletion in `ro-login`. Migration: P11–P13, P19.

**Produces:** `RankingBoard::{update(CharacterScore), top(kind, nation, n), position(CharacterId)}`; `RankingHandle`.

**Rows (5):** `rpc:MMOPlayerController_C.Server_GetPlayerRanking`, `rpc:MMOPlayerController_C.Client_GetPlayerRanking`, `rpc:SocialSystemComponent_C.ServerGetPlayerRank`, `rpc:SocialSystemComponent_C.ClinetGetPlayerRank`, `rpc:SocialSystemComponent_C.Server_RankReset`.

- [ ] Two player rankings run side by side (official): **season** over `loyalty_monthly`, starting again every month, and **overall** over `loyalty`, never reset. They are the client's `rank_type` 2 and 1 (which is which: guessed; RE 7-20 did not settle it. Both types have the same bonuses in the client). A third, over clans, serves the clan titles, the war's first 15 and the election's first clans.
- [ ] Places: 1 Legend, 2–3 Champion, 4–10 Epic, 11–20 Master, 21–50 Rookie (official, F 21724). Test: `place_fifty_is_rookie_and_fifty_one_nothing`.
- [ ] The board is in memory: loaded once at boot, updated by messages from the instances when battle points change, never read from the database per request. Order: points, then the lower character id. Tests: `board_matches_the_database_after_boot`, `equal_points_have_a_stable_order`, `deleted_character_leaves_the_board`. A character is deleted in the login API, which sends `RankingMessage::CharacterDeleted { character }` to the service.
- [ ] A request is answered with the two nations' lists (100 each, guessed), the own position and the time of the next reset (a double whose format is on the stop list; 0 until it is read), at most once per 5 s per player. No account id or network id of another player leaves the server; `m_socketID` carries the player id.
- [ ] Window types (`EZoneRankWindowType`): 1 default, 2 death match, 3 castle war. `bIsBowlRanking` asks for a special ranking of unknown meaning: `true` is answered with an empty list and logged. Type 2 and 3 show the last finished run.
- [ ] This task owns the daily and the season battle points, their columns and their reset; Phase 6 T18 resets action points only. The daily points belong to `game_day(now, daily_reset_minute_utc)` and start again at 0 on a new day (`DayCount`). `Client_ResetPointCallback` (Phase 6's row) is sent for kinds 0 and 1. Test: `daily_points_start_again_at_the_reset`.
- [ ] Season reset (`Server_RankReset` GM only, and the end of a period: monthly, official; the moment is Phase 6 T18's setting, read here, value U13): the results are taken from the board, not from the database, which lags by a save; they are written, the new period is opened and `loyalty_monthly` is set to 0 in one transaction, then the live copies are told. Rank rewards of `rank_reward` (zone 6000) go through a `ClaimBatch` with `RewardClaim::RankPeriod`. A period whose end passed while the server was down is closed once at the boot. Tests: `period_closes_once`, `a_period_end_missed_while_down_closes_once_at_boot`, `rank_reward_is_paid_once`, `rank_reset_needs_a_gm`.
- [ ] A late save cannot undo it: the save writes the period its points belong to (`loyalty_period_id`) and updates `loyalty_monthly` only where the stored period is not newer. A character whose period is older than the open one loads with 0. The reset message carries the points the board held for this character; the instance keeps `current − held`, never below 0, so points gained in between count for the new season. Tests: `points_between_reset_and_message_count_for_the_new_season`, `a_save_queued_before_the_reset_does_not_bring_the_points_back`.

- [ ] **What the window shows** (**corrected 2026-12-22**, RE 7-20 addendum): `Server_GetPlayerRanking` asks for the ranking of the **zone**, kept by the zone's own game state: points won there by kills since the last reset (`m_iLoyaltyDaily`), kills, deaths. It is not the season. `NextRankResetTime` is Unix seconds. Built in the instance (`crates/ro-game/src/zone_ranking.rs`); season and overall ranking stay in memory for the titles. The rank rewards (zone 6000, items for one day) fit this daily ranking better than the season: who is paid, and when, is a question to the user.
- [ ] New Year PvP (**added 2026-12-22**, patch 17.0.0, picture 41): battle points earned from 17 December to 11 January 23:59, for each nation **and class** the first ten, prizes in Rise Cash (12,500, 9,000, 7,000, 5,000, 3 times 3,000, 3 times 1,500) with the Aurora Wing and the Regalia of Ayaz Ata for 60, 30, 15, 10, 10 and 7 days; no change of nation from 6 January. A ranking over a period by class is a new kind: it needs the points earned since a start (a column or table), the payment in Rise Cash and the item numbers.

### Task 26: Titles (G-P4-27, G-P7-10)

- **Written (unbuilt, 2026-12-23):** the holders in the game state (king and the 16 titles of each nation; not the tax), the places of the first five clans of a nation, and a holder that no longer fits loses its title when it enters.
- **The castle's owner in the game state (2026-12-23, branch phase-7/work-only):** `CDWOptions.OwnerClanId` and `CDWOptions.OwnerClanAllianceID` from the castle war's row of `game.event_state` (whole zone, channel 0), read by the event service at its boot and told to every channel once (`EventInput::Castle`, `event/castle_war/owner.rs`); the tax fields stay unset (23b). `guessed`: the owner is shown also while its castle war is off, and of two castle wars the first by its number with an owner counts. Nothing changes the owner while the server runs until 23a is wired. `m_iHearthOfCrystalOwnerClan` and `m_iHearthOfCrystalOwnerClanAlliance` carry the same clan and alliance: the holder of the castle's Hearth of the Castle monument (inferred, RE P7-R2, `docs/phase-4/re-p7r2-hearth-of-crystal.md`: no setter in the client, the server writes the member). Tests: `the_owner_of_the_castle_reaches_every_channel_once`, `the_first_castle_war_with_an_owner_counts`, `a_castle_without_an_owner_tells_nothing`, `the_game_state_shows_the_owner_of_the_castle`, `nobody_owning_the_castle_sends_nothing`, `the_game_state_shows_the_kings_and_their_titles` (the wire test of the king holders, missing before).

**Files:** create `crates/ro-game/src/world/ranking/title.rs`, `crates/ro-content/src/king_title.rs`, `crates/ro-db/src/repo/king_title.rs`; modify `player/{mod,parts}.rs`, `player/stats/titles.rs`. Migration: P14, P15.

**Rows (2):** `rpc:MMOPlayerState_C.Client_KingTitleChange`, `rpc:ModularPlayerCharacter_C.ClientExternalBonusInfo`.

- [ ] The official bonus table (F 31069, in `docs/research/web/tables/`) is compared with the client's `specific_title_bonus`, which already has the same shape and stays the source. The import report lists each difference; one is known inside the client itself: Champion's gold bonus is 20 % in the list and 15 % in the text. Test: `legend_bonus_matches_the_official_table`.
- [ ] Rank titles: the holders of the places in `specific_title_bonus` (primary and secondary battle points, clan, grandmaster) fill `Player::titles`; the recalc already reads them. K150's switch `ExternalTitleBonusesOn` is a plain on and off, 1 = on (RE 7-21). Tests: `first_place_gets_its_bonus`, `losing_the_place_removes_the_bonus`, `title_change_recalculates_an_online_player`.
- [ ] The names above the head show the rank position (0x03/0x01 fields that are 0 today).
- [ ] `ClientExternalBonusInfo` (a stub that sends an empty list on entry) carries the title bonuses the recalc used, on entry and after each change. Test: `bonus_window_shows_what_the_recalc_used`.
- [ ] `Client_KingTitleChange` would carry the `EExternalTitleTag` of the holder; the width of the byte is not read, and a wrong width breaks the whole bunch: stop list, not sent before. The holder list also goes into the social game state (Task 9). The king events of the clan socket belong to Task 36.
- [ ] King titles: `EExternalTitleTag` has 15 (king 1 to scholar 15); the game state has 16 places, the last is `Foolish`, which has no tag and no bonus block in the client (RE 7-05, 7-21). `title_id` is the place 1 to 16, the first 15 equal to the tag. Foolish is given like the others and shown through the game state; `Client_KingTitleChange` is not sent for it. A guide gives it a value (local file `03-king-titles.csv`): only the operator's local values file may bring it, for the server's recalc alone. Test: `foolish_is_held_without_a_tag`. One character holds one title. **The king gives them** (the client's Kingdom window has this action, RE 7-29), to characters of the own nation; a GM can do it in the king's place. `KingTitles::assign(by, title, target) -> Result<(), TitleRefusal>` writes the row and tells the zones. At the end of a reign all titles of the nation fall away (guessed). Tests: `one_title_has_one_holder`, `only_the_king_or_a_gm_assigns`.
- [ ] Their bonuses are in no official text and not in the client: a guide gives values (local file `03-king-titles.csv`). The repository seeds no row of `king_title_bonus`; the operator's local values file may bring them, `guessed`; a bonus without an `EExternalBonusTypes` value is listed. Class or gender of a title is checked at the assignment. A title can hold a rule instead of a bonus: a free ticket with a lucky draw ticket (Task 30a), or no auction tax (the market of Phase 6 asks `KingTitles::has_rule`). The tests use values of their own: `a_title_bonus_changes_its_stat`, `a_class_title_needs_its_class`, `the_tax_rule_pays_no_tax`, `title_without_bonus_changes_no_stat`.
- [ ] Achievement titles are a channel of their own: `ClientExternalBonusInfo` carries one bonus block for the king title and one for the achievement title (RE 7-21; this corrects the older note). No source says which achievement gives what, so the second block stays empty; G-P7-10 keeps that part open. Test: `achievement_block_is_empty_not_missing`.

### Task 36: The king's election

- **Written (unbuilt, 2026-12-23):** elections in the ranking service (`world/ranking/service/king.rs`), their tables (`repo/king_election.rs`), the kingdom window (`ro-social` `clan/king.rs`, `ro-server` `kings.rs`) and `king_election_start`. A candidate's note is kept since K258 (1) (2026-12-23, unbuilt): column `game.king_candidate.note` (migration game/0354, at most 255 characters, guessed), written by the leader with `join` and changed by the candidate with `applicant_note` until the count; a muted writer's note is not stored, and a muted candidate is refused. Tests: `a_note_is_trimmed_and_limited_by_its_characters`, `only_a_candidate_writes_its_note_until_the_count`, `a_candidates_note_is_kept_shown_and_changed_by_the_candidate`, `a_muted_player_writes_no_note`, `a_nomination_with_a_note_too_long_names_nobody`, `a_candidates_note_is_kept_changed_until_the_count_and_limited`, `a_candidate_shows_its_note`. The settings of the rules are the defaults in `election.rs`.

Official since 7.0.0: every nation elects its king. The number is out of order because it was added last.

**Files:** create `crates/ro-game/src/world/ranking/election.rs`, `crates/ro-db/src/repo/king_election.rs`, `crates/ro-social/src/clan/king.rs`. Migration: P21–P23.

**Produces:** `Election::{phase(now), nominate(by, candidate), vote(account, voter, candidate), count()}`; `ElectionPhase::{Nomination, Voting, Counting, Reign}`.

**Consumes:** the clan and season boards of Task 25, `KingTitles` of Task 26, premium and clan level, the clan socket router and `SocketIdentity` (Phase 6 T5, T11).

**Rows:** none in the catalog today. Task 1 adds the clan socket events of RE 7-29: `kingdom` (client), `king-message` and `kingdom-system` (server).

- [ ] Cycle, all settings: 1 day of nomination, 1 day of voting, a short count (our own default 10 min, guessed), then the reign; a month from one king to the next, the candidates on the 13th, the votes on the 14th, the new king on the 15th (K279; official forum post F 19669 of 15 Sep 2024; PN 7.0.0 of 2023 had 15 days), at the hour the first election began, in the server's time. The old king stays until the count is done. The hour of the first start is 21:00 Turkish time (guessed); the operator starts the first cycle. Tests: `the_cycle_is_monthly_from_the_thirteenth`, `a_long_stop_skips_elections_that_could_take_no_candidate`, `restart_during_the_vote_keeps_the_phase`, `old_king_reigns_until_the_count`.
- [ ] Nomination by the leader of one of the first clans of the ranking (how many: a setting; unset, the repository's default, every clan leader may), for the leader or a member. The conditions of a candidate (clan level, level, battle points, premium) are settings; a guide gives values (local file `03-king-election-rules.csv`), the repository's default is that of a voter, `guessed`. One per clan. Tests: one per refusal, `a_clan_has_one_candidate`.
- [ ] Vote: level 80 (official, PN 9.3.1); a premium whose official shop text names the vote (all but Elite); battle points and season points are settings, 0 by default (a guide gives values, same local file); own nation; once per account (U14); final (guessed). The insert into `king_vote` decides, not a counter in memory. Tests: one per refusal, `second_vote_changes_nothing`, `two_characters_of_an_account_vote_once`.
- [ ] Count: one transaction sets the winner, closes the election, opens the next and writes the king's title, conditional on `closed_at IS NULL`. Equal votes: more battle points win (guessed). No candidate or no vote: the throne is empty until the next cycle. A candidate who was deleted or left the nation cannot win. Tests: `count_runs_once`, `titles_end_with_the_reign`, `equal_votes_are_decided`, `no_candidate_leaves_the_throne_empty`.
- [ ] The Kingdom window (RE 7-29). **Built are nomination, vote, the candidate's note (K258 (1)), the lists they need and giving or taking a title**; `options`, `buffs`, `logs`, `send_gold`, `notice` and `tax` are refused with a message until their contents are known. A later note of the peer says the window only shows replicated game state and uses no socket; 7-29 read the emits. That contradiction is with the peer. Requests are `kingdom` with `action`: `applicant` (list), `join` with `member_id` and `note` (nomination), `vote` with `member_id`, `applicant_note`, `kingdoms`, `options`, `titles`, `buffs`, `logs`, and `manage` with `do`: `add_title`, `remove_title`, `buff_active`, `send_gold`, `notice`, `tax`. The reply on `king-message` repeats `action` and `self`, which route it; refusals carry `message` and `type`. The names in a list row are known (name, clan, class, level, points, votes and percent, times, note, status); how lists are wrapped is not: guessed, read from the client by the peer and tried on our own client. The server takes the sender from `SocketIdentity`, never from the message. Tests: `reply_repeats_action_and_self`, `vote_message_reaches_the_election`, `a_member_cannot_manage`, `unknown_action_is_refused`.
- [ ] The king's bonus events use `buffs` and `buff_active`: each has a price, a length and a range for the percentage. The numbers come from the server and are not public; the kind is free text for the client; the official five are experience, gold, battle points, gathering and crafting (RE 7-29, corrected). So the list is answered empty and `buff_active` is refused. The treasury is filled by a tax the king sets and spent by `send_gold` and the bonuses; rate bounds and formula are unknown. No treasury is built and no gold is created: `tax` and `send_gold` are refused with a message. Gap row G-P7-11. Test: `king_cannot_create_gold`.
- [ ] Operator commands `king start-election <nation>`, `king set <nation> <character>`, `king status`, logged.

### 7G Daily systems

### Task 27: Daily sign-in

**Files:** create `crates/ro-game/src/daily/{mod,sign_in}.rs`, `crates/ro-content/src/sign_in.rs`, `crates/ro-db/src/repo/sign_in.rs`. Migration: P3–P5.

**Rows (4):** `rpc:SocialSystemComponent_C.Server_GetDailySignInRewardData`, `…Server_GetDailySignInRewardItem`, `…Client_UpdateSequentialDetails`, `…Client_GetDailySignInRewardItemResult`.

- [ ] Content: the 28 rewards of the official capture, `docs/phase-7/sign-in-rewards.csv` (K217), with exact item ids, `Duration` and `ExpirationTime` in minutes. No item is left for the operator to pick. "Not tradable" is the official text, but the captured flag is 0: the flag goes out as captured, the trade is refused on the server (guessed). Whether the list depends on the class is not proven (day 11 is a Rogue armour): gap row G-P7-15. After day 28 the event ends; the operator starts a new cycle with a new hash, as the official patches do. Tests: `list_has_28_days`, `every_reward_is_a_known_item`.
- [ ] Days 7 and 14 give a Magic Puppet (810413000). The captured `Duration` 1 means one piece (K217 (5)): using it adds the 7 hours of its item row to the ROW Assistant balance (Phase 4 Task 33). What the client shows for it is open: the peer withdrew "1 Hour" (`docs/phase-7/re-daily.md`). Test: `gifted_magic_puppet_adds_seven_hours`.
- [ ] The answer to `Server_GetDailySignInRewardData` equals the capture bit for bit for a character that has claimed nothing (golden fixture rows 44 to 46; decoded in `docs/phase-7/re-daily.md`). Test: `first_answer_matches_the_capture`.
- [ ] **When the window opens** (K217, RE 7-30). The client opens it at **every** `Client_UpdateSequentialDetails`, without a condition, so the server alone decides. The client asks by itself at the entry into the game, and the main menu button sends the same request.
  - The request of a fresh entry and every later one from the menu are answered. No event running: no answer to the entry, 101 for a claim.
  - The server sends the record on its own only after a claim and for a second character (next line). The daily reset does not send it: the window must not jump open in the middle of a fight.
  - A zone or channel change does not open it: the client asks by itself only once per running client (`MMOInstance.TutorialDailyReward`, RE 7-31). Nothing is needed for that.
  - **Second character without closing the client:** the flag survives, so the client probably does not ask again (RE 7-31 did not check a reset of it). The gifts are per account (K250) and the window opens on every fresh entry (K217), so the server sends the record itself when a character enters from the character list and no request has come within 5 s of the entry (guessed setting). A transfer is not such an entry. Checked in the game with two characters.
  - Tests: `fresh_entry_is_answered`, `menu_request_is_answered`, `daily_reset_sends_nothing`, `zone_change_sends_nothing`, `second_character_gets_the_record_once`, `a_request_in_time_is_not_answered_twice`.
- [ ] Fields (RE 7-30): `DailyRewardIndex` is shown as the number of gifts received; `LastDailyRewardTime` is date-time ticks (0 = none; UTC, guessed); `StatusFlag` 0 locked, 1 obtainable, 2 taken. `TransactionCode`, `ObtainTime` and `ObtainableTime` are not read by the client and stay 0 as captured. `ExpirationTime` goes out as captured; the client reads it as minutes too (43200 = 30 days, RE 7-30 corrected). The server deletes by minutes. Test: `index_counts_received_gifts`.
- [ ] A claim names the gift by its **0-based index**: `RewardID` 0 is day 1. A gift already taken gets 106, the next gift on the same day 103, any other index 102. The result record only writes a line in the client's log, so after a successful claim the server sends the result and then a fresh `Client_UpdateSequentialDetails`, both after the commit. Tests: `reward_id_zero_is_day_one`, `next_gift_on_the_same_day_gives_103`, `claim_is_followed_by_fresh_details`, `refused_claim_sends_only_the_result`.
- [ ] Note (G-P7-12, closed): the tab `new_account_rewards` does nothing in this build; no record fills it and its buttons have no effect (RE 7-35). Nothing is built for it.
- [ ] One claim a day, in order; one click takes one gift (K217); a missed day does not lose the place and gives no extra gift later (K217 (4)). Flags: Locked, Obtaniable, Completed. The day is the daily reset's, 22:00 Turkish time (K219 (5)). **Per account (K250, replaces K217 (3)):** one gift a day into the bag of the character that takes it; two characters or sessions at one moment get one.
- [ ] Answers use the client's own codes: 101 no event, 102 wrong index, 103 too early, 104 busy, 105 no space, 106 already taken, 110 too many requests. Unlike event rewards, a full bag refuses with 105 and the claim stays open. Reason `EGiveItemType::DailySignInReward`.
- [ ] Tests: `claim_twice_the_same_day_gives_106`, `missed_days_keep_the_place`, `ten_missed_days_still_give_one_gift`, `next_day_starts_at_22_turkish_time`, `full_bag_gives_105_and_keeps_the_claim`, `two_sessions_claim_once`, `new_event_hash_starts_again`.

### Task 28: Spin board

- **Written (unbuilt, 2026-12-23):** the wheel of 5,000,000 gold (number 5, content/0543), one spin per request in one transaction with its count, and the clan socket (`ro-social` `clan/games.rs`, `ro-server` `games.rs`). Wheels that cost keys, experience or points are not served.

**Files:** create `crates/ro-game/src/daily/spin_board.rs`, `crates/ro-content/src/spin_board.rs`, `crates/ro-social/src/clan/spin.rs`; import of Task 2's assets. Migration: P6.

**Rows (4):** `rpc:SocialSystemComponent_C.Server_GetSpinboardGroups`, `…Client_GetSpinboardGroups`, `…Client_SpinBoardSuccessResult`, `…Client_SpinBoardFailResult`.

- [ ] Import the three groups of the client with price type, price, weight, premium flag and items with their drop rate. The operator can switch a group off. Compared with the official coin spin: 5,000,000 gold a spin (50,000,000 for 10), level 80. The client's own price stands; a difference is reported.
- [ ] G-P4-77: the Spin Coin Keys (web shop products 320 and 322) belong to the shop's own wheel. Decide here whether they go on sale; Watcher (548) stays off sale, the client has no such item.
- [ ] Daily limit: 50 spins (the newest official text: 5 purchases of 10; an older one says 20), per character (guessed), by the daily reset. The count is raised in the transaction of the price, conditional on the limit; a spin of 10 counts 10. Tests: `spin_fifty_one_is_refused`, `limit_and_price_move_together`, `limit_starts_again_next_day`, `below_level_80_is_refused`.
- [ ] The chances are not public; the drop rates of the client's assets are used. The 12 rewards of PN 11.0.4 (`08-spin-rewards.csv`) are a check of the items.
- [ ] The spin (RE 7-22) runs over the clan socket: `spin` with `action` `games` (list), `balance`, `play` with `id`, `history` with `game_id`. The reply is `spin-message`, routed by the same `action`; a refusal carries `message` and `type`. A reward has `item_id`, `icon_id`, `reward_qty`, `EXP`, `RENTAL`, `DURATION`, `FLAG`. How lists, balance and history are wrapped is guessed; the peer reads it from the client's window code (not from a recording), and it is tried on our own client. `play` follows the path of rule 12. Tests: `play_answers_the_drawn_item`, `socket_spin_during_a_transfer_is_refused`, `unknown_wheel_is_refused`, `history_shows_own_spins_only`.
- [ ] The native board is a second system (RE 7-32): `Server_GetSpinboardGroups` comes only from a GM page of the client and is answered with the imported groups. That board plays its animation without asking the server, and no request for a spin was found. `Client_SpinBoardSuccessResult` and `…FailResult` are not built: without a sender or a captured byte there is nothing to prove (R-PROTO-8). Frame only; what the confirm button sends is with the peer. Players spin over the socket. That the socket's wheels use the same groups is guessed. Test: `board_list_equals_the_imported_groups`.
- [ ] A full bag refuses before the price: a spin of ten needs ten free slots and the weight of the group's heaviest results. Test: `spin_of_ten_needs_ten_slots`.
- [ ] The history is read from `game.economy_log` (reason `SpinBoardEvent`), the last 50 (guessed); no table for it.
- [ ] Price and item in one transaction. Gold and rise cash through their existing paths; experience and battle points through `PointChange`. Experience as a price never lowers the level. Reasons `SpinBoardEvent` on both sides. Tests: `spin_takes_the_price_once`, `refused_spin_shows_no_item`, `weights_follow_the_table` (exact counts with a seeded generator), `spin_needs_free_weight`, `experience_price_keeps_the_level`.

### Task 29: Bingo

**Files:** create `crates/ro-game/src/daily/bingo.rs`, `crates/ro-content/src/bingo.rs`, `crates/ro-db/src/repo/bingo.rs`. Migration: P7, P8.

**Rows (4):** `rpc:MMOPlayerController_C.Server_GetBingoTicketInformation`, `…Server_RegisterBingoNumberCoupon`, `…Server_BuyDrawTicketAfterBingo`, `rpc:SocialSystemComponent_C.Client_GetBingoTicketData`.

- **Recorded 2026-12-22** ([evidence](../../phase-7/new-year-official-20261222.md)): the answer to `Server_GetBingoTicketInformation` in full: status, return code, a colour, three rows of nine cells with five numbers, a time per number and per row, three rewards (800021000, 800022000, 800023000, one of each, 10 uses). The number of a chip 800655000 is in the item (`Duration` 86, flag 10, ends after 60 days; inferred). Still open: the answer to a registered number, what each full row gives.
- [ ] New Year event only (official), with the dates of U16. **The numbers drop from the Snowman**: 10 %, with a Farm premium 20 %, not tradable, as an extra line of the normal loot while the event runs (`bingo_number_source`). The client has 92 pictures, `Bingo_00000000` to `…90` and `…100`, and the export has **one** item per year, not one per number: "Bingo Chips" 800651000 to 800654000; a recorded Snowman box held 800655000, the next one (**corrected 2026-12-22, patch 17.0.0**). So the number is kept by the server or in the item; which one needs the new build. The Snowman's template and places come from the public event table; if they are not named, the operator places a spawn group. Tests: `snowman_drops_numbers_only_in_the_event`, `farm_premium_doubles_the_chance`.
- [ ] A ticket with three rows is made on the first request of an event and stays; one per account (official). A coupon item marks its number; the coupon is removed and the number stored in one transaction. The wire (RE 7-23): three rows, each a list of numbers of free length with the time each was registered, a row's reward time, a status flag, `EBingoRetCodeFromNodeServer` (11, 12, 13 = the reward of row 1, 2, 3; 17 row not complete; 18 already bought). A row has 9 columns and 5 numbers; column n holds (n−1)·10+1 to n·10, so 1 to 90 (official card of patch 17.0.0, picture 37; the column rule is read from that one card). Card, rows and purchase are built and tested with fixture items; only the real coupon ids wait. Test: `return_code_names_the_paid_row`.
- [ ] A full row pays its reward once (`RewardClaim::BingoRow`, reason `BingoReward`); with a full bag it waits as a pending reward. After all rows the player may buy the 30-day Regalia for 100,000,000 gold, once (official; the client calls it a draw ticket). Tests: `coupon_marks_one_number`, `number_not_on_the_ticket_keeps_the_coupon`, `row_pays_once`, `draw_ticket_needs_a_full_ticket`.

### Task 30a: Lucky draw — rounds, tickets and the draw

**Files:** create `crates/ro-game/src/world/event/lucky_draw.rs`, `crates/ro-game/src/daily/lucky_draw.rs`, `crates/ro-db/src/repo/lucky_draw.rs`. Migration: P9, P10.

**Produces:** `LuckyDrawHandle::{open(session), close(session), details, hold(character, tickets) -> SeatHold, confirm(SeatHold), clean}`, used by the zone and by the Socket.IO service.

**Rows (11):** `rpc:SocialSystemComponent_C.GetLuckyDrawDetails`, `…Server_LuckyDrawOpen`, `…Server_LuckyDrawClose`, `…Server_LuckyDrawSession`, `…Server_LuckyDrawCleanSession`, `…Server_RegisterLuckyDrawEvent`, `…Client_SetLuckyDrawDetails`, `…Client_LuckyDrawResult`, `…Client_LuckyDrawInterplayResult`, `…Client_LuckyDrawRollingResult`, `…Client_UpdateClientTicketCount`.

- [ ] One round per run of event −7 (01:00, 14:30, 19:00, 21:00). The round state is in the director. A running round goes on after a restart with its tickets, and one whose time has passed is drawn at the boot (D7). **Each hour has its own `lucky_draw` row** with price, prizes, number of winners, limits and duration (official: they differ per draw; a price can be gold and items together), found by `schedule_number`; a schedule without a row opens no round and is named at boot. Start content: U10. Tests: `each_hour_opens_its_own_draw`, `schedule_without_a_draw_stays_closed`, `lucky_round_goes_on_after_a_restart`, `round_past_its_time_is_drawn_at_boot`.
- [ ] **Example of a real draw** (clan socket record of December 2026, `docs/phase-7/re-daily.md`): price 500,000 gold **and** 50 pieces of item 508210007; 70 reward entries, one item each; at least 1, at most 10,000 participants; `max_unique_user` 10, read as tickets per player (guessed). P9 can hold it: two cost lines, 70 reward groups. A least number of participants is a new column `minimum_participants` of P9; below it the round is refunded.
- [ ] 10 seconds between two tickets, a limit of tickets a player (a setting per draw; the official example of 2022 has 2, a guide gives another value) and 10,000 participants (official), per draw. A king title with the ticket rule adds one free ticket to a bought one, within the limit; it is not refunded. Tests: `second_ticket_within_ten_seconds_is_refused`, `the_ticket_rule_gives_one_free_ticket`.
- [ ] A ticket (rule 12): the director holds a seat, the player's instance pays, price and `lucky_draw_ticket` in one transaction, then the seat is confirmed; a hold ends after 10 s. Up to the maximum per player and in total. Gold in the cost table is the Coin item 900000000 and is taken as gold, never as a stored item. What was paid is kept with the ticket. Codes of `LuckyDrawResultType`. `Client_UpdateClientTicketCount` follows a ticket purchase and a draw. Tests: `ticket_limit_gives_5`, `full_round_gives_6`, `ticket_and_price_move_together`, `socket_and_rpc_join_at_once_take_one_price`, `ticket_count_follows_the_commit`.
- [ ] The draw: winners by ticket weight, without repetition, drawn once and stored as a `ClaimBatch`; the animation is sent after the commit. A round that is stopped gives back what was paid, once (`LuckyDrawCancelled`), as pending rows in the transaction that sets `refunded_at`, also after the operator changed the price. Tests: `winner_wins_once`, `restart_during_the_draw_does_not_draw_again`, `cancelled_round_refunds_once`, `refund_is_the_paid_price`.
- [ ] The participant list of the client has fields for the account id and a wallet address. They are sent empty: other players' identities do not leave the server. Test: `participant_list_has_no_account_data`.

### Task 30b: Lucky draw — the Socket.IO front

- **Written (unbuilt, 2026-12-23):** list, detail, participants, winners, joined and join; `lucky_joined` goes to every clan socket at most once a second. The history list and the unread fields stay out.

**Files:** replace the stub `crates/ro-social/src/subevent.rs`; add `ro-social/src/clan/lucky.rs`; `ro-server/src/wiring.rs`.

**Consumes:** `LuckyDrawHandle`, `SocketIdentity` (Phase 6 T5), the clan router (Phase 6 T11).

**Rows (11):** `socketio:subevent.c2s.sub_event_auth`, `…c2s.lucky_draw_open`, `…c2s.lucky_draw_close`, `…c2s.lucky_draw_session`, `…c2s.lucky_draw_clean_session`, `…s2c.sub_event_auth_result`, `…s2c.sub_event_list`, `…s2c.lucky_draw_open_reply`, `…s2c.lucky_draw_close_reply`, `…s2c.lucky_draw_session_reply`, `…s2c.lucky_draw_clean_reply`.

- [ ] The service checks the session it is given; a wrong one gets a refusal and no list. The stub's echo of the client's keys is removed. Zone and clan socket show the same round. Tests: `subevent_refuses_an_unknown_session`, `socket_and_zone_show_the_same_round`.
- [ ] **The windows use the clan socket.** The shapes were in the old records after all (`docs/phase-7/re-daily.md`, `re-events.md`; notes of the RE session, being merged):
  - Client `lucky`: `list` with `status` `active`; `detail`, `participants`, `winners` with `id`; `joined`; **`join`** with `id` and `items` (the required items; the client checks them first). The server reads the price from its own table, never from `items`.
  - Server `lucky-message`: `status` (`lucky_status`, `notify_type`), `list` (`results` = draws), `detail` (one draw and `total_ticket`), `participants` (`name`, `character_id`, `total`), `joined`, and the push `lucky_joined` (`active_lucky_id`, `current_joiner`, `max_joiner`, `results`).
  - A draw: `id`, `lucky_id`, `title`, `requirements` (`type` GOLD or ITEM, `item_id`, `quantity`), `rewards` (each a list of `ITEM_ID`, `COUNT`, `DURATION`, `EXP`, `FLAG`, `RENTAL`), joiner counts, `expiration`, `remaining_time`, `status`, `is_complete`, `kill_coin_schedule_id`.
  - Still open: the answer to `join` and the winners list. The peer reads both from the window code; until then they repeat `action` with `results`, guessed.
  - Tests: `list_detail_and_participants_match_the_record` (fixture with made-up names), `join_over_the_socket_takes_the_price_once`, `join_ignores_the_items_of_the_client`, `winners_have_no_account_data`.
- [ ] The separate service (RE 7-24): frame only. The session is checked, a valid one gets the catalog's guessed sign-in answer and an empty list, every other request is refused and logged (K219 (7)). No window of the client needs it. Test: `subevent_requests_are_refused_and_logged`.

### 7H Collection Race Plus

### Task 31: Collection Race Plus

- **Written (unbuilt, 2026-12-23):** the weekly hunting race (K233 (1), K247 (3), content/0544): `event/collection_race/hunt.rs`, `world/event/service/hunting.rs`, `instance/event/hunting.rs`. The client's own form (`CollectionRacePlus*`) has only its pure part and no scenario.

**Files:** create `crates/ro-game/src/event/collection_race/{mod,scenario,progress,reward}.rs`, `crates/ro-content/src/collection_race.rs`, `crates/ro-db/src/repo/collection_race.rs`. Migration: P16, P17.

**Produces:** `Scenario { id, window, professions, rules, rewards }`; `Progress::apply(RaceEvent::{Kill, Gather, Fish, Consume}, party_size) -> Option<ProgressChange>`.

**Rows (10):** `rpc:MMOPlayerController_C.Server_CollectionRacePlusGetStatusAll`, `…Server_CollectionRacePlusAcceptRequest`, `…Server_CollectionRacePlusComplete`; `rpc:ModularPlayerCharacter_C.SendClinetCollectionRacePlusAcceptResult`, `…SendClinetCollectionRacePlusCompleteResult`, `…SendClinetCollectionRacePlusPartyCountChange`, `…SendClinetUpdateCollectionRacePlusAll`, `…SendClinetUpdateCollectionRacePlusTask`, `…SendClinetUpdateCollectionRacePlusGather`, `…SendClinetUpdateCollectionRacePlusFish`.

- [ ] Every run is an `event_run` (K69) with a `collection_race_run`. The run goes on after a restart (D7). The director owns the run and the total of finished races; the counters live with the player and are written with the character save.
- [ ] Kills come from the same place as Phase 5's `quest::credit`, gathering from the hook of Phase 5 T15 (`Instance::gathered`, today a debug line: this task adds `Effect::Gathered` and raises it there). Phase 5 has no fishing hook: this task adds `on_fish_caught` to the Phase 4 fishing code and gives it to the quest system too. No second counter path. Test: `caught_fish_counts_for_the_race_and_the_quest`.
- [ ] The needed count follows the party size at the moment (solo, 2 to 8); a change of the party sends the new numbers and keeps the counter. Tests: `party_size_changes_the_target`, `kill_counts_for_members_in_range`, `counter_survives_a_logout`.
- [ ] Completion: all rules met, checked on the server; claim, counters and items in one transaction; the maximum number of winners is taken by a conditional update. A rate below 100 and pools are drawn once. Tests: `complete_without_progress_is_refused`, `complete_twice_pays_once`, `last_winner_place_goes_to_one`. With a full bag the reward waits as a pending reward.

### Task 37: The ROW Assistant on PvP maps (G-P4-134)

Moved out of Task 1, so that it has its own review.

**Files:** modify `crates/ro-game/src/helper/`.

- [ ] (Built ahead in Phase 8, P9-185, `crates/ro-game/src/helper/rules.rs`, but for the Death Valley centre, open in G-P4-134.) The official rules: on PvP maps and in Death Valley the assistant stops below 50 % HP and on damage from the other nation, and cannot start in the centre; no crafting while it runs. First the peer reads whether the client enforces them; what is the server's is built here. Tests: `assistant_stops_below_half_health_on_a_pvp_map`, `assistant_stops_when_the_other_nation_hits`, `no_craft_while_the_assistant_runs`.
- [ ] Result codes are `ECollectionRacePlusResultCode` for accept and complete: up to 14 who may take part and in which state, 15 to 20 what is missing (RE 7-25). The element of the `rewards` array comes from the SDK dump (Task 1). Kills are counted in the bucket of the party's size at the kill, by the server; that members in range share a kill is our reading (guessed). Tests: one per code we use. The asset `Dorion_Kill_Basic` (Task 2) is the model of the first scenario (G-P7-07).

---

### Task 38: The procs of worn sets (carried from Phase 4, P4-C15)

**Source:** Phase 4 Task 38b and the skill matrix, which gives these rows to Phase 7: 38 skills that worn sets fire (35 on Mage and Priest pages, such as the Red Dragon pieces and the accessory passives; 3 more, which 57 set rows name) and 13 kinds of buff (`BuffType` 236 to 251 without 244 and 248). Until this scan no task named them.

**Files:** `crates/ro-game/src/{equipment,buff,combat}/`; tests `ro-game::set_procs`.

- [ ] The triggers run from the damage bodies: at low HP, when hit, when hitting; chances and the 45 s wait are ported. A proc takes no item: three rows name the Golden Bar as theirs.
- [ ] Effects by their texts: doubled healing, reflection, cleared cooldowns, HP or defence when hit, a blocked basic attack, half damage at full HP, a cure of the party (Phase 6 supplies it), damage as a percent of the maximum HP near the wearer (`DirectType` 51, with G-P3-130). Each value is `guessed` where no source names it.
- [ ] Tests red, one for each kind; the skill matrix rows become `tested`. Gate, commit.

## Carried by the Phase 4 closing scan (2026-12-23, K215)

Task 1 works through this list; where each line comes from: [`docs/phase-4/closing-scan.md`](../../phase-4/closing-scan.md).

| Id | What is carried | Task here |
|---|---|---|
| P4-C15 | The procs of worn sets; Red Dragon Breath (a proc on damage received) is one of them (play audit 2026-12-24) | T38, above |
| P4-C16 | **Monsters' turns that Phase 4 holds back:** 112 rows of `npc_agree_mode` with an open column or no wait, the health stages (Thalgor's four debuffs), 132 summons, 25 flights, 7 summons at a death, 5 calls for help. The calls `MultiCastAgreeAlanSkill`, `MultiCastAgreModePlayAnim` and `AIFlyAtack` are served by Phase 4's skill batch already | T13 |
| P4-C17 | The marks on the ground before an area: `MultiCastAlanEmiter` (9 skills) and `MultiCastAlanNiagra` (5). Without them a player sees no warning | T13, with the peer's answer |
| P4-C18 | 43 proposals for the skills of field monsters are stored switched off (K243 (1)); each is switched on by evidence. Spider Queen's stun (3 s, up to 10 players, wait 0 to 20 s) may come back to back: a question for the user, **answered by K302 (3)**: not back to back, a wait between two stuns, `guessed` until a recording | T13, T21 |
| P4-C19 | The unlock of quest skills is not asked in the death match and the snow war; the mount race's skills need no item | T17, T18 |
| P4-C20 | The Present (385155000): one draw that may be empty, or independent draws; and a premium factor for chests, which our chest opening does not have (`loot/chest.rs`). The table stands in `docs/research/web/tables/12-new-year-2027-drops.csv` | T6 (New Year), T7 |
| P4-C38 | Server-wide event state: `game.event_state.zone_id` is nullable, NULL is the whole server (a server-wide bonus rate and every other whole-server state); zone 0 is dropped (K289); written on the Phase 7 side | T24 |

## Carried by the Phase 6 close audit (2026-12-26, P9-402 to P9-448)

The audit rows are in [`docs/phase-9/open-list.md`](../../phase-9/open-list.md) (phase-4-item e8604602b); the controller assigned these five to this phase.

| Id | Audit | What is carried | Task here |
|---|---|---|---|
| P9-405 | A-1 | The party target was built otherwise than Phase 6's plan says (an echo inside one instance, not `PartyCommand::SetTarget` through World). **Decided by K353 (1):** it stays a same-instance echo; the plan's two tests are dropped, and no World-side state is built | closed (K353) |
| P9-406 | A-2 | Party warps across instances. **Closed by K357 (4)** (the user's official play): a member that moves to another zone or channel leaves the party, so every member plays in the caster's instance and the party warps act only there; nothing is built across instances | closed (K357) |
| P9-407 | A-3, D-6 | Phase 6 Task 1's `docs/phase-6/carry-in.md` was never written, and the vacuum guard `no_skill_waits_for_party_or_clan` does not exist: a new party or clan skill row left waiting fails nothing | T1 |
| P9-413 | A-9 | Three tests of Phase 6's plan have no equivalent (T5 `a_changed_clan_checks_the_binding_again`, T6 `a_member_leaving_during_the_pickup_is_paid`, and the third the row names) | T1 |
| P9-415 | B-2 | Forming or ending an alliance is not refused while a castle war runs (Phase 6 T13's stubbed war check was never written): a war-state hook in `ask_ally`, `answer_ally` and the alliance's end | T23a |

## Exit

### Task 32: E2E on the real client

- [ ] The controller prepares a build, enables one event at a time and tells the user what to do (the list below). Every step has a result in the gate report.

**In-game test list.** Only what the client can reach. Two accounts are needed where two players are named; "GM" means the controller starts it.

1. **Event list.** Enter Dorion, open the event window. The running events and their remaining time are listed.
2. **Solo dungeon.** Level 80 with a premium; GM opens the cave if the key is not known yet. Open the dungeon window, choose Svaland, easy. The window shows one entry left. Enter, kill everything, the boss appears once, kill it. You come back to the place you left. No entry is left, also for a second character of the account.
3. **Leave and return.** GM gives the entry back. Enter again, close the game, log in: you are in the same dungeon. Leave it: you are in the old place.
4. **Limit.** Use all entries: the next one is refused with a message. After 12:00 Turkish time they are back.
5. **Full bag.** End an event with a full bag. Make room: the reward arrives, once.
6. **Kaleb and Svaland (K205).** Walk past a group: they stay calm. Hit one: its group comes.
7. **Group dungeon.** GM lowers the minimum from 8 to 2. Two players in a party enter Kaleb together; one leaves; the other can go on.
8. **Duel.** Two players with room in the bag: propose, accept, stake gold, fight. The loser does not die, the gold moves once. Repeat and log out during the fight: the one who left loses.
9. **Team event.** GM starts Crystal Fortress with a minimum of two. Both register, land in different teams, score, one wins. Both see the gift window. Leave two events early: the next three refuse you (start them one after another).
10. **Votes.** In the same room start a surrender vote and accept it. In another match one player stands still for a minute: the others are asked. If the player moves, nothing happens; if not and the others vote, the player is sent home.
11. **Death match.** Enter, choose a class, kill each other, see the board. Afterwards your own equipment is back.
12. **Mount race.** Run a lap; the rank changes when you overtake.
13. **World boss.** GM starts the time boss in the main channel. It is not in channel 2. It drops loot.
14. **Death Valley.** Monsters stand and fight (if Phase 5 opened them). Kill a player of the other nation; the ranking of the zone shows your points.
15. **Ranking and title.** Open the ranking. First place shows the icon above the head and the bonus in the character window. GM names a king; the king gives the Prince title: 150 more health.
16. **Daily sign-in.** Log in: the window opens by itself. Take today's gift: the next one is locked, "Received items" says 1. Close it, change the channel: it stays closed. Open it from the menu. Log out and in: it opens again, nothing can be taken. Tomorrow the next one is open.
17. **Spin board, bingo, lucky draw.** One spin takes the price and gives the shown item. A Snowman drops a number; it marks the card. One ticket, wait for the draw, the winner gets the item, also when offline.
18. **Collection race.** Accept, kill the monsters, watch the counter, finish, one reward.
19. **Castle war and Sevenfold.** GM starts each: the status is the same in two channels; two clans needed for the owner change.
20. (Narun Tower is tested in Phase 5.)
21. **Christmas.** GM starts the event: Santa stands in Dorion and gives his quest; after the event he is gone.
22. **Restart.** The controller restarts the server while somebody is in a dungeon: that player is in the old zone; the entry is used, a GM gives it back. Santa and a running collection race are still there.
23. **Broken connection.** In a team event pull the cable and come back within a minute: you go on and are paid at the end. In the next one stay away longer: you are in the old zone, without a reward.

Not in the list: Land of Despair (no map in the client). Clan buildings are tested in Phase 6.

### Task 33: Final review, acceptance, gate report

- [ ] Whole-branch review by area (core and rooms, dungeons, PvP, world events, daily and race, database and anti-dupe), one fix wave, one scoped re-review.
- [ ] Acceptance:
  - K112: every phase 7 row is `implemented` and tested; a row that waits for an open question is named in the report, not hidden; for a task without matrix rows (4a–4c, 11c, 21, 23b, 36) the report lists the tests that stand for it;
  - every reward path is proven single-use against the database: event run, pending, entry, stake, sign-in, spin, bingo, lucky draw, rank period, king election (one winner, one vote), collection race, castle tax; every price in points too;
  - restart test with open runs; 100 rooms opened and closed without a leak of instances, actor ids or slots;
  - tick time with 50 rooms, and with 500 players in the castle war, within the budget of the spec;
  - `-Scope all,full` green on the integration branch (`parity` is a scope of its own and waits for samples of Phase 3, not of this phase);
  - the in-game list done.
- [ ] The gate report: done, missing, to find, guessed values, tables added, next phase in short. Then stop for the user's word.

### Task 34: Closing scan (K215)

- [ ] `graphify update .`, `ro-codegen generate`, matrix and coverage documents updated.
- [ ] Scan for rows of phases 1 to 7 that are not implemented and tested, open gap rows, deferred tests and guessed values without a source.
- [ ] Enter each one into the Phase 8 plan as a step or task, or into the phase that owns it, and list them in the gate report. An empty list is stated as such.

---

## RE answers and what is still missing

The peer answered 7-01 to 7-35 on 2026-12-22 (`docs/phase-7/re-{events,daily,dungeons,titles}.md`, `docs/phase-4/re-monster-aggro.md`). All of it is static reading of the client: it proves what the client sends, shows and expects, not what the official server decides. The tasks above hold the results. This table lists only what is left.

**How gaps are closed now (user, 2026-12-22):** what is in TCP, HTTP or the sockets is answered by reverse engineering, not by a recording. A recording is only for what exists nowhere but on the official server.

### Stop list: fields whose meaning or type is not proven

R-PROTO-1 allows guessed values, not guessed fields. These are not sent before the peer has read them (the open rest of A7 in `docs/phase-4/RE-live-list.md`, parameter types of the RPCs of Phases 5 to 7):

| Field | Needed | Until then |
|---|---|---|
| `actor_ai_hp_turn_update`, the health turn (Task 13) | what the number counts | the record is not sent; 0 in the entry record, as captured |
| `ClinetPvPCommandModeStartUI.State` (Task 19) | the enum | not sent |
| `ReadyDecideClinetSend.Type` (Task 19) | the values | not sent |
| `Client_KingTitleChange.nTitleID` (Task 26) | the width | not sent; the game state shows the holder |
| `NextRankResetTime`, `NextRankRefreshTime` (Task 25) | Unix seconds or date-time ticks | 0 |
| `ClientEventStartNotify.RoomType`, `.Difficulty` (Task 6) | the enums and their width | **not sent; blocks the start notice of every room**, so this one is first |

### Questions to the peer

| No. | Question | Blocks |
|---|---|---|
| 7-36 | The stop list above, `ClientEventStartNotify` first | as listed |
| 7-37 | Kingdom window: 7-29 found `kingdom` emits, a later note says the window reads only replicated state. Which is right, and how are the replies wrapped? | Task 36 |
| 7-38 | Spin: what `WBP_SpinBoard`'s confirm button sends; containers of `spin-message` | Task 28 |
| 7-39 | Lucky draw: what the window reads from the answers to `join` and `winners` | Task 30b |
| 7-40 | Does the client itself stop the ROW Assistant on PvP maps, below half health, on damage, and while crafting? | Task 37 |

`playerAt` (Task 16, 1 row) has no Blueprint caller; only native reading could explain it.

### Needs the recording of the official game (agreed, K220 (2))

Network capture only; the game is not touched. The user has a list in plain words, and Task 1 works the results in. The hour of the second Sevenfold is on the list too (U1).

| What | From | Blocks |
|---|---|---|
| wire numbers of Blood Valley, Mage Tournament, Dark Valley War, Castle Defence War (`zoneChannelInfo`, event teleport) | 7-01 | opening these four zones |
| who gets the pool rewards at three match ends | 7-04 | nothing; settles a guess of Task 7 |
| the key of a key dungeon in the bag (bought from the Supply Merchant), the reset item | 7-34 | key dungeons and item reset (Task 10) |
| price, length and range of the king's bonuses, tax bounds | 7-29 | king's bonuses and treasury (Task 36) |
| a bingo number item | 7-23 | bingo drops (Task 29) |
| length of an activated clan bonus | 7-28 | activation (Phase 6 T12b) |
| pause limits, vote times, duel distance and countdown, window boss hours, the anger skill | 7-02, 7-12, 7-14, 7-15, 7-16 | nothing but the anger skill and the window bosses; settings with guessed values. The anger skill goes to the peer first |

Our own client settles some of it by sending a value and looking: the team ids and message styles (7-03), the wrapping of the socket replies.

### Not taken over

| Answer | Against | Kept |
|---|---|---|
| 7-17: other nation after 30 min (older text, PN 11.0.0) | official note 15.0.0: from minute 10 | official |
| 7-06: entries per character | official: per account | open: U2 |
| 7-04: the potion line (250 pieces) means "nothing" in most draws | all five lines have the same rate 2000; 250 is the number of pieces | equal weights |
| 7-05: `Foolish` has no bonus | a guide gives it a value (local file) | no bonus in the repository; the operator's local values file may bring one |
| 7-26: `clan-tickets` are support tickets | Phase 6 T2 sends them to the lucky draw | the answer; row moves to Phase 8 |
| 7-11: no client source for 750 | the asset's class default holds 750 | 1500 rules, 750 noted as the default |

Settled by Phase 6 (its R7): the client's My Orders box shows market entries only, so `market_claim` and `pending_reward` stay two stores.

## Questions for the user

Asked by the controller through AskUserQuestion, in batches of four. None blocks Wave 0. Every number asked here is a setting or content, so an answer can change later.

| No. | Question | Options | Recommendation |
|---|---|---|---|
| U1 | Which calendar events run by themselves at the start, and at which hours where our client and the official page differ (Lucky Draw 14:30 or 14:00, last Mount Race 06:00 or 03:00, second Sevenfold Saturday or Sunday 00:00)? | all / only the ones accepted in the game / none, GM starts them; client's hours / official page | each one after its live test; the client's hours, because its window shows them |
| U2 | Dungeon entries: does the count hold for the whole account or for each character? The official text says account; the client's own data and our approved table count per character. (The hour, 12:00, is decided: K226 (1).) | account / character | account, as the official text |
| U3 | A reward when the bag is full? (No public source.) | keep it and deliver later / drop it on the ground / lose it | keep it |
| U4 | Fewest players for a team event? (No public source.) | half of the full teams / 2 per team / full only | 2 per team while the server is small |
| U5 | Duel stake? (Public texts name gold only; the client offers items too.) | gold and items / gold only / none | gold and items, as the client offers |
| U10 | **Answered (K247 (1)), content/0543.** Lucky draw: price per draw? (Official examples: 10,000; 100,000 plus an item.) | rising over the day / one price for all | 14:30 10,000 gold, 19:00 100,000, 21:00 500,000, 01:00 10,000, gold only; prizes Royal, Elite and Gold Chest, the best at 21:00 |
| U11 | **Replaced by the weekly hunting race: prizes for the first three, 3, 2 and 1 Royal Chests (K233, K247 (3)).** First Collection Race scenario? | the client's Dorion example / own hunt / none | the Dorion example, one week, once per character |
| U13 | **Answered: the 1st at 22:00 (K247 (4)).** The season and the action points start again every month (official: by a maintenance in the first days, no fixed hour). The daily reset is now 22:00 Turkish time (K219 (5)); on which day and at which hour the month? | 1st at 22:00 / last day of the month at 22:00 / 1st at 00:00 / by hand after a maintenance | **1st at 22:00**, the same moment as the daily reset |
| U14 | **Answered: one per account (K247 (4)).** King's election: how many votes does a person have? (Not public.) | one per account / one per character | one per account; the conditions as in Task 36 |
| U15 | Party and clan fights with a stake: only the client's windows hint at them, no public rule exists. Build them on our own rules? They need a table and a change of the bag table's check | not now, refused with a message / yes, with our own rules | not now |
| U16 | New Year event: when do Santa, the Snowmen and the bingo run? | 15 December to 5 January / other dates / GM only | the first, Santa in Dorion; answered by patch 17.0.0: 17 December to 11 January, started by the operator |
| U17 | Castle owner's share of the Dorion tax? (The official text names both.) | 3 % / 5 %, of the collected tax | 3 % of the tax |
| U19 | What does a death cost inside a war event? (No public source.) Table D8 | nothing: no experience, no wear / as outside | nothing in war events; in dungeons as outside |

**Answered:** the hour of the dungeon entries, Lua for event flows, who is paid at the end, the split of the event tables (K226); U7 (K217), U18: the user records play of the official game before this phase (K220 (2)).

**Settled by public sources, no longer asked:** the number of dungeon entries, the leaving penalty of U4, the length and rewards of U7, U8 (spin board: client's groups, official limit), U9 (bingo: with the New Year event, numbers from Snowmen), U12 (castle war every two weeks), the king and the titles of U14. U6 was withdrawn earlier: Death Valley is Phase 5's U1. Narun Tower moved to Phase 5 T5c (K219 (2)), the clan buildings are Phase 6 T12b (K220 (3)).

---

## Coverage

### Rows: 135 of 135

| Task | Rows | Task | Rows | Task | Rows |
|---|---|---|---|---|---|
| 5 | 3 | 14 | 11 | 24 | 3 |
| 6 | 9 | 15 | 1 | 25 | 5 |
| 7 | 3 | 16 | 8 | 26 | 2 |
| 10 | 7 | 17 | 4 | 27 | 4 |
| 11a, 11b | 6 + 2 | 18 | 2 | 28 | 4 |
| – | – | 19 | 17 | 29 | 4 |
| 13 | 5 | 20 | 1 | 30a, 30b | 11 + 11 |
| | | 22, 23a | 1 + 1 | 31 | 10 |

This is the count of 2026-12-22 over the catalog with the re-tags of the unmerged Phase 4 branches laid over it. Task 1 counts again by script after they merge; new rows for clan socket events come on top.

How the number is made (before the 6 streaming rows went to Phase 5 T5c, which makes 135): 123 rows tagged phase 7, less 3 `NPC_C` copies (phase 8, K207 (1)), less `Client_AtanPlayerNotify` (Phase 6 T10), plus 7 ranking rows (K207 (2)), plus 17 Collection Race rows (K214 (4)) less their 7 `NPC_C` copies (phase 8), plus 5 rows that Phase 4 sends here: `ServerTradeReady`, `ReadyActivateClinetSend`, `ReadyDecideClinetSend`, `ClientExternalBonusInfo`, `Client_UpdateClientTicketCount`. Two `NPC_C` rows stay here because they are multicasts that every viewer receives: `MulticatCommandModeStop` and `sendPlayerDeathMatchInitPacket`. The four boss turn rows are `NPC_C`'s own.

### Gap rows

| Gap row | Task |
|---|---|
| G-P3-03 event actor templates (enum proven; 9 of 10 pairings guessed) | 11a |
| G-P3-04 boss hours, time boss 21001 | 21 |
| G-P3-34 special skill area | 2, 23c |
| G-P3-40 spawns by zone and channel | 8 |
| G-P3-50 scripted turns | 13 |
| G-P3-51 monster skills | Phase 4 T38c (K224) |
| G-P3-102, G-P6-04 point resets (daily and season) | 25 |
| G-P4-61 experience and battle points as a price | 7 |
| G-P4-80 `PawnAtack` trigger | 11b |
| G-P4-87 no mount refusal on the race map | 18 |
| G-P4-110 size of a fishing area | 2 |
| G-P4-77 Spin Coin Keys | 28 |
| G-P4-134 rules of the ROW Assistant | 37 |
| G-P4-12 tariff unit, zone flags | 23b |
| G-P4-04 `zone_bonus`: 0 or 100 normal | 24 |
| G-P4-27 no character holds a title | 26, 36 |
| G-P4-79 trade refusal in a duel or event | 14, 19 |
| G-P7-01 event ids, schedules, leads | 5 |
| G-P7-02 calendar days and hours | 5, 22 |
| G-P7-03 reward rates and scales | 7, 25 |
| G-P7-04 ban unit (events, not minutes), dungeon reset (12:00) | 10, 14 |
| G-P7-05 Dragon's Lair zone number (closed: 15500); four event zones open | 4a |
| G-P7-06 guessed module data | 15 |
| G-P7-07 collection race asset | 2, 31 |
| G-P7-08 disconnect and crash in a room | 4c, 5 |
| G-P7-09 death match skill bar (format known) | 17 |
| G-P7-10 sign-in and titles without a table; achievement titles without a source | 26, 27, 36 |
| G-P7-11 (new) king's bonus events and treasury: messages known, numbers unknown | 36 |
| G-P7-12 sign-in tab `new_account_rewards` (closed: does nothing in this build) | 27 |
| G-P7-13 (new) poison damage of Darkness Cavern; effect of destroyed field towers and monuments | 11a, 21 |
| G-P7-14 (new) `playerAt` and the native board's spin without a known sender | 16, 28 |
| G-P7-15 (new) does the sign-in list depend on the class? | 27 |
| G-P7-16 (new) frames without a rule source: stakes, Titan's Arena, arena, mage tournament, Snowball War, sub-event service | 11c, 14b, 15, 17, 30b |
| G-P8-11 (d), (e) social game state and component | 9 (Phase 8 only checks) |
| K205 aggression test | 11b, 32 |
| Phase 5 exceptions: 2 elite, 2 quests of Ayaz Ata in Sevenfold | 11a and 11c, 6 |

G-P3-140 (Death Valley) is Phase 5's (T6); Task 21 checks it.

### Self-review

- Every row of the phase is named in exactly one task; checked against the generated matrix by script on 2026-12-22.
- Every number is from a table, the client data, a decision, a named public source, or marked guessed. Large public tables are not typed in here; they come from `docs/research/web/tables/`.
- No address, person, e-mail or secret is in this document.
- Not decided here on purpose: the approval of P1–P24 (P26 and P27 are approved, P28 is not yet), the captures, the user's answers.
