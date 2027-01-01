# Guessed values of Phase 8

Values without an official source (R-PROTO-10). They are shown to the user before the first measured run.

| Value | Where | Why this value |
|---|---|---|
| `REFUSAL_LOG_INTERVAL` = 60 s | `crates/ro-game/src/refusal_log.rs` | one log line per connection and refused record in a minute; the repeats in between are counted (Task 2) |
| level `low` of the first five refused requests (c2s 0x33, `ServerChangeItem` twice, `NPC_C.ServerChangeItem_v2`, `UcusDurum`) | catalog key `refusal` | the severity they already had as `unexpected_message` (Phase 4 Tasks 13 and 35) |
| level `high` of the 41 `NPC_C` requests, `TeleportTest`, `bpf__RunOnServer__pf`, `Server_TestCraftingBonusSkill` | catalog key `refusal` | no path of the client sends them (Tasks 13 and 16) |
| level `medium` of the seven `ServerMove*` calls and `ServerToggleAILogging` | catalog key `refusal` | the engine has code that could send them, Rise does not use it (Tasks 15 and 16) |
| level `low` of `PlayerServerSetRotation`, `ServerSetRotation`, `serverSetMovementMode` and the four NFT requests without an answer | catalog key `refusal` | the client has the code, but its condition never holds with our server (Tasks 15 and 17) |
| mint result 2, "wallet not registered" | `ro_game::player::rpc_out::nft_mint_refused` | the code and its text are the client's; that it is our answer to every request is our choice (Task 17) |

## ROW Assistant rules (P9-185, G-P4-134)

The rules themselves are official (PN 5.0.4, 9.5.0, 11.0.0); what the player reads, and one reading, are not published.

| Value | Where | Why this value |
|---|---|---|
| "ROWA stopped: health below 50% on a PvP map." | `ro_game::helper::rules::TEXT_LOW_HEALTH` (s2c 0x83 `error_message`) | our text: the official one is not published |
| "ROWA stopped: attacked by the enemy nation." | `ro_game::helper::rules::TEXT_ENEMY_HIT` | our text (Death Valley, damage of the other nation) |
| "Please wait 10 seconds between starting and stopping ROWA." | `ro_game::helper::rules::TEXT_COOLDOWN` | our text for a start or stop within the official 10 s |
| craft refused while the assistant runs: code 1 (fact `udp.crafting.result.busy`) | `ro_game::craft::exchange::CraftRefusal::AssistantRuns` | the official answer is not published; "busy" is the code the client already gets for a player who may not craft now (its widget shows no text for it) |
| a "PvP map" is a zone whose row has `is_attack_other_nation` or `is_attack_same_nation` | `ro_game::helper::rules::is_pvp_map` | the patch note names no list of maps; these are the zones where players can fight |
| a start below half the health on a PvP map is not refused | `ro_game::helper::rules` | the note says it stops when the health falls below 50 %; it says nothing of a start |

## Event records: votes, Collection Race Plus, death match (Phase 9 group G2, K383)

The catalog marks each of these `guessed` (P9-496 and the moved Phase 7 rows); the RE notes are `docs/phase-7/re-events.md` 7-12, 7-25, 7-33 and `docs/phase-9/re-p7-batch-autoparty-kingtitle-collectionrace-deathmatch-trigger.md` Q4, Q7.

| Value | Where | Why this value |
|---|---|---|
| `Client_StartSurrenderVote.bIsStart`: 1 opens the window, 0 only counts anew | `ro_game::event::notice::EventCall::surrender_vote` | the name; what the window does with a 0 is not read |
| `Client_StartSurrenderVote.DurationTime` = the seconds left of the vote | `EventCall::surrender_vote` | RE 7-12 gives seconds, server-supplied; whole time or rest is not read |
| `Client_ChangeStateSurrenderVoteEnable.bState` = "not chosen yet", `SelectedChoice` -1 = none | `EventCall::surrender_choice` | RE 7-12 reads neither; the polarity and the -1 are ours |
| `Client_SurrenderVoteComplete.SurrenderedTeamId` 1 or 2 | `EventCall::surrender_ended` | the room seat's team numbers |
| `Server_ApplySurrenderVote.Choice` 1 = Yes, anything else No | `ro_game::zone::udp_join::events` | the button value is cast to an int; 1 for Yes is our reading |
| `Team_AFK_Vote.targetPlayerID` = the character id | `EventCall::inactive_vote` | the client only echoes it; the official id is not read |
| Collection Race Plus while no race runs: scenario 0 and `NotRunning` for an acceptance and a completion; no answer to the status request | `ro_game::event::collection_race::plus` | an empty status would draw an empty race (K387 (3) keeps it) |
| `CollectionRacePlusRewardItem`: `Rate` scale, `Duration` in hours, `Expiration` in Unix seconds, `Flag` as the item flag | catalog `structs.toml` | RE Q4 gives the names only; the answers send no item while no race runs |
| `sendDeathMatchReset.gender` / `sendPlayerDeathMatchInitPacket.gender`: 0 = male, 1 = female | `ro_game::event::free_for_all::character_swap::Sex::from_wire` | RE Q7: an int; the 0/1 convention is the RE reading |
| `sendPlayerDeathMatchInitPacket(JobID, gender)` is all the server sends after a choice | `ro_game::instance` (`deathmatch.rs`) | the client seats the character from its own `DeathMatchCharacterData`; the rest of the official sequence is recording-gated |
| `Update_DM_LeaderBoard`: `IsEventFinished` = the last board, the order first place first, `BattlePoints` = the match points, `PlayerID` = the character id | `deathmatch.rs`, catalog `LeaderBoard` | the SDK gives the names only |
| Collection Race Plus (K391 (1)): a completion clears the counters and the acceptance, so a player under its per-user limit accepts again | `ro_game::event::collection_race::race` | the client shows the accept button after a completion |
| Collection Race Plus: an item reward line comes true by its chance out of 10 000; one line of each pool is drawn, weighted by the lines' chances | `race::draw` | K391 (1) gives the scale; the draw is ours |
| Collection Race Plus: used-up items count with the needed number of a player alone | `race::targets_of` | the client's party columns of a consume target are not explained |
| Collection Race Plus: a use taken off a multi-use item counts as one used-up piece; every carried-out Consume transaction counts (a potion, food, a scroll, an arrow, a gate's or a repair's item, a revive stone, a reset item), an Exchange's payment does not | `instance::event::collection_race::race_consumed` | `ConsumeRules` names the item only, not how it is used up |
| `CollectionRacePlusClientStatus.KillId` = the first kill rule of the scenario (0 without one) | `ro_game::event::collection_race::wire::status` | the name only; each counter carries its own rule |
| a pool reward is written as one `CollectionRacePlusReward` of type Pool with chance 10 000, an empty `Item` and its lines in `Items` | `wire::reward_rules` | RE Q4 gives the struct, not how a pool fills it |
| `SendClinetCollectionRacePlusPartyCountChange` is sent with the first counted kill after the party size changed | `ro_game::world::event::service` (`collection_race.rs`) | the client's trigger is not read; the service hears the party size with each counted deed |
| a kill counts for every player the kill gives experience to, in the bucket of its party size here | `ro_game::instance` (`event/collection_race.rs`) | plan Task 31: that members in range share a kill is our reading |
| a gathering counts the node's `ObjectDropID` as the scenario's `gathering_object_id` | `instance/gathering.rs` | the two numbers are taken as one |
| the counters of a race that changed are written together once a minute and at its end, and read back when it goes on after a restart (K393 (6)); a crash costs the last minute | `service/collection_race.rs` | K171: never per kill; the minute is ours, as the hunting race's |
| a reward's rental hours become the pending reward's `expiration_time` in minutes after the receipt | `service/collection_race.rs` | K391 (1) gives hours; the pending reward counts minutes below 10 000 000 |

## Login limits (Task 3)

One assumption makes every limit per address; `ro_login::LoginLimits::for_players` holds the factors, the configuration section `[limits]` the first four values.

| Value | Where | Why this value |
|---|---|---|
| `players_per_address` = 100 (N) | `[limits]` | the players behind one address of an internet cafe or a mobile carrier |
| `login_connections` = 2048 of each listener | `[limits]` | one address (4 N) never holds more than a fifth |
| `shop_connections` = 1536 | `[limits]` | 200 players with six browser connections each, and a quarter |
| `refusal_connections` = 64, 8 of one address | `[limits]`, `ro_login::config` | enough to answer the refused ones of a busy moment; more are closed |
| 4 N login and 6 N shop connections of one address | `for_players` | a login's requests; a browser's six connections (a real shop window is not counted yet) |
| N / 2 login connections of one address while three quarters of the places are taken | `for_players`, `places.rs` | forty players of a cafe still fit; about fifteen addresses are needed to fill the login |
| N failed logins of one address in 10 minutes | `throttle.rs` | one mistake for each player; above it, names known there and N / 10 others a minute still pass |
| N / 2 new accounts of one address in one hour | `throttle.rs` | forty new players of a cafe on the first day |
| N running logins of one address, N / 2 from 128 running ones on; 2 of one name | `throttle.rs` | half of the 256 waiting hashes |
| 5 free failures of a name at an address, then 1, 2, 4, 8, 15 minutes; forgotten after 1 hour | `throttle.rs` | a person who mistypes is not held back, a guesser is |
| a name is known at an address for 7 days | `throttle.rs` | a player who plays every week |
| more than 20 failing addresses of a name in 10 minutes: 2 s more for each answer | `throttle.rs` | slows a spread attack, locks nobody out |
| 65,536 sources and pairs, 16,384 names remembered | `throttle.rs` | some tens of MB at most (estimated) |
| 256 waiting password hashes | `ro_db::password::MAX_WAITING_HASHES` | under two seconds with eight permits at 50 ms a hash |
| one log line a minute for an address or a full listener | `REFUSED_LOG_INTERVAL` | |
| "Too many attempts. Please wait a few minutes and try again." | fact `http.refusal.login_wait` | our text; no official one is known |

## Network and UDP limits (Task 4)

N is `players_per_address` of `[limits]` (100). The measured rates of the official client are in [client-rates.md](client-rates.md).

| Value | Where | Why this value |
|---|---|---|
| 300 datagrams a second for one UDP link, 600 at once | `zone_endpoint_limits.udp_inbound` | the values of Phase 4 Task 20 (docs/phase-3/guessed-values.md) took the place of this phase's 240 and 240; the link is never closed for a flood, since the rate of a client that draws several hundred frames a second is not proven |
| 128 KiB a second, and at once | `udp_inbound.bytes_per_s` | the client asks for 100,000 bytes a second (NMT_Netspeed, captured) and holds itself to it; ten times the most measured (12,865) |
| 4 MiB of waiting received bunches of one connection | `udp_receive_bytes_per_connection` (L5) | the whole captured join, if every bunch waits, is under a sixty-fourth |
| 16 KiB of waiting received bunches while a link logs in | `LOGIN_RECEIVE_BYTES`, `udp_login.rs` | its two messages are 278 bytes; 4,096 links hold 64 MiB at most |
| 30 s from the UDP handshake to the answered login | `zone_endpoint_limits.udp_login_deadline_ms` | the captured clients need under a second; the engine's 360 s are for the loading of a level, which comes later |
| 512 control messages in one bunch | `MAX_MESSAGES_PER_BUNCH`, `ro-net-ue/src/conn.rs` | a client may report many failed channels at once; 65,536 fitted |
| 8 N new connections of one address at a side-service listener, and 8 N session lookups by clan sockets, in 10 s | `SocialConfig::rate` | twice what its players may hold |
| 30 s without taking a byte, then a side-service connection ends; 64 KiB of buffer before the upgrade | `ro-social/src/listener.rs` | as the login, with more patience for a game that hangs |
| 10 N requests of one address to the login API in 10 s | `LoginLimits::requests` | a login takes about eight |
| N shop pages with an unknown session of one address in 10 s | `LoginLimits::forged_sessions` | one for each player whose session ended |
| an eighth of World's queue for session lookups | `LOOKUP_PART`, `world/handle.rs` | the rest stays for logins, transfers and leaves |
| 4,096 UDP links in their login | `udp_max_pending` | every player of a full server at once; one address holds a fortieth |
| 2 N open zone TCP connections of one address; N while three quarters are taken | `source_gate.rs` | a client holds one, and two for a moment at a zone change |
| N new zone TCP connections, and N new UDP links, of one address in 10 s | `source_gate.rs` | all of them come back after a restart |
| N UDP links in their login of one address; N / 2 while crowded | `source_gate.rs` | a login takes under a second |
| 8 N RestartHandshakes to one address in 10 s | `source_gate.rs` | about 40 datagrams a second, and up to 200 ms until the answer arrives |
| 8,192 RestartHandshakes in 10 s in all (was 512 in 300 s) | catalog `HANDSHAKE_RESTART_MESSAGES_PER_PERIOD`, `..._PERIOD_S` | 5,000 clients at once; the answer is about as small as the request, so it is no use for a reflection; a short period ends a lock-out with the flood |
| 4 N connections of one address at a side-service listener; 2 N while crowded | `ro_social::CONNECTIONS_PER_PLAYER` | the most one client held at once (4, chat and auction, while it reconnected) |
| never more than a quarter of the places for one address | `PlaceLimits::shared` | for listeners with few places |
| 12,000 connections of each side-service listener in production | `social.max_connections` | 5,000 players with two sockets and a fifth to spare |
| 16,384 closed addresses, 65,536 sources remembered | `endpoint_udp.rs`, `source_gate.rs` | some MB at most (estimated) |
| 60 s between two log lines about the same violation or refusal | `VIOLATION_LOG_INTERVAL` | as Task 2 |
| 1,024 MiB of log a day | `log.max_mib_per_day` | the busiest development day at `debug` wrote 3.4 MB |

## Hostile input before the login (Task 34)

| Value | Where | Why this value |
|---|---|---|
| 16 KiB for a WebSocket message or frame of the side services | `ro_social::MAX_MESSAGE_BYTES` | the largest event the client sent in our records of the clan, chat and auction sockets is 112 bytes (`pazarItems`), the largest it could send a Say line with 200 ids (half of this); the library allows 64 MiB |
| no binary attachments | `ro-social/src/sio.rs` | no cataloged event has one |
| 20 chat events a second and socket, bursts of 60 | `chat::limit::INTAKE_RATE` | ten times the chat limit; only a flood reaches it |
| 64 options in a zone login string | `MAX_OPTIONS`, `ro-game/src/zone/options.rs` | the client writes about ten |
| one line a minute for each reason of a login refusal a stranger can repeat | `ro_util::source_places::RepeatedLines` | the interval of the connection limits (Task 3) |

## Monitoring (Task 6)

| Value | Where | Why this value |
|---|---|---|
| one latency mark per instance in 100 ms | `ro-game` `zone/latency.rs` | ten samples a second: enough for the slowest 1 in 100 over five minutes, nothing in the queues |
| the database is asked every 15 s and has 5 s | `ro-server` `monitor.rs` | seen within half a minute; 5 s is the pool's own wait |
| figures and histograms every 5 s | `ro-server` `monitor.rs` | below the 15 s of the reading program |
| buckets of the database, login, queue and sight histograms | `ro-server` `monitor.rs` | the limits L9 and L11 and the cap 128 are edges; those of the tick are the plan's |
| every threshold and waiting time of the alerts | `ops/monitoring/central/rules`, `loki-rules` | first values; the load run (Task 31) and the first weeks correct them |
| economy check every hour, margin of 100,000 log rows | `ops/systemd`, `scripts/db/economy-check.sh` | a trick is seen within the hour; far more rows than are written while a transaction is open |
| numbers 90 days, log lines 14 days | `ops/monitoring/central` | the log holds addresses of players, so not longer than needed to look something up |

## Violations (Task 19)

Why each kind stops where it does: [violation-policy.md](violation-policy.md). Nothing above `correct` happens at the opening and in the week after it (K240 (3)).

| Value | Where | Why this value |
|---|---|---|
| at most one violation a second counts for a rule | `violation_policy::CAUSE_GAP` | the client sends five positions a second; the shortest time between two corrections |
| 10 refused moves in 60 s: a warning; 20: a kick | `PolicySettings::default` | a client that ignores every correction is warned after 9 s and out after 19 s; one that is refused every 4 s for ever is only warned. The plan had 30 in 60 s, counted by the move |
| 10 malformed messages, or 10 floods, in 60 s: a warning | the same | an old client keeps sending the same wrong message |
| 3 violations in 60 s that only a changed client can cause: a kick | the same | the plan's value |
| 3 kicks in 24 h: the account goes on the GMs' list | the same | one bad evening is not a case |
| a crowd: 5 accounts and 10 % of an instance, or 10 accounts and 2 % of the server, within 5 minutes | `CrowdSettings` | rather too early than too late: the moves stay refused and corrected |
| 16,384 ledgers of absent accounts, 16 kicks each | `shelf.rs`, `ledger.rs` | our bound |
| 180 s without a first UDP link, then the player leaves | `missing_link.rs` | the time a lost link gets (`udp_idle_timeout_ms`) |
| which action each punishment type stops | `punished_action.rs` | from the names of `EPunishmentTypes`; the client only shows a text |
| refused moves do not count for 5 s after the entry, a server placement, a content reload that changed the player and a late tick | `instance/policy.rs` `MOVE_EXCUSE` | the client needs a moment to learn of it |
| a tick is late after 5 periods | `instance/policy.rs` `LATE_TICKS` | about 170 ms: moves pile up |
| 1 s between the last message and the leave of a kick | `TRANSFER_LEAVE_DELAY` | as at a zone change |
| World hears of one account and cause once a minute | `TELL_WORLD_EVERY` | often enough for a window of five minutes |
| 1,024 kicks wait for the database, each write is repeated for ten minutes | `kick_log.rs` | longer than the outage that empties the server |
| a GM gives at most 200 pieces of items within an hour | `gm/given.rs` | the plan's value; enough to help players, too few to move the economy |
| `/Teleport <name>` takes the GM to the player; `/LevelJump <level>` is the level itself | `gm/server_command.rs` | the usage text names neither |
| `AllSsid` kills everything of the kind in the GM's own channel | `instance/gm_orders.rs` | the smallest reach that fits its name |
| `iBagIndex` 0 and 1 are the two bag expansions; the GM gets the item and wears it | `gm/rpc.rs`, `gm/forward.rs` | the only caller loops over the index |
| the user card and the zone list as answers; premium users 0 %, no address | `gm/info.rs` | never captured |
| the content editor: 64 connections, 120 s for a request | `content_editor.rs`, `panel/editor/mod.rs` | a few GMs; a preview loads the whole content |
| an undo looks through at most 5,000 edits | `overrides/store.rs` | years of work of one GM |
| the lines a GM reads for a button that is not offered | `gm/not_offered.rs` | ours |
| the texts of the warning and before the kick | `violation_policy::notice`, `KICK_NOTICE` | ours |
| a side service's violation counts as `medium` of the game's kind (flood, malformed, unexpected) | `ro-server/src/side_violations.rs` | a chat socket is bound by its address (K128), so at most a warning, as for datagrams (P9-288) |
| 256 side-service reports wait for the wiring; one of a character, kind and check a second goes on; 4,096 remembered before the old are forgotten | `ro_social::REPORT_QUEUE`, `side_violations.rs` | ours; the rules count one cause a second anyway |
| the session of a GM, full or limited, is bound to the address of its login; loopback binds nothing and is never elsewhere | `world/session_home.rs` | ours (P9-288): a stolen key must not enter the game; K305 (1) names no network |

## GM edits (Task 22c)

| Value | Where | Why this value |
|---|---|---|
| 10 minutes in which a form without "Load" may not put another GM's old value back | `overrides::STALE_FORM_MS` | nobody works longer on one skill |
| the game's GM window: 16 calls may wait, five changes are named in a line | `gm_window.rs`, `QUEUE`, `NAMED_CHANGES` | a person clicks; the history has them all |
| 4,096 GM audit rows wait in one instance while the audit queue (1,024) is full; beyond them a row is only in the log (P9-590) | `ro_game::instance` `GM_AUDIT_WAITING` (`gm_panel.rs`) | a person clicks: this many waiting rows means the writer has stopped for long |
| a GM's session is compared with the stored authority every 30 s; a change written straight into the database ends it within that time (P9-620) | `ro_server::gm_authority` `GM_AUTHORITY_REFRESH` | one small query while a GM is online, none per call (K171) |
| auto-register (off by default) makes at most 100 accounts an hour over every address (P9-610) | `ro_login::throttle` `AUTO_REGISTERED_PER_HOUR` | rotating addresses cannot claim names without end; the per-address hour stays |
| a slowed name (tried from more than 20 addresses) has 30 tries in 10 minutes over every address, one login at a time (the one at a time is K397 (3)); the owner from an address it logged in from is not counted (P9-606) | `ro_login::throttle` `SLOWED_NAME_TRIES`, `SLOWED_NAME_WINDOW_MS` | K397 (3)'s example; a botnet gets 30 guesses in ten minutes instead of thousands |
| a client is told of one edited skill row in a tick | `udp_join/gm.rs`, `write_client_row` | a long list must not fill the reliable buffer |
| a client uses a skill row it is sent for its own display and checks | `Client_UpdateSkill…` | the reading of the peer (RE8-8); never seen in a capture |
| Exile Island: the time runs there only; the scroll stays; the way out is Lunaskar; a question at the gate every 2 s; a look after those who have not arrived every 5 s | `jail.rs` | [jail.md](jail.md) |
| `/playerinfo`: one look a second, a refused one counts | `instance/equipment_info.rs`, `LOOK_GAP` | the official server has a cooldown (reason 6), its length is not known; without one the command tells quickly who is on the map |
| `/playerinfo`: a picked player must be in sight, a typed name reaches over the map | `instance/equipment_info.rs` | the official server has a distance limit (reason 3), its length is not known; the patch notes say "on the same map". Another channel of the map does not count: the user's choice, K373 (3) (P8-PINFO-1; still guessed, the official reach is not known) |
| `/playerinfo`: a player in stealth and a GM in the GM mode are answered as "no such player"; the dead, stunned and busy get reason 1 | `instance/equipment_info.rs` | nobody is found by it; no reason of the client's list fits the second |
| `/playerinfo`: what each field means; gold and bag shown (K305 (2)), ranks 0, no item serials | `player/equipment_info.rs` | read from the names; the window has places for gold and bag, but whether the official server fills them is not known |
| a transfer code is worth 24 hours; five wrong ones wait an hour | `character_export::CODE_HOURS`, `panel/transfer.rs` | two people in two time zones; the code cannot be guessed anyway |
| a reason of at most 200 characters | `overrides::MAX_REASON_CHARS` | as `account_event.detail` |
| `weight` at most 1,000 | `overrides/table.rs` | the heaviest imported item weighs 320; a full inventory of full stacks must fit the weight sum |
| a skill's seconds at most 86,400 | `overrides/table.rs` | the longest imported one is 3,600 |
| costs, prices and requirements at least 0 | `overrides/table.rs` | no imported row is below; a negative cost would be a gift |
| the values of one target: `fHitRate` and `fEvadeRate` are `m_fTotalHitrate` and `m_fTotalEvasionrate`, `sDamage` `m_sTotalHit`, `sAC` `m_sTotalAc`, `iHPPoint` the HP now, `byFamily` and `byRank` the monster's family and rank, `Ssid` its NPC number (0 for a player) | `gm/target.rs` | read from the names; RE P9-024 shows the thunks only read the values and call the server's own function |
| a GM's values lie over one monster's stat row in memory until its body dies, before its buffs; never saved; a set on a player is refused with a line | `gm/target.rs`, `Npc::gm_values` | the plan's decision (Task 22); a player's values come from the recalc of its stats and items |
| bounds of a set: the two rates finite and above 0, attack and defence from 0, HP from 1 to the maximum, family and rank a byte, a resistance a short once rounded to a whole number | `gm/target.rs` | the Hungarian prefixes of the names (`by`, `s`); a hit chance divides by the evasion |
| `nAddAttackDamage` is added to the named player's `m_sTotalHit` until it leaves; 0 takes it away; below 0 is refused; `Client_GMAddAttackDamageEvent` echoes the name and the number | `gm/target.rs`, `Player::gm_added_attack` | read from the names; no body, capture or live read gives the official effect |
| `cheat_move` (`ClientCheatFly`, `ClientCheatGhost`, `ClientCheatWalk`) only for a full GM, from the admin API; no command of the client's chat sends it | `admin_commands`, `instance/gm_character.rs` | K240 (5), K131 (a full GM's moves are never pulled back); the client's command table has no fly command |

## Client reports, machines, captcha (Task 20)

| Value | Where | Why this value |
|---|---|---|
| 1,024 bytes of `AntiCheatMessageToServer` are looked at | `client_report::MAX_MESSAGE_BYTES` | ours |
| no report for 5 minutes is noted | `client_report::REPORT_DEADLINE` | an honest client sends one about every 60 s |
| 5 machines for each account; one id on more than 5 accounts is doubtful | `ro_db::MACHINES_PER_ACCOUNT`, `ro-server/src/hardware_log.rs` | the plan |
| an id of one repeated character names no machine | `hardware_id.rs` | what boards without a serial report |
| an answer before 2 s does not count | `captcha::FASTEST_ANSWER` | four digits are typed. The open time is no longer guessed: 60 s, official (guide F 17072, 2023-03-04, Phase 11; it was a guessed 120 s); the macro-report captcha 40 s, official (closed beta 1.6 patch notes, `captcha::MACRO_REPORT_DEADLINE`, P9-450) |
| the gathering captcha (official guide F 17072: after 50 gathered materials) counts a turn that gave an item as one material, whatever its pieces; the count lives in the stay only and starts again when the captcha is asked; while it waits a gathering request is refused with `BusyOrDead` (the client's `ForceLock` blocks the input meanwhile, RE A11 `docs/phase-11/re-p11-a11-captcha-kind4.md`, so only a changed client sends one; the code is ours); the turn that asks it ends the gathering; not asked while the assistant plays (patch notes 3.0.1) nor in Death Valley (6.0.0) | `captcha::GATHERED_FOR_CAPTCHA`, `instance::policy::captcha` (`gathered_for_captcha`), `instance::gathering` | the guide names the number only | a recorded official gathering of 50 materials |
| the client is told 90, in seconds | `captcha::TOLD_INTERVAL_S` | it reads the number nowhere |
| one report about the same player in 10 minutes, 10 reports in that time | `policy/player_report.rs` | the plan; ours |
| the upgrade captcha comes after every 50 upgrade attempts, a setting (`[items] upgrade_captcha_every`, 0 = off) | `upgrade::tally::DEFAULT_EVERY`, `config/*.toml` | official: patch note 2.0.8 "after every 50 upgrades", 3.0.0 "reduced to 50" from 100 (K324) |
| an attempt that drew its roll counts, in every window (anvil, accessories, relics and Nyra), success or failure; a preview, a refused request and the list of needs do not | `upgrade/tally.rs`, `instance/upgrade.rs` (`try_upgrade`) | decided by K328 (2026-12-25): the notes say "upgrades" and name no outcome or window |
| the attempt that reaches the number goes ahead and then opens the captcha; while it waits every upgrade request (the preview too) is refused with `UpgradeMacro` and takes nothing; solving it starts the count from 0 | `instance/upgrade.rs`, `instance/policy/captcha.rs` | guessed order; the refusal is Phase 8 Task 20's |
| an owed captcha that is not open (the player left with it open, or its time ran out) is opened again by the next upgrade request, which is refused | `instance/upgrade.rs` (`on_upgrade_rpc`) | ours: a relog must not skip it |
| an unsolved captcha is a detected macro: the player stays, its client is told `ClientZblock` once a stay, and its upgrades are refused with `UpgradeMacro` until it leaves (before: the session ended) | `instance/policy/captcha.rs` (`detect_macro`), `instance/upgrade.rs` | K363 (P9-450): the client's own lines "Macro has been detected. Item upgrade disabled." and the Z shortcut blocked (`docs/phase-9/re-k363-macro-captcha-anticheat-spymod-userinfo-spectator.md` 1); how long the official block lasts is ours |
| the server's list of a player's reporters (the copy of the client's own list, `captcha::ReportedBy`) starts again at each entry into an instance, while the client keeps its list for the whole game session; a report the client heard of before the entry is not counted, so the server may miss a captcha the client opens and count its answer as unasked | `captcha::ReportedBy`, `policy/player_report.rs` (`pass_report_on`) | P9-450: each report taken goes on to the reported client as `ClientReceiveMacroReporting`; the threshold of 5 different reporters (at once for a GM) is the client's own (`docs/phase-9/re-matrix86-mmoplayercontroller.md` #18), not guessed; `ReporterId` is the reporting character's id (K404 (1)); which of its two numbers a reporting client sends stays open (G-P8-62) |
| a clan PvP roster removal (`Server_ClanMemberRemoved`, R20: it expels nobody) by a player in a trade window (question or window, any kind) sends the partner `Client_UpdateAcceptedListTarget('', 101, 0, id, true)` | `instance/trade/mod.rs` (`tell_partner_member_removed`), `trade/wire.rs` (`member_removed`) | K403 (1), R15 (`docs/phase-9/re-m1-r8-r12-r15.md`): officially the body sends it to the caller's trade target; that our trade partner is that target is ours; the add path (`IsRemoved` false) of the trade-target flow is not built |
| every GM notice also goes to each player of the instance as `GlobalMessageClinet`, the text a source text with key `ServerAnnouncement`, the colour linear RGBA (1.0, 0.8, 0.0, 1.0) | `gm::global_message`, `instance/gm.rs` (`notice`) | K403 (4): announcements also go as the client's global message; no recording shows it, so moment, key and colour are ours; event announcements do not use it yet |
| the server's own check of the keys (kind 5) opens its window through the pawn's `ClientRandomMacroCaptcha()`; a GM's captcha of kind 5 keeps the controller's `OnClientRandomMacroCaptcha` | `instance/policy/captcha.rs` (`random_check`) | K403 (1): both twins open the same MacroProtection window of kind 5 (`docs/phase-9/re-matrix86-modularplayer-31-45.md` #36); which one the official server sends is not known |
| a carried-out bank move also sends its own record (`BankaToBankaMoveClinet` for a swap in the bank, `ClientBankaToInventory` for pieces between bank and inventory) with the same two slots as `SendClinetBankaIslem` | `item/bank/mod.rs` (`bank_move_record`), `item/notice/mod.rs` | K403 (1): the official bank handler sends `SendClinetBankaIslem` alone (`docs/phase-4/re-bank.md`); the client writes the same two slots again (`docs/phase-9/re-matrix86-modularplayer-31-45.md` #31, #33) |
| a shutting-down instance sends each client `ClientReturnToMainMenuWithTextReason` with "The server is shutting down." (key `ServerShuttingDown`), then the close reason | `zone/udp_join/close.rs` (`say_shutting_down`), `instance/api.rs` | K403 (1): no recording shows the official server sending it; the stock engine body returns the client to its main menu and does not read the text |
| the server's own macro captchas do not come while the player fishes (the fishing stance), a craft of its runs (`Server_CraftingStart` without its end) or its stall is open, nor anywhere in Death Valley (zone 6000), nor when a development server turned them off (K401 (3)): the check of the keys is not asked, and a report is not passed on as `ClientReceiveMacroReporting` (the client opens its macro-report captcha itself once five different players reported it, so the report is the only point the server decides); a GM's captcha and the upgrade captcha still come | `captcha::server_may_ask`, `instance/policy/captcha.rs` (`server_may_ask_now`), `policy/player_report.rs` (`pass_report_on`) | official (P9-450): patch notes 1.3.0 "Captcha will not come if you are in fishing, crafting or merchant mode.", 6.0.0 "Captcha sending has been disabled on the Death Valley Map." and "Only authorized GMs will be able to operate on this map"; the five reporters are official too (closed beta 1.6) and the client's own count (matrix-86 #18). Ours: reading fishing, crafting and merchant mode as the stance, the running craft and an open stall, and holding the report back as the way to keep the captcha away |
| a solved captcha lifts only what its own wait stopped; it never lifts the block of a detected macro, and it clears no suspicion | `instance/policy/captcha.rs` | K363: the client makes and checks the captcha itself (`MacroProtection_C`), so a pass is a weak signal |
| `/spy <name>` arms the watch with `ClientSpyMod(GMID)` = the GM's character id and a second `/spy` ends it with `ClientSpyMod(0)`; the watching GM, when it is in the instance, reads our line "A player you watch did not solve the macro check." when the watched player's captcha goes unsolved | `instance/policy/captcha.rs` (`gm_spy`, `detect_macro`), `gm/server_command.rs` | K368 (P9-452, `docs/phase-9/re-k368-spymod-body-and-build-identity.md`): the client's handler toggles a flag and stores the id; which id it expects and how the official server tells the GM are not known |
| `/ReLoadMagic` with either argument (1 server, 2 client) and the panel's `Server_SocialCommand_ReloadMagic` (its `ReloadType` not read) read the whole content again, not only the skill tables, and every instance tells its clients `ReloadMagicClinet` after every reload of the content (the admin `reload_content` and a GM edit included) | `ro-server` `gm_panel.rs` (`reload_magic`), `content_reload::reload`, `instance/content.rs` (`tell_reload_magic`) | K371: the user knows the command reads the skill tables again; what each argument picks and what the client reloads on `ReloadMagicClinet` are not known (RE) |
| the check of the keys (`KeyPressDetection`, `OnClientRandomMacroCaptcha`) comes after 2 hours of play, counted from the entry and from the last check; not while another captcha waits or the assistant plays | `captcha::RANDOM_EVERY`, `policy/captcha.rs` (`check_keys`), server wiring | K363 (P9-450): when the official server asks is not measured |
| the count is kept in memory: by the instance during the stay, by World per character after it (like the job change); a zone change and a new login keep it, a server restart clears it | `world/session.rs` (`upgrades`), `world/admission.rs` (`LeaveReporter::upgrades_counted`) | decided by K328 (2026-12-25); in memory by K171 (no database for it) |

## Session (Task 24)

| Value | Where | Why this value |
|---|---|---|
| `GameGlobalDate` is UTC+3, `GameGlobalDateUTC` UTC, `GameGlobalUnixTime` seconds | `rpc_out::server_times` | their names, and "Server Time UTC+3" in the client's windows |
| a premium marked active on another server is not active here (G-P4-55) | `ro_game::premium::Premiums::from_stored`, `PremiumEntry::works_on` | the client keeps a marked premium until it ends, but a premium bound to one server never works on another |

## Account web panel (Task 12)

| Value | Where | Why this value |
|---|---|---|
| a session ends after 30 minutes without a request, after 12 hours in any case; 5 of one account, 10,000 in all | `ro_login::panel::session` | a shared computer; memory |
| `connections` = 1024; one address half of its share at the login (200, 50 while crowded) | `[panel]`, `LoginLimits::for_panel` | a browser needs two |
| 32 password checks run or wait, 2 hash at once | `panel::CHECKS_AT_ONCE`, `wiring.rs` `PANEL_PERMITS` | a crowd there never slows the game's logins |
| 120 requests a minute and 4 at once for one account | `webshop/calls.rs` | as the shop |
| an open reset lapses after 7 days | `ro_db::seal_reset::OPEN_FOR` | nobody may leave a door open for ever |
| no reset within 7 days after a new account password | `ro_db::seal_reset::AFTER_PASSWORD_CHANGE` | who locks the owner out waits ten days, not three |
| the warning in the game: first after 6 s, then every 6 s until the client is in the world, at most 2 minutes | `ro-server/src/account_panel.rs` | the client loads its world first |
| a new account password has 6 to 64 characters | `panel::MIN_PASSWORD_CHARS`, `MAX_PASSWORD_BYTES` | 6: the client's own text (observed); 64: the catalog's bound of `/login` |
| K412 (2): a 2FA code counts one step (30 s) before and after the present one | `ro_db::totp::DRIFT_STEPS` | a phone's clock that is a little off and the seconds between reading and checking; RFC 6238 section 5.2 recommends at most one step |
| K412 (2): a 2FA code is taken once per account (the same or an older step is wrong); remembered in memory only | `ro_game::item::service::desk` `UsedCodes` | RFC 6238 section 5.2; a restart forgets it, but by then the step is over |
| K412 (2): five wrong codes of a pending 2FA secret an hour, then an hour's wait | `ro_login::panel::two_factor` (`transfer::WrongCodes`) | the transfer codes' limit; a pending secret protects nothing |
| K412 (2): wrong 2FA codes in the game and when switching it off count with wrong protection passwords (K198 (1) waits) | `desk::settle` | one count per account, as the seal password's |
| K412 (2): switching 2FA on ends the account's sessions of the game | `panel::two_factor::verify` | the next entry and every lock then use 2FA at once |
| K412 (2): setup and switching off ask the present account password; switching off also the current code | `panel::two_factor` | a session alone must not change how the items are locked |
| K412 (2): the chat lines of a 2FA lock ("Your item is protected with your 2FA code. For the next lock or unlock, wait for a new code.", "Wrong or already used 2FA code…", "Too many wrong item protection attempts…") and the panel's 2FA texts | `ro_game::item::service::protect` `done_text`, `refusal_text`; `panel::notice`, `panel::two_factor` | our own texts; the official ones are not recorded |
| K412 (2): the `otpauth://` issuer is the panel's host, the label the login name | `panel::two_factor::shown` | names no brand; tells two servers apart in the app |
| K414 (4): a login's 2FA code is taken within 5 minutes of `/login`; later, the session ends and the player logs in again | `ro_login::two_factor::CODE_WINDOW` | time to open the app and type the code twice |
| K414 (4): at most 10,000 logins wait for their code at once; a further login is refused (never let in), a waiting login is forgotten once its session token expired (once its code's time is over, when the token outlives the clock; auth-web-2) or once World ended its held session (a newer login of the account; auth-web-1, `docs/phase-11/guessed-values-b26.md`) | `two_factor::MOST_WAITING` | memory; forgetting never opens a session, which World only holds until `/security` released it (r2-gm-auth-1) |
| K414 (4): the login's wrong codes count only in the item lock's attempts (K198 (1)), no limit of their own | `handlers::security`, the seal desk | one count per account, wherever the code is typed |
| K414 (4): a 2FA switched off between `/login` and `/security` lets the login on | `handlers::security` | the account asks no code any more |
| K414 (4): the 2FA answer of `/login` carries no `security` key (the client shows the plain code field for any value but `mail`; a missing key reads as empty), and the texts `http.login.message_security`, `http.security.message`, `http.refusal.two_factor_*` | catalog `facts.toml`, `handlers::login` | the official value and texts are not recorded |
| K414 (4): `send_mail` is not served (no route known; our TOTP mails nothing) | — | RE names no route |
| K414 (3): a GM's switch-off of a player's 2FA takes the player's account name (any case) and a reason of 1 to 200 characters; it clears a 2FA that is on only (a pending setup stays); the editor page's texts | `ro_login::panel::editor::two_factor`, `ro_db` `gm_disable_two_factor` | our design; the official GM tool is not known |
| all texts of the panel and the warning | `ro_login::panel`, `RESET_WARNING` | ours |
| a protection-password change that lost a race against another session's is told "The item protection password was changed meanwhile. Nothing was changed. Try again." (Turkish: "Eşya koruma şifresi bu arada değişti. Hiçbir şey değiştirilmedi. Tekrar dene."), and the session stays | `ro_login::panel::notice` (`PanelFailure::SealChangedMeanwhile`) | our text (K374 (3)); the official panel's answer is not known |
| a mailed reset link works one hour, once; 3 mails to one account an hour; 10 reset requests and 20 wrong links of one address an hour; 10,000 links kept | `ro_login::panel::recovery` | time to open the mail; a mailbox is not flooded; a link cannot be guessed anyway (K308 (7)) |
| an e-mail address needs a dot in its domain, beside the table's own rule | `ro_login::panel::register::is_good_email` | a mail must reach it (K308 (8)) |
| the registration page is open by default; reset mails are logged only by default | `[panel] registration`, `mail` | K300 (4); no mail crate yet (K308 (7)) |

## Operations (Tasks 5 and 7)

| Value | Where | Why this value |
|---|---|---|
| 10 TCP connections for one player at the firewall, all at once and a twentieth of them a second; 65,536 sources | `ro-server/src/firewall.rs` | zone 2, chat and auction 4, clan 2, the login's; the players and datagrams come from `[limits]` and `[zone_endpoint_limits]` |
| 10 new SSH connections of one address in a minute | `firewall.rs` | a person needs one |
| 5 restarts in 10 minutes, then the service stays down | `ops/systemd/ro-server.service` | an endless crash loop hides its cause |
| 262,144 open files | the same | seven side-service listeners of 12,000 and the other listeners, with room |
| kernel buffers and queues | `ops/sysctl/90-rizeonline.conf` | until the load run |
| sizes of PostgreSQL | `ops/postgresql/rizeonline.conf` | until the load run |
| 4 GB of journal | `ops/journald/rizeonline.conf` | about four full days of the log file's own limit |
| full copies 14 days, hourly ones 2 days | `deploy.conf`: `KEEP_FULL_DAYS`, `KEEP_HOURLY_DAYS` | proposed to the user |
| players are warned 10, 5 and 1 minutes before a deployment, in Turkish and English in one banner (K300 (1); the game tells no language of the player) | `deploy.conf`: `WARN_MINUTES`, `NOTICE_TEXT` | decided (K300 (1)); the texts are ours, the user corrects them |

## Crash safety (Task 11)

60 s and 300 s of a database outage are decided (K234 (3)).

| Value | Where | Why this value |
|---|---|---|
| `persistence.queue_capacity` = 12,000 | `PersistConfig` | a final save and an item transaction of each of 5,000 players, and a spare |
| the last notice 10 s before the players are moved out | `outage::LAST_CALL` | time to read it |
| late arrivals moved out again every 10 s; 256 leaves at once; 5 s for each answer | `ro-server/src/outage.rs` | ours |
| the three notices of an outage | `outage::NOTICE_*` | our texts, in English |
| the banner of a zone or channel change refused in an outage (G-P8-29), Turkish then English (K300 (1)); a gate's refusal is s2c 0x38 reason 11 (`[Err-11]`), as World's other refusals | `outage::NOTICE_NO_TRAVEL` | our text; no official one is known |
| the busy notice of a zone or channel change issued before an outage began, which waits at "Teleport Wait" until its final save is written (K387, G-P8-29, P9-526), Turkish then English (K300 (1)); sent once, when travel closes; s2c 0x38 keeps reason 11 | `outage::NOTICE_MOVE_WAITS` | our text; no official one is known |
| 2 panics in 30 minutes, then a character is held back | `world::HELD_AFTER_PANICS`, `PANIC_WINDOW` | one may be chance |
| a leaving player waits 5 s at most for its exchanges | `shutdown::leave_wait` | half of what its instance gets at a shutdown |
| 60 s for one statement of everything but the saves | `PoolSettings::for_server` | far above any; a bound, not a target |
| `persistence.save_limit_s` = 120: a save, item transaction or trade of the writer without an answer by then ends as an unknown outcome (G-P8-26) | `PersistConfig` | twice the 60 s above, so a save that waits behind a row lock of another caller's statement is never cut; far below the many minutes the operating system takes to notice a vanished machine |

## Load tool (Task 8): measurement only, no rule of the game

| Value | Where | Why this value |
|---|---|---|
| 5 movement states a second of a walking client; half of a town walks; 200 ms between two steps at a box; a ping every 5 s | `tools/ro-bench` | ours |
| a played character has 32 items, 14 worn, 20 skills and 8 buffs | `save_storm` | ours |

## Load permit (Task 30)

| Value | Where | Why this value |
|---|---|---|
| a permit is given for at most 1,440 minutes | `ro_server::load_permit::MAX_RUN_MINUTES` | a day, the soak run of the load client's protocol |
| a permit outlasts its run's minutes by 10 minutes | `ro_server::load_permit::RUN_GRACE` | the ramp, the last players' way out and the report |

## Navigation mesh (Tasks 9 and 18)

| Value | Where | Why this value |
|---|---|---|
| a search opens at most 256 polygons, all searches of an instance 1,024 a tick | `ro-game/src/nav/path.rs` | a fixed cost (R-ARCH-1); not measured |
| a point within 300 cm of the mesh stands on it | the same | ours |
| sight is a walkable straight line | `NavMeshValidator` | the collision of the meshes cannot be read; wrong over water and low fences; A14 (P11-008): the client's sight is the engine's perception trace (`AISense_Sight`), a collision trace, not a navmesh query |
| every area but `NavArea_Null` is walkable; jump links are not used | `ro-content/src/navmesh` | A14 (P11-008): stock UE Recast, `NavArea_Null` excluded, `NavArea_Obstacle` and `NavArea_LowHeight` set by modifiers, no `NavLinkProxy` placed in the levels; the filter class of each monster controller is not read |
| a search that stops at its 256 polygons searches on off the tick with 4,096; at most 4 such searches of one instance at a time | `ro-game/src/nav/steer.rs` (`LONG_POLYGONS`, `LONG_SEARCHES`) | ours: a way across some dozens of cells, a bounded number of blocking threads |
| a way is kept while its goal stays within 200 cm of the one it was found for | `steer.rs` (`REPATH_CM`) | ours: a target that steps aside keeps its hunter's way |
| a way from a search off the tick is cut short to the farthest of its next 8 corners the body can walk to | `steer.rs` (`SKIP_CORNERS`) | ours: the body walked on while the search ran |
| without any way a body walks straight; at the end of a partial way a chase stands, a wander, flight or walk home goes on straight | `steer.rs` | ours: no body may be stuck; the chase's give-up rule ends it. Kept by K372 (3) (P8-NAV-1) |
| a chase whose straight walk to its stand-off point is blocked (or whose row asks for sight it does not have) walks toward the target itself | `ro-game/src/ai/mod.rs` `movement` | ours: the stand-off point lies on the far side of the obstacle |
| the spot of a town return, a town revive, a same-zone gate and a spawn draw within 300 cm of the mesh is moved onto it (X and Y), its feet a player's half height (95 cm) below the point or at the slot's own ground | `ro-game/src/nav.rs` (`PROJECT_CM`, `onto_mesh`) | the path search's snap; a farther spot keeps its place (a roof, a rock) |
| a player that arrives from another zone or channel (a gate's arrival point, a GM's move) at a location more than the agent's radius (35 cm) beside the mesh enters on it: moved within 300 cm (X and Y), then put on the layer under the new spot at the stored height; a login from the character list and a room's start place keep theirs | `ro-game/src/instance/ground.rs` (`player_arrival`), `instance/tick/players.rs` (`admit`) | K372 (4) (P9-466); the instance that drew the spot has not the destination's mesh; a location the mesh accepts stands as a player's own move there would, so a channel change moves nobody who stood on the mesh |
| a wander point drawn around the home is moved onto the mesh (X and Y) when the monster thinks, within 300 cm, its feet the body's half height below the home's height; its Z stays | `ro-game/src/ai/scan.rs` (`AiView::onto_mesh`), `ai/think.rs` (`rest`) | K372 (4) (P9-467); a farther point keeps its place, as a spawn draw does |
| a player's move to a position more than the agent's radius (35 cm) beside the mesh is counted, never refused; the first of a minute is an `info` line | `zone/tcp_session/movement.rs`, `violation/recorder.rs` | the plan (observation first, until T32); the minute is G-P8-34's |

## Typed GM commands (K291)

The 37 names and their usage are the client's (`DT_ChatCommands`); what each does on our server is in [gm-chat-commands.md](gm-chat-commands.md). Guessed:

| Value | Where | Why this value |
|---|---|---|
| `/RobItem <Slot>` destroys the item of that slot of the GM's own inventory, the slot counted as `DestroyInventoryStack(slot)` counts it | `ro-game/src/gm/server_command.rs`, `instance/gm_orders.rs` | the usage names no player; "Item Silme" is item deletion; the client's own delete is the one slot count we know (P9-302) |
| `/NpcKill <number>`: the nearest living monster of that number in the GM's instance dies | the same | the command carries no target of the client; the panel's kill of one target is the model (P9-300) |
| `/Hide <name>` sets `HideGmMode` on the character of a GM (full or limited), `/UnHide <name>` sets `NoGmMode` from it; a player's character is refused | the same | the panel's GM mode is the only hiding the client knows; a player in a GM mode would skip the movement checks (P9-301) |
| `/whisper <name> <message>` answers "`<name>` is online." or the client's own "Player is not online"; the message is not delivered | `ro-game/src/gm/forward.rs` | the description is "Karakter online mi kontrol"; a whisper's delivery belongs to the chat service (P9-303) |
| `/Cutoff <nick>` arrives as `Server_ExecuteServerCommand` with `Command` "Cutoff" and is the panel's disconnect of that player | `ro-game/src/gm/server_command.rs` | inferred by the live RE (`docs/phase-4/re-live-batch2-20261223.md`, on phase-4-item); the row's description is "drops a user from the game" |
| the four last arguments of `/SpawnMonster` are read as numbers and not used | `ro-game/src/gm/server_command.rs` | as the panel's spawn: their meaning rests on their names only |

## Rare-drop announcement (Task 27, K301 (2), K308 (5), K309 (5), K324)

The item data has no announcement flag, so the unique items are announced (K308 (5)): `item_class` 33, 34 and 35, 7,198 of the 27,711 rows of build 2026-12-17. The qualities above unique are announced too (K309 (5)): every legendary and mythic member of `EItemClassQuality`, 36 to 41 (the jewellery and regenerated variants 37, 38, 40 and 41 have no rows in build 2026-12-17; 36 has 177, 39 has 177). The ancient quality 42 (205 rows) is never announced (K310): 164 of its 205 rows are plain weapons ("Basic Knife (+3)" under a number of its own beside the plain ladder; 98 of them are in `RATE_INFO_MONSTER_POOL` pool 8888, which no `RATE_INFO_MONSTER` row names). `RewindableEquipment` (100, relics and Nyra, 68 rows) is a kind of item, not a grade, and is not announced. A successful upgrade to +9 or higher is announced as well (K309 (5)). The switch of both is `[items] announce_rare_drops`, on by default (K301 (2)).

| Value | Where | Why this value |
|---|---|---|
| the announcement is the clan socket's `shout-iteminfo` card to every verified clan socket (K384 (6), RE K384.1), no longer the `notice-message` banner; a drop's card has `shout_type` 2 (`ItemDropGood`) and `target_name` `Drop`, an upgrade's 5 (`ItemUpgradeSuccess`) and `BlackSmith`; `room_type` 5 and `proc_idx` 1 as recorded | `ro-game/src/loot/announce.rs`, `instance/loot/announce.rs` (`item_shout`), `ro-social` `chat/notice.rs` | the stations' cards (Exchange, Crafting, BlackSmith) were recorded with values; a monster drop's card never was, so its kind and target text are guessed; the banner's text stays the notice's text for the logs |
| the top banner (position 1) | `loot::announce::AT_TOP` | the placement of a notice the user saw; an announcement was never seen |
| the text "`<name>` nadir bir eşya buldu: `<item>` / `<name>` found a rare item: `<item>`" | `loot::announce::drop_text` | ours; Turkish and English in one line because the game tells the server no language (K300 (1)) |
| it goes out after the commit of a box pick-up (the Magical Looter's included), once per pick-up; a chest's lot, a craft or a GM's item is not announced | `instance/loot/announce.rs` | a "drop" is a monster's box; the official moment is not known |
| an upgrade is announced when it succeeded and its result's major grade is +9 or more and higher than the item's before it, whatever the item (anvil, accessory, relic); the refined steps +9.1 to +9.10 are not announced (K310); an enchant, a restoration, a degrade and a failure are not | `ro-game/src/upgrade/announce.rs` (`ANNOUNCED_FROM_GRADE` = 9) | K309 (5) "an upgrade to +9 or higher" names no item; K310 (user): only a rise of the major grade (+8.x to +9 or +9.1, +9.10 to +10, +10 to +11). The official announcement was never seen |
| an Epic or Unique item (`item_class` 3, 5, 33, 34, 35) is announced from +7: a success whose result's major grade is +7 or more and higher than the item's before it (+6 to +7, +7.4 to +8.1); the refined steps +7.1 to +7.4 and +8.1 to +8.6 are not; every other item keeps +9 | `upgrade::announce::EPIC_AND_UNIQUE`, `EPIC_AND_UNIQUE_FROM_GRADE` = 7 | official: patch note 4.1.0 "successful upgrades of Epic and Unique quality items to +7 level and higher" (K324). Decided by K328 (2026-12-25): K324 adds to K310's +9 rule for the other items instead of replacing it, and legendary, mythic and ancient items (36 to 42), which the note does not name, keep +9. Guessed: that the quality of the result decides |
| the grade is read from the item's name: "(+9)" is 9.0, "(+9.3)" is 9.3, a name without "(+" is 0 | `upgrade::announce::grade_of` | the upgrade tables find the next item by the same name grade (`docs/phase-4/upgrade-tables.md`); the client's own reader (`0x14574C970`) reads "(+10)" of a refined quality as 0.0, which would hide +10 |
| the text "`<name>` bir eşyayı `<grade>` seviyesine yükseltti: `<item>` / `<name>` upgraded an item to `<grade>`: `<item>`", the top banner | `upgrade::announce::upgrade_text` | ours, as the drop's text (K300 (1)) |
| it goes out after the commit of the attempt's Exchange, once per attempt, behind the same switch as the drop | `instance/upgrade.rs` (`announce_upgrade`, called from `tell_applied` in `instance/inventory.rs`) | K309 (5) extends the rare-drop announcement; one switch for both |
## Support tickets (K301 (3), K308 (6))

The official server's ticket store is not visible to the client; [support-tickets.md](support-tickets.md).

| Value | Where | Why this value |
|---|---|---|
| `OPEN_TICKETS_PER_ACCOUNT` = 3 tickets not closed | `ro_db::support_ticket` | a player cannot fill the GMs' list; enough for an account, an item and a bug at once |
| `MESSAGES_PER_HOUR` = 10 messages of a player in an hour, the first of a ticket included | the same | a conversation goes on, a flood does not |
| `BODY_MAX_CHARS` = 2000 characters a message (also the table's check) | the same, `game.support_ticket_message` | a full description fits; a page stays small |
| the five subjects: account, items and gold, bug, report a player, other | `TicketCategory` | the window is a web page and names none |
| the ticket pages at `/support` on the shop's host | `support_ticket_host`, `support_ticket_path` | the client's own address for them is not known yet (RE, needs live) |
| the in-game window's `status` texts "GM bekleniyor / Waiting for a GM", "Cevaplandı / Answered", "Kapandı / Closed" and `subject` = the category's name in both languages ("Hata / Bug", ...) | `ro_server::ticket_desk` (`status_text`, `subject_text`) | the client shows them as they come (`docs/phase-8/re-clan-tickets.md`); the web window's words; both languages, as the clan socket does not know the player's (K300 (1)); a ticket has no subject line of its own |
| the window's `created_at` "2026-12-25 18:04 UTC" | `ro_server::ticket_desk::shown_time` | the web window's form; the client shows the text |
| a player's message has `type` `user` and is signed with the name of the character that opened the ticket; a GM's has `type` `admin` (the client's word) and `sender` "GM" | `ro_social::tickets` | the client only tells `admin` from any other text; which GM answered is not stored |
| a refused request of the window is told with the top `notice-message` banner in our text (no such ticket, closed, too many messages, bad text, cannot be read now) | `ro_social::tickets::refusal_notice` | the window has no text of its own for a refusal; as the item-recovery buy (K329), question P8-TICKET-1 |

## Channels by load (Task 25, G-P8-17)

| Value | Where | Why this value |
|---|---|---|
| `FULL_PERCENT` = 80: the next channel of the pool opens when every open channel of the zone has 80 % of its seats taken | `ro_game::channel_load` | the plan's value; a spare of a fifth of the seats covers the players who arrive while the new channel starts. Kept by K372 (2) (P8-CHLOAD-1), with no switch |
| `EMPTY_FOR` = 10 minutes: a channel without a player or a reserved seat closes after it, never the first of the pool | the same | the plan's value; long enough that a channel does not close between two waves of players. Kept by K372 (2) |
| `REVIEW_EVERY` = 10 s: World looks at the load at least this often without another message | the same, `spawn_channel_review` | an empty channel closes at most this late after its wait; no rule of the game |
| a channel whose start failed leaves its zone's pool until the restart | `ro-game/src/world/channel_pool.rs` | a broken level is not started again and again; the `error` line names it |
| only a zone with more than one game-server row is a pool; the boot opens its lowest channel, and a zone with one row keeps it open | `ro_server::wiring::ChannelRows::pools`, `ro_server::channel_starter::boot_channels` | the plan says "a zone starts with its first channel"; a single row has nothing to open or close |
| a channel being started counts with World's default seats (`world.instance_capacity`) until its own are known | the same | it has every seat free either way; only a zero would count it as full |
| a channel that crashes 2 times within 30 minutes with no character to blame stays closed until the restart (G-P8-24; question P8-G24-1) | `ro-game/src/world/channel_pool.rs` (`HELD_AFTER_PANICS`, `PANIC_WINDOW`) | the held-back rule's numbers; a bad row or a timer would otherwise start and panic the channel again and again |

## Zones (Task 29)

The table of every zone: [`zones.md`](zones.md). Each value below is shown there in its row.

| Value | Where | Why this value |
|---|---|---|
| zone numbers 3000 and 4000 as Haddar and Hagard | `content.zone_definition`, `content.zone_map` (content 0051, 0171) | 3000 is observed on the wire for Haddar (K190); 4000 for Hagard comes from the gate table and the town points, while the renewed level's own numbers say 3000 (content 0171) |
| zone numbers 5500, 10000, 11000, 12000, 13000, 16000, 18000 | `content.zone_definition` | the level's own Zone Info only; in no client table |
| zone number 15000 (Land of Despair, no level) | `content.zone_definition` | `DungeonsInfoDT` only; the world map of `L_SoloDungeon` (16000 here) carries the same name |
| provisional numbers −1 to −5 | `content.zone_definition` | K62 D5: their real numbers come from the recording (K220 (2)); −5 is 15500 by the dungeon table |
| `L_HagardCastleNew` as the default level of 4000 | `content.zone_map` (content 0171) | the client's world map HagardCastle names it; no recording shows it |
| the start point of a nation is its first town point by actor name (Death Valley Karus: `CzKarusTown`, which is off the navmesh) | `ZoneTable::start_point` | the official choice on login or death is not known (map_start_point.md section 5) |
| the 0x35 rule values (flags, chat ids, loyalty) of every zone but 7000, 2000, 6000 and 3000 | `content.zone_definition` | read from the level's Zone Info, which the wire refuted for Haddar |
| the landing numbers: 3000 on 4000, 3500, 5500 and 7500 on 21, the closed zones on the numbers their levels' town points carry (6000, 8000, 9000, 22000, 5000, 0) | `content.zone_map.landing_level_number` (Phase 5: content 0302 to 0304, 0319, 0331; K270 (1)) | the town points of these levels carry another zone's number or 0; no recording shows a landing in any of them. Checked by `phase8_zones` (`OTHER_LANDING` for the open zones) |
| a town point of nation ALL lands both nations (Castle Defence War, Death Match) | `ZoneTable::town_points` (Phase 5, docs/phase-5/maps.md package 0) | the level's own value; the official rule is not observed |
| `L_DeathMatch` as the default level of 18000 (`L_SnowBall` an event level) | `content.zone_map` (Phase 5, content 0312) | one zone serves one level; the event picks the level (Phase 7 Task 17) |

## Item recovery and the Gift of Reclamation (K319)

No source settles these (`docs/data/tables/recoverable_item.md` section 5); an official recording replaces them.

**Settled by the official forum (observed; F 31073, 2026-10-29, Turkish F 18322 of 2023-08-04, edited 2024-01-25;
K411: "item recovery 100 entries monthly ... applied with their source"):**
- the list shows the last 100 items (`ro_game::item_recovery::LISTED` = 100; was 50, guessed): observed, F 31073,
  2026-10-29;
- the list starts again on the first day of each month (`MONTH_STARTS_ON` = 1, `RecoveryCalendar::served_since`;
  replaces the 7-day `KEPT_FOR`, guessed): a row is listed and claimable only while it was kept in the month of
  now; observed, F 31073, 2026-10-29;
- stackable items (arrows, potions, fish) cannot be recovered: a stackable item is never kept
  (`ro_game::item_recovery::sold`, `lost`); observed, F 31073, 2026-10-29;
- a recovered item arrives through the Auction House inbox: the claim puts it into the claimer's My Orders box
  (`game.market_claim`, reason 8 `Recovered`, container 101) in the transaction that takes the price
  (`ro_db::RecoveryWrite::Claim`); observed, F 31073, 2026-10-29;
- deleted (thrown away) items are listed too: observed, F 31073, 2026-10-29; built as `source` 3 (K412 (1), migration
  game/1001): a deletion keeps the single item in its own transaction (`ro_game::item::inbound::destroy_request`,
  `ro_game::item_recovery::thrown`) and the Item-recovery window lists it beside the sold items.

**Decided by the user (not guessed):** buying back a thrown-away item costs a flat 1,000,000 gold
(`ro_game::item_recovery::THROWN_PRICE`; K412 (1), 2026-12-29, "1m").

| Value | Where | Why this value |
|---|---|---|
| a sold item is bought back for what its sale paid (`sale_price`) | `ro_game::item_recovery::sold` | the sale is undone at the same price; no source names another |
| the `price` a lost row is kept with: its `BuyPrice` × pieces × 30 (`LOST_PRICE_FACTOR`), at most the gold carry cap. No path charges it any more: a lost item is reclaimed for its recovery row's `RecovedCostPrice` (R-K319-3, verified; next rows), and the instance refuses a lost row without those terms | `ro_game::item_recovery::lost` | HDKO's buy-back price of a destroyed item (`Upc::RepurchasePrice`, inspiration only); kept so the row stays complete |
| the month of the list begins at the daily reset of the game day dated the first in the server's zone (22:00 Turkish time on the first by default; `RecoveryCalendar` with the settings `daily_reset_minute_utc` and `server_utc_offset_hours`); a row kept at that moment is of the new month | `ro_game::item_recovery::RecoveryCalendar::served_since` | F 31073 names the day, not the hour; every other monthly reset of the server begins there (the month of points, `PointCalendar`, P9-442; the ranking season, K247 (4)) |
| each window reads at most 100 rows of one source (the forum's 100 is the Item-recovery list's; the Gift of Reclamation pool reads as many of its own) | `ro_server::item_recovery::RecoveryDesk::list` | one limit for both windows; the pool's own cap is not known |
| a claim's item lies in the lowest free slot of the My Orders box (container 101); a full box refuses the claim (`RECOVERY_BOX_FULL`, told as "could not be bought back, please try again"); a market step that takes the same slot at the same moment refuses the claim at the commit (the deferred slot key) | `ro_db::recoverable_item::deliver`, memory `boxed_after` | the market's own goods take the lowest free slot the same way (`market::rows::free_slot`); how the official inbox counts its room is not known |
| a claim's box entry carries no listing, no partner name and the time of the claim; the market hears of it through `MarketCommand::Reread` after the commit, as of a clan refund | `ro_game::instance::item_recovery::answer_recovery_claim` | the entry's own fields of the official inbox are not known (P6-R7: the client's record has no reason) |
| the claim's gold is logged with the claim (`EGoldLossType::ItemRecoveryModule` 24), the item when it is taken out of the box (`EGiveItemType::ItemRecoveryModule` 24, no counterpart) | `ro_game::social::market::judge` (`collect`), `EconomyReason::ItemRecovery` | the item enters the character's bags only then, as a market purchase's goods are logged at their collection |
| a claim writes `EGiveItemType::ItemRecoveryModule` (24) and `EGoldLossType::ItemRecoveryModule` (24) | `ro_game::item::EconomyReason::ItemRecovery` | the client enums name the item recovery; 29 `ItemRecoveryModuleRecover` stays the GM page's soulbound recovery |
| kept: every NPC sale line of a single item, the item an anvil or accessory failure destroys and a single item the player throws away (observed, F 31073; decided, K412 (1)); not kept: stackable items (observed, F 31073), test-shop items, relic and Nyra failures | `ro_game::item_recovery` | the two windows name sales and failed upgrades |
| `buy_index` counts from 0 in the order sent (newest first) | `ro_social::recovery::recovery_results` | the client sends it back as it got it; a position that no longer holds the entry is refused |
| `item-recovery` entry types **Replaced (BATCH22-N, P11-091): the window's own types (RE d0cdcb49c): `itemId`, `buy_price`, `buy_index`, `is_claimed` numbers, `amount`, `type`, `buy_id` strings; `type`'s values are ours, `docs/phase-11/guessed-values-b22n.md`** (was: `buy_index`, `buy_id` strings; `buy_price`, `amount`, `itemId` numbers; `is_claimed` a boolean). Pool entries: `character_name` a string, `item_id` a number | `ro_social::recovery` (catalog `item_recovery_list`, `item_failed_pool_list`) | the client sets `buy_id` and `buy_index` as strings in its buy; UE's JSON reads a number from a string and the other way round |
| every buy is answered with the refreshed `item-recovery` list, whatever its outcome | `ro_social::recovery` | the window must leave its loading state; `item-recovery-success`'s own payload and an error form are not known |
| a refused buy (`not_listed`, `stale_index`, `already_claimed`, the list not readable, and every refusal of the instance) and one whose outcome is not certain (`NotHere`, `Unknown`) are told after the list with the clan socket's `notice-message` banner at the top (position 1) to the buying socket alone; a claimed one sends none. The texts are ours, Turkish then English in one line, one per case (`refusal_notice`, `claim_notice`; e.g. "Yeterli altınınız yok. / You do not have enough gold.") | `ro_social::recovery` (K329) | K329 (user): "Bizim metnimizle"; the banner is the carrier of the GM notice and the rare-drop announcement; K300 (1): the game tells the server no language |
| the Gift of Reclamation pool leaves claimed items out | `ro_social::recovery::pool_results` | its entry has no key that would show a claimed item |
| the player's reclaim of a lost item is the `item-recovery` buy; `Server_RecoverItem` stays the GM page's conversion, served for a full GM alone | `ro_server::item_recovery`, `instance::item_service::on_recover` | verified (RE: no player window emits `Server_RecoverItem`), recorded here for the list's form below |
| the Item-recovery list carries the thrown-away rows and the lost rows that have a recovery row beside the sold rows, merged newest first (then the higher row number), at most 100 together (the 100 is observed, F 31073); the pool lists every loss | `ro_server::item_recovery::RecoveryDesk::buyable` | the RE shows the buy is the only reclaim and the pool window only lists, so a reclaimable loss must be in the buy's list; its place and the cap are not known (`recoverable_item.md` section 5, question 3) |
| a lost entry's `itemId` is the lost item's number (`MainItemID`), its `buy_price` the recovery row's `RecovedCostPrice` | `ro_server::item_recovery::entry` | the fee is verified (R-K319-3); which item the official entry shows is not known |
| a lost item whose item and flag have no recovery row is not in the Item-recovery list; a buy that names it is refused as `not_listed` with the K329 notice | `ro_server::item_recovery::RecoveryDesk::buyable` | K341 (3): not reclaimable; the window lists what can be bought back |
| the item given back is the recovery row's `RecoveredItemID` with `RecoveredItemFlag`, keeping the lost item's duration, runes, rental time and pieces, as the GM page's conversion keeps them; the fee is the row's `RecovedCostPrice` (verified, R-K319-3) | `ro_game::item_recovery::reclaim` | the row names only the item, its flag and the fee |
| the reclaim writes the economy reasons of a buy (`ItemRecoveryModule` 24, gold 24) | `ro_game::item_recovery::REASON` | as for a buy; 29 stays the GM page's conversion |
| `NeedPremiumForExchange` is false for every list: no asset of the build stores it (class default), so it is not imported; the gate is checked when a list says true | `ro_content::ItemRecovery::needs_premium` | `docs/data/tables/item_recovery.md` 2a; an active premium of any kind passes |

## Runes (K324, P9-139, K329, C-11)

The weights of a rune's bonuses are relative by the user's decision (K324): not a guessed value any more (`docs/phase-3/guessed-values.md` updated). What follows builds on the RE answer to P9-139 (`docs/phase-9/re-r2-p9-139-expirated-runes.md`): every place has a `_Expirated` table and an ended Arcstone's socket shows the matching `(Expirated)` record. The server's own writer of that socket is still not read.

**Decided, no longer guessed (K329, the user, 2026-12-25: "as it is now"):**
- an ended timed rune becomes the `(Expirated)` record of its slot's table (`RuneBonusTable::timed`, one for each weapon, the shield and each armour piece), marked `Reforgable` (2) with its type, value, limited slot and stamp, where that table holds the record (the weapon and shield tables of the build); else the socket empties: `UNLOCK`, value 0, flag `Expirated`, no stamp (the armour tables of the build are copies of `DT_DefaultRuneValue_Expirated`, whose 5,280 records are empty; jewellery and tools take no rune). `ro_game::item::rune::ended_rune`, `ro_game::item::rune_expiry`; tests `ro-game::rune_socket` `an_ended_timed_rune_becomes_the_record_of_its_places_table`, `ro-game::gear` `flow::a_timed_rune_that_ends_becomes_reforgable_for_the_next_save` and `flow::a_timed_rune_on_armour_that_ends_leaves_an_empty_socket`;
- a one-hand weapon's Arcstone counts only in the left hand: a rune counts on a worn place its `RuinLimitedSlot` allows (`ro_game::player::stats::runes::counts`), and the one-hand and shield records are limited to the left hand, the two-hand ones to the right. No right-hand rule of our own. Test `ro-game::gear` `runes::k329_a_one_hand_arcstone_counts_in_the_left_hand_only`.

| Value | Where | Why this value |
|---|---|---|
| the matching record is any record of that table whose bonus type is the rune's and whose range holds its value | `ro_content::rune::RuneTable::has_record` | a socket does not keep the number of the stone that wrote it; the type and value name one record of a table |
| the save writes the four flags only: an emptied socket keeps its flag, so the database keeps the old bonus, which ends again in memory the same way at the next entry; a later rune change writes the whole item | `ro_game::player::Player::changed_rune_flags` | no new save path for a socket that no player can tell apart (K171) |
| C-11: a rune is accepted only when every bonus its stone can write in the item's table has the socket's `RuinFlag` and a `LimitedSlot` of a hand the item is worn in; the whole pool is checked before the roll, so the attempt is refused rather than a draw thrown away | `ro_game::item::rune` (`Asked::accepts`) | the RE answer C-11 (`docs/phase-9/re-c11-runeslot-socket-types.md`) names the three conditions, not the server's order or how it treats a pool of mixed rows; every pool of the build has one flag and one `LimitedSlot` |
| the refusal codes of C-11: a socket of another nature is `WrongStone` (code 0), a rune of a hand the item is not worn in `ItemNotSuitable` (code 3), a socket that is not open `SocketNotUpgradeable` (code 5) | `RuneRefusal::code` | the existing refusals whose meanings fit; which code the official server sends for each is not observed (as the phase-3 row of the rune codes) |
| the hands of an item by its slot code (`docs/data/tables/item.md` §4): 0 either hand, 1 and 3 the right, 2 and 4 the left; armour none. So a weapon of the right hand only (slot code 1, a spear) takes no one-hand Arcstone (left), and a bow (slot code 4, two-handed in the left) no two-hand Arcstone (right) | `ro_game::item::rune::hands_of` | the RE answer: `LimitedSlot` is compared with the item's left or right position. Such a rune would never count there (K329); whether the official window refuses it or writes a rune that never counts is not observed |
| the socket's position is not checked: a forged request may open a socket at any free position 1 to 4 | `Asked::may_open` | the RE answer: the nature is each socket's own flag, not a fixed position; a fixed position per shape, if the window has one, is in `RuneSlot_C`'s graph, not read (P9-385) |

## Mount, death and set-trigger rules (K323)

The user's rules of 2026-12-25; the client gates none of them (RE 4518cbf8e), so the server does. What K323 does not name is ours.

| Value | Where | Why this value |
|---|---|---|
| a rider's cast is refused with s2c 0x20 `failed_type` 0 (`CastRefusal::Mounted`) and its basic attack (c2s 0x06) is answered with nothing (`AttackRefusal::Mounted`, no interval slot used) | `ro_game::magic::gates::mounted`, `ro_game::combat::attack::on_request` | K323 "no skill while mounted, the R attack included"; the answer is the one every other refused cast and swing gets: no official refusal from a mount is recorded |
| a rider's mount and pet skills pass (getting off, changing the mount, the pet) | `ro_game::magic::gates::mounted` | without them nobody could get off; K221 names their entries |
| a rider's use of an item that is no attack (a potion, a scroll: no class, an item used up, not at an enemy) passes; a thrown or offensive item is refused | `ro_game::magic::gates::mounted` | decided by K329 (2026-12-25, "Şimdiki gibi"); K323 names skills and the basic attack; a potion is an item, a thrown stone is an attack |
| emotes are refused while mounted | `ro_game::magic::gates::mounted` | decided by K329 (2026-12-25); K323: "no skill"; an emote is a skill row of its own |
| the mount race's Blink (29960744, the default skill of `L_MountRace`) passes from the saddle, should the race ever be opened | `ro_game::magic::gates::mounted` (`MOUNT_RACE_BLINK`) | decided by K329 (2026-12-25); test `animals::mounted::the_mount_race_blink_goes_from_the_saddle` |
| at a death the skill buffs end, each with s2c 0x11; the item and scroll buffs (K158's rule, `buff::saved::item_buff`) run on with their end, without 0x11; a run speed item buff the ride set aside comes back when the death ends the ride | `ro_game::instance` `buffs_on_death` | K323, guessed: the official note of 17 Dec 2020 ("buffs in the H menu are deleted when you die" fixed), the death of 2026-12-22 (three scroll buffs, no 0x11) and of 2026-12-12 (five skill buffs, each with 0x11) |
| the saved buffs still waiting for their replay at a death still end | `ro_game::instance` `buffs_on_death` | decided by K329 (2026-12-25); unchanged since review m-A: they do not run yet |
| direct type 51 (`Red Dragon Bonehook` -10, `Last Rage` -5, `Monster Skill` -5) changes each target's HP by `FirstDamage` percent of that target's own maximum HP, integer division toward zero, without the magic damage formula F9 or resistances | `ro_game::magic::type3::percent_of_maximum_hp` | K323 ("Hedefin maks. HP'si"), guessed: the texts name only the percent; the set triggers that cast these skills stay unwired (G-P3-130) |

## Held dungeon boss slots (P9-015)

The slots, their monsters and the `ForceSpawn` on the prior boss's death are read from the client (`docs/phase-9/re-p9-015-dungeon-2ndboss-slots.md`); which stage comes before a held slot is not traced.

| Value | Where | Why this value |
|---|---|---|
| a held slot comes when every point before it is gone (the regular slots, then each held slot before it) | `ro_game::event::dungeon::run` (`DungeonRun::next_stage`) | the RE shows the room counting its slots and force-spawning on a slot's clear; the exact array it counts is not traced |
| the order `2ndBoss`, then `2ndBoss2`; the final boss after the last held slot | `ro_content::event::dungeon::HELD_BOSS_SLOTS` | the names count up; the branch that picks the `bossReference` is not traced |
| a held slot whose monster cannot be spawned passes on at once | `DungeonRun::held_came` | as for a regular slot: a body that never came must not keep the final boss away |

## Fishing area volume (P9-087)

| Value | Where | Why this value |
|---|---|---|
| `BODY_MARGIN_CM` = 50: the middle of a player may stand 50 cm outside a fishing area's volume and still take a slot | `ro_game::craft::fishing` | the client's overlap is with the player's body, which touches the mesh before its middle is inside; the player's capsule is not read |
| `REACH_CM` = 1,000 kept for an area without a volume (a spline of fewer than two points) | `ro_game::craft::fishing` | no area of build 2026-12-23 has one; the old rule stays for such a row |

## The duel partner's stake record (K383, group G11)

| Value | Where | Why this value |
|---|---|---|
| `ClinetCommandModePvpTradeOkey` goes to the partner right after the confirming player's own window step and before the partner's `PartnerStake` step | `ro_game::instance::duel` (`duel_stake`) | the client shows the stake in `DuelTargetPlayerInfo` and the step in `Trade Decide UI`; neither reads the other, and no recording holds a duel |

## Fishing catch tiers 5 and 6 (P9-472)

| Value | Where | Why this value |
|---|---|---|
| a rod of `ItemLevel` 40 or more draws from tier 5 (`Level5Drop`), 50 or more from tier 6 (`Level6Drop`), each with every tier below | `ro_content::fishing::TIER_FLOORS` (`FishingArea::catchable`) | the tiers 2 to 4 (10, 20, 30) are read from the official tick; the 17.x client holds no draw (`docs/phase-9/re-p9-472-fishing-tier-draw.md`), so the steps of 10 go on. Tiers 5 and 6 are empty in every area of builds 2026-12-23 and 17.0.1 (`docs/phase-9/p9-fish-area-content.csv`), so no catch changes until content fills them |

## Alliances during a castle war (P9-415)

| Value | Where | Why this value |
|---|---|---|
| "Alliances cannot change while the castle war runs." | `ro_game::social::SocialRefusal::CastleWarRuns` (Phase 7's text, kept at the merge of phase-7/push) | our text (K353 (2)) until an official one is found |
| a no to an alliance question is still heard during a war; a question asked before the war can be accepted after it | `ro_game::social::clan::alliance` | only forming and ending change an alliance (Phase 6 Task 13) |

## Clan boss window (P9-342, P9-502, K383)

| Value | Where | Why this value |
|---|---|---|
| `guild_boss` = 1 in the dungeon window's `get-clan` answer: every clan has its entry | fact `socketio.clan.dungeon.guild_boss`, `ro_social::clan::boss` | no source; 0 would make the leader's window ask the store for the price of an entry, which is not known, so this server gives every clan its free entry of the day and sells none (P9-502) |
| ~~the price of an entry is not known~~ settled: none is sold; one entry a day, and everybody who enters needs a premium (official F 17971, edited 2025-10-09; `EntryRefusal::NoPremium`, WP-2.7, 2026-12-29) | `ro_game::event::dungeon::entry` | observed, not guessed |
| `guild_status` -1 (being opened) and 1 (members may enter) | catalog `guild_boss_state` values `starting` and `open` | the window reads only the sign of the number; what the official server writes was never recorded |

## Clan nation change (K384 (5), K391 (2), K392; built by best guess from K384.2 and the official forum guide)

| Value | Where | Why this value |
|---|---|---|
| the price answer `{event: "nation-change", price, balance}`: the cost and the clan's donated Rise Cash | catalog `nation_change_price`, `ro_social::clan::nation` | K384.2 (`docs/phase-9/re-k384-2-clan-nation-name-change.md`): "the current Rise Cash cost + the clan's current donation balance"; the answer was never recorded |
| the change itself is asked by any `action` but `price` (`confirm` by the research's guess) | `ro_social::clan::nation` (`ClanAct::ChangeNation`) | the client's literal for the confirmation was never recorded |
| only the leader changes the nation (the rank that may end the clan, `ClanRight::Disband`) | `ro_game::social::clan::nation` | the forum guide names the leader's window; no rank list names the right |
| refused while the clan has an ally (`HasAlly`), and while a castle war runs (`CastleWarRuns`) | `ro_game::social::clan::nation`, `ro_db::clan` nation | an alliance holds one nation (both clans' nations are checked when it forms); the castle war as for alliances |
| refused while a character of a member account has an unfinished quest (`NATION_QUESTS`) | `ro_db::clan` nation (Postgres and memory) | as the character's own nation change (`NationCode::Quests`): an accepted quest belongs to the old nation; the forum guide does not name it |
| the counterpart of each race and the skill bars (translated when the counterpart class has the same skill tree, else emptied) | `character_service::plan::nation_counterparts` (K163, K208) | the character nation change's own rule, used for every member account (K391 (2)) |
| the lock order: the member accounts, their characters, then the clan; the members are read again after the clan's lock | `ro_db::clan` nation | the clan repository's order (account, character, clan), not the plan's "clan first", so that a donation and the change cannot wait for each other |
| the online members are disconnected after the commit by the end of their account's session (`WorldHandle::end_account_because`) | `ro-server` `clans.rs` | the official character change disconnects the character; the forum guide blocks the logins |
| a refusal is told in the game's chat window with our texts (`SocialRefusal::Nation*`) | `ro_game::social::refusal` | no official text was recorded |
| the members' line "Your clan has moved to the other nation. You will be disconnected; log in again in 10 minutes." and the login refusal `http.refusal.login_paused` | `ro_game::social::clan::follow`, catalog `catalog/http/facts.toml` | our words |

Observed (official forum F 18278 / F 18414, the window picture, 2024-09; read 2026-12-29, K411): the cost of 38,000 of the clan's donated Rise Cash (fact `socketio.clan.nation_change.price`; it was guessed 24,000, ten Faction Change Scrolls). Observed (official forum guide, read for K391 (3); K392), not guessed: the requirements that no character of a member account wears anything (every equipment slot, cosmetics and gathering tools included), that an alt in another clan refuses the change until it leaves, that the skills unlocked in the current race must be unlocked again while those unlocked earlier in the other race stay (the unlocks are kept by skill, so nothing is moved), and the 10-minute stop of the logins (`game.account.login_paused_until`, `ClanRules::nation_pause`). Also observed (PN 17.0.0, "one free race change" of Clan Premium; the user confirmed on 2026-12-27 that it is this change, G10N-Q1): while its Clan Premium runs a clan makes one nation change free and later ones are paid; the used change is the existing column `game.clan.is_premium_nation_change_used` (K231), which a Clan Premium bought after the last one ended gives back (P9-420 (5), guessed).

## Clan name change (K384 (5), K391 (3), K392)

| Value | Where | Why this value |
|---|---|---|
| the delay before a bought name shows: 15 minutes | setting `social.clan_rename_delay_s` (900), `ClanRules::rename_delay` | the official forum guide says 15 to 20 minutes; the exact delay is not known |
| `clan-name-change-item {name}` (the scroll) and the zone's `Server_ClanNameChangeRequest` use up the scroll and wait the same delay | `ro_social::clan::rename`, `ClanCommand::RenameWithItem`, `instance::clan` | the forum guide names only the change for Rise Cash; the zone's request names no payment |
| one bought name waits at a time (`NameWaits`), and a waiting name is taken for every other clan and founder | `ro_game::social::clan::member`, `ro_db::clan` commit (index `clan_pending_name_key`, advisory lock on the folded name) | ours, so that a name is never shown twice |
| the price answer `{event: "clan-name-change", self: "clanname", price: 2750, currency: "cash"}`: the keys and the text `cash` | catalog `clan_name_change_price` | no recording or RE read of the answer: the keys of the clan window's other price answer (the clan boss store's `price` and `currency`), with the request's `self` echoed |
| the members' line "Your clan has a new name. It will show in a few minutes." at the purchase; the name itself is told when it shows | `ro_game::social::clan::follow` | our words |

Observed (official forum guide, K391 (3), K392), not guessed: a new name for Rise Cash costs 2,750 of the clan's donations and needs no scroll (fact `socketio.clan.name_change.price`, `ClanRules::rename_cash`), and it shows 15 to 20 minutes later (`game.clan.pending_name`, `pending_name_at`).
| who may rename: the ranks with the right to change the clan's look (`ClanRight::Look`) | `ro_game::social::clan::member` | `ClanManage` lists "Change Clan Name / Symbol / Cloak" as one right |
| a refused rename is told in the game's chat window, not on the socket | `ro-server` `clans.rs` | as every other clan socket refusal: no recorded socket message carries one |

K392 (2026-12-27, official forum guide): a clan rename through the clan tab costs 2,750 Rise Cash of the clan's donations
and shows after 15 to 20 minutes; the clan nation change's price stays guessed. The clan nation-change agent replaces the
scroll of the clan socket's rename with that price (in progress, P9-470); the in-game request stays on the scroll (G10N-Q2).

## Collection Race Plus: the first scenario (K391 (1), content 0910)

The seven scenario tables are approved (K391 (1)); every row of the first scenario is ours, to be edited in the content
editor.

| Value | Where | Why this value |
|---|---|---|
| scenario 1 "Dorion Hunt": one week (604,800 s), 500 completions in all, repeatable per character up to that total (official: F 31119, content 1016; it was one per player), levels 60 to 85, a notice at each completion | `content.collection_race_scenario` (content 0910) | K391 (1): a guessed first scenario, so the event can run before an operator writes one |
| its kill rule: 100 of monster 50001 and 50 of monster 55001 alone; a party needs 1.5, 2, 2.5 ... 4.5 times as many for 2 to 8 members | `content.collection_race_scenario_kill_target` | the client's party columns carry one count per party size; the steps are ours |
| its gathering rule: 20 of the lowest-level gathering object; its fishing rule: 10 catches | `collection_race_scenario_gather_target`, `collection_race_scenario_fish_rule` | ours |
| its reward: one item 385054000 at 10,000 out of 10,000 | `content.collection_race_scenario_reward` | ours |
| the event that runs it: `dorion_collection_race` (-104), a week from Monday 00:00 Turkish time, as the weekly hunting race (content 0544) | `content.event_definition` | ours, like the hunting race |

## Mount race (K390 (3), group G1)

Round c3 is in progress (P9-543); it adds its values here. Decided since: the rewards follow the placed room
`EventRoom_Mount_2` of `L_MountRace` (K393 (5)); the race gives no mount and its finish box has a half extent of 32 (RE g1-mr).

| Value | Where | Why this value |
|---|---|---|
| `ClientUpdateRaceRank` lists the riders by character id | `ro_game::event` (mount race) | the rank HUD compares the list with `PlayerState.GetPlayerId()`, which our PlayerState does not replicate; RE G1-MR-Q1 open |

## Rank rewards of a season (P9-480)

| Value | Where | Why this value |
|---|---|---|
| the season of the battle points pays the client's `RANK_REWARDS` rows of zone 6000 (Death Valley) | `ro_game::world::ranking::prize::SEASON_REWARD_ZONE` | every client row names zone 6000, whose window shows the zone's own ranking; the Phase 7 plan (Task 25) gives them to the season end, and the user confirmed it (K385 (1)): the rows are paid at the end of the battle-point season |
| `drop_rate` 10000 = always; a row with another chance, a `player_job` or a `rune_type` other than 0 is not paid | `ro_content::rank_reward` | the scale and the two enums are not resolved (`docs/data/tables/rank_reward.md` 2a); all 10 client rows carry 10000, 0 and 0 |

## Combat records (Phase 9, K383 group G7)

| Value | Where | Why this value |
|---|---|---|
| a trigger whose charges go back to none (it fired, a clearing trigger took them, its owner died) is told with s2c 0x81/0x01 `magic_trigger_update_base`, not with 0x81/0x03 and 0 charges; a death now tells it too | `ro_game::instance::triggers` (`clear_charges`), `instance::magic::magic_on_death` | the client's handler calls `OnUpdateMagicTrigger(base, 0)` for 0x81/0x01 (RE8-12, `docs/phase-8/re-combat-records.md`); no trigger skill was captured (G-P3-85) |
| one landing that gives a player a damage over time and a stun of the same skill is told to that player with s2c 0x25/0x03 in place of 0x25/0x01 and 0x25/0x02; its observers still get the 0x02 | `ro_game::instance::buffs` (`stun_landed`), `Instance::unqueue_tcp` | 0x25/0x03 raises `MagicType3DamageEvent` with both flags, what 0x01 and 0x02 do one after the other (`docs/phase-4/re-combat.md`, the client's stun); never captured (G-P3-87) |
| the frame kind of both records is cipher (`TCP_FRAME_TYPE_MAGIC_TYPE3_STUN_TIME_DAMAGE_ACTOR`, `TCP_FRAME_TYPE_MAGIC_TRIGGER_UPDATE_BASE`) | catalog `builds/*/tcp/frame_types.toml` | the client accepts either kind for any opcode (0x1456C6920); cipher like 0x25/0x01 and 0x81/0x03, the other records of their opcodes |
| the GM window's transformation page (P9-464) edits only `size` (at least 1 percent, so that a form never shrinks to nothing), `duration` (seconds, 0 or more) and `skill_success_rate` (0 to 100 percent); its other columns stay as imported | `ro_content::overrides::table` (`MAGIC_TYPE_6`) | the RE resolved the units of these three only (`docs/phase-9/re-p9-464-server-updateskilltype6-transform-table.md`); the lower bound of the scale is ours |

## Dungeons the server runs, and the clan boss's top level (P9-494)

The two code values of the dungeon desk the Phase 7 close audit named (D-8). Both stay in the code: neither is a number an operator tunes.

| Value | Where | Why this value |
|---|---|---|
| the server runs the clan boss (8000), Svaland (8500), the lava dungeon (16500), the swamp dungeon (17000) and Abandoner's Cave (17500) on their own levels, Land of Despair (15000) and Dragon's Lair (15500) on guessed levels (K316); every other dungeon, Kaleb's (9000) among them, is refused as closed | `ro_game::event::dungeon::desk` (`DungeonRules::of`; `CLAN_BOSS`, `ON_THEIR_OWN_LEVEL`, `ON_A_GUESSED_LEVEL`) | what the server's code can carry, not a value of the data: `event_definition.is_enabled` opens no dungeon by itself; Kaleb's door and crystal are not known (Task 11b) |
| a clan boss of the highest of its six levels needs 10,000 clan action points; a clan without them meets the level below (guessed) | mechanic setting `ClanBossTopLevelActionPoints` (migration `content/0902`, K386), read by `ro_game::event::dungeon::desk::clan::boss_difficulty` | official: PN 11.0.3, moved from the fifth level to the sixth by PN 14.0.0 (`docs/research/web/2026-12-22-open-rules.md`); the level below is ours |

## Marks on the ground of a monster's area (P9-457 A3)

| Value | Where | Why this value |
|---|---|---|
| an area whose turn row names `trigger_effect_path` is followed by `NPC_C.MultiCastAlanEmiter`, one that names `trigger_niagara_path` by `NPC_C.MultiCastAlanNiagra`, right after `MultiCastAgreeAlanSkill`, with the asset and the area's one place; a throw shows no mark | `ro_game::npc::skill_calls`, `instance/monster_skills.rs` (`show_npc_skill`) | never captured: the meaning is the parameters' and the columns' names; the area's own call carries one place (observed on the Snowman) |

## Phase 9 group G1: event rooms (K383)

| Value | Where | Why this value |
|---|---|---|
| the server sends `removeAllPartyTournement` with every start notice of a room and with its paid result | `ro_game::event::notice::EventCall::registrations_cleared` (`instance/event.rs` `show_state`, `show_result`) | RE p9-051 found the call in the event-room graphs at `ClientEventStartNotify` and at the finish; no recording shows the server sending it |
| a late member of a paid room whose instance ends before the close loses its held reward | `ro_game::world::room_moves::end` `room_ended` (P9-483) | the row's fix: nobody comes back to a gone room; an orderly stop still pays the late ones |
| a price in battle points takes `loyalty` only, not the month's `loyalty_monthly` | `ro_db::PricePoints`, `instance/items.rs` (P9-481) | the season's ranking counts what was earned; no source says a purchase lowers it |
| the anvil answers missing battle points or experience for its paid chance with `UpgradeBoosterNotUseable` | `ro_game::upgrade::UpgradeRefusal::NoPoints` (P9-481) | `EGameUpgradeErrorCodes` has no code for points; the paid chance's other refusals use this one |
| the experience of the anvil's paid chance is logged with `EExpChangeProcessTye::None`, a wheel's with `SpinBoardEvent` | `instance/items.rs` `experience_reason` (P9-481) | the enum has no upgrade reason |
| an experience price that commits after a level-up of the same stay takes the experience of the new level, at most down to 0 | `Player::settle_experience`, `Instance::lose_exp` (P9-481) | the stored level is not written while the price waits; the price never lowers a level |

## GM, moderation and engine messages (Phase 9 group G12, K383)

| Value | Where | Why this value |
|---|---|---|
| the `NMT_CloseReason` of a logout, a zone or channel change and a kick says `HostClosedConnection` | `ro_game::zone::udp_join::CLOSE_REASON` (P9-509) | the engine's name of a close the server chose (`ENetCloseResult::HostClosedConnection`); the recorded close reasons (3 of 200 bits, s2c, 2026-12-22, `docs/phase-9/re-nmt-closereason.md`) are masked, but 20 characters and the end mark fill exactly 200 bits |
| 4,096 quest events may wait for the database; a fuller queue loses the line, which is logged | `ro_server::quest_log` `QUEUE` (K388) | an accept is rare beside a move; four times the queue of the play events |
| `ClientReceiveLocalizedMessage` (Switch 4, class `ModularPlayerCharacter_C`) is sent once after each loot pick-up (`DropItemSucces`) and each experience change (`ChangeExpClinet`) of the player, after no other event | `ro_game::zone::udp_join` `localized.rs` (P9-509, G12) | the two gameplay events that most often came right before the official calls and that this server sends (79 and 43 of 728, `docs/phase-9/re-clientreceivelocalizedmessage-switch.md`); the anti-cheat messages before others are not sent here; the recording does not show whether every such event has one |
| its player states and context object are empty; the `EngineMessage` variant (18 official calls) is not sent | the same | the recorded names are masked; the events before the `EngineMessage` calls all come before the other class too, so none pairs with it alone (`MultiCastHideWing` came before it once among six, too few to pair) |

## Lucky draw (P9-490, K247 (1))

The rows of content/0543 carry `row_status` / `row_basis` since content/0564. Only the 21:00 draw was recorded (clan socket, December 2026): its title, its 1 to 10,000 players, its price and its 70 prizes. K362's approval of the Phase 7 values did not name these.

| Value | Where | Why this value |
|---|---|---|
| 10 tickets a player, all four draws | `content.lucky_draw.maximum_tickets_per_player` | the record's `max_unique_user` read as tickets a player (K247 (1)); the SDK's `PerPlayerMaxTicket` is the field, its official value is not seen |
| 60 minutes of sale, all four draws | `content.lucky_draw.duration_minutes` | K247 (1); no record shows when a sale opens |
| 10 s between two tickets | `content.lucky_draw.ticket_cooldown_seconds` | official forum F14797; not measured |
| 1 to 10,000 players at 01:00, 14:30 and 19:00 | `content.lucky_draw.minimum_participants`, `maximum_participants` | copied from the recorded 21:00 draw |
| 10,000 gold at 01:00 and 14:30, 100,000 gold at 19:00 | `content.lucky_draw_cost` | the user's prices (K247 (1)); no record of these hours |
| 10 prizes at 01:00 and 14:30, 30 prizes at 19:00, one Nyra Container each | `content.lucky_draw_reward` | K247 (1): the 10 and the 30 are guessed |
| `EventStartTime` of `Client_SetLuckyDrawDetails` = the end of the sale less the draw's length | `ro_game::world::event::lucky_draw::details` | the round keeps its end only; no recording holds the call (K359 sweep, K363); kept by K387 (6) |
| no participant in `LuckyDrawSettings.Participants` | same | other players' identities do not leave the server (Phase 7 Task 30a); kept by K387 (6) |
| without a running round, `Client_SetLuckyDrawDetails` carries 0 and empty lists | same | the struct must be sent; what the official server sends then is not known; kept by K387 (6) |
| the meanings of `LuckyDrawParticipantInfo`, `LuckyDrawParticipateItemGroupInfo.RewardID` (0 = the price) and the item flags of `LuckyDrawParticipateItemInfo` | `catalog/udp/structs.toml` | read from the 17.0.1 SDK names and the clan socket's keys |
| a details request within 500 ms of the last one is not answered | `ro_game::instance::event::lucky` (`REQUEST_INTERVAL`) | the pace of the ticket requests, counted apart |
| a `Server_GetSpinboardGroups` within 500 ms of the last one is not answered | `ro_game::instance::event::spin_groups` | the pace of the lucky draw's requests; each answer is a packet |
| the Kill Coin goes to the killer and to each living party member in the instance within 50 m of the victim, one each (`EventKillCoinsPerKill`) | `ro_game::instance::kill_coin`, `ro_game::event::kill_coin` | PN 10.0.6 says "each kill drops 1" and "in a party you need to be close to your party members"; who of a party takes it and the distance are not published; the 50 m are the party range of the gold and the action points |
| a kill gives coins only when the same-victim limit rewards it | same | every other PvP reward follows the limit (Phase 3 Task 26) |
| "while a lucky draw is active" = a lucky draw event among the running events of the instance | same | the round sells tickets as long as its event runs (Phase 7 Task 30a) |
| a coin that does not fit into the bag is not given | same | as a check point gift of the mount race; the official behaviour is not known |
| not built: the morning draw gives coins only in the central region of Death Valley (PN 12.0.0 item 19) | - | no draw of today's official calendar (14:00, 19:00, 21:00, 01:00) is a morning one, and the bounds of the central region are not known; a question to the user (`.superpowers/sdd/notes/p11-wp-d.md`) |
| a join that names an option the draw does not list (item or pieces of one ticket) is refused with `InvalidItem` before a seat is held; a ticket request without an option (the zone's `Server_RegisterLuckyDrawEvent`) pays only in a draw with a single option | `ro_game::world::event::service::lucky` (`entry_option`), `ro_server::games` | RE E8: the client's join names exactly the chosen option `{type, item_id, quantity}`; the refusal code and the zone path's rule are ours |
| a player with several tickets may win several prizes, one per ticket: each prize draws one ticket, which leaves the draw (method 2) | `ro_game::world::event::lucky_draw::winners`, `game.lucky_draw_ticket.winning_groups` (game 0975) | official: "users with more than one ticket can win more than one prize" (`/events/lucky-draw`, 10 Nov 2022); that a ticket wins once (draw without replacement) is ours |
| the prizes and refunds of a round go into the My Orders box (K409 (9)); an item that finds no free slot of the 256 waits for the bag in the pending store | `ro_db::repo::lucky_box`, `ro_game::world::event::service::lucky` | official: the Auction House inbox (F19479; `/events/lucky-draw`: history); what the official server does with a full box is not known |
| an item of the box is made at the end of the round (its time starts then), as a pending reward is made at its delivery | `box_lines` (`world::event::service::lucky`) | the official time of making is not known |
| taking a lucky draw entry is logged as `LuckyDrawWinner` / `LuckyDrawCancelled` (items `EGiveItemType`, gold `EGoldLossType`) with no counterpart | `ro_game::social::market::judge::collect` | the client's own names of those gains; the pending store used the same |

## Spin board (P9-271, K247 (2))

The publisher's twelve rewards of the 5,000,000 gold wheel (PN 11.0.4) came without chances; the shares are the user's guess (K247 (2)). Only this wheel is on (P9-256).

| Value | Where | Why this value |
|---|---|---|
| scrolls 60 % together (four rows of 15 %), Nyra items and the enhancer 25 % (the enhancer's three strengths share one chance), Royal and Celestial Chest 10 %, cloak, crystal and charm 5 % (weights out of 10,000) | `content.spin_board_item.drop_weight` (content 0543) | K247 (2); no official chance is published and no spin was recorded |
| level 80, 50 spins a day and character, one piece of each reward | `content.spin_board_group`, `content.spin_board_item.item_count` (content 0543) | K247 (2) (decided); kept here so that a recording checks them with the chances |

## Gift window of a room's result (G4, `GiftWidget`)

The record and when it is sent are known (`docs/phase-9/re-g4-giftwidget-when-sent.md`); its texts and values are masked in the one recording.

| Value | Where | Why this value |
|---|---|---|
| `WinnerText` = the winning team's name, or the winning player's; empty for a draw or no winner | `ro_game::event::gifts::winner_text` | read from the name; the recorded text is masked |
| `Description` = the event's name | `ro_game::event::gifts`, `ro_game::instance::event::gifts` | the recorded text is masked |
| `RoomType` = the room's zone `RoomType`, as `ClientEventStartNotify.RoomType` and the 0x31 block (P11-028) | same | the level's room actor sets it in ten levels (Dungeon in the eight dungeon levels, PartyvsParty in L_8v8Arena and L_MageTournement, as `zone_definition.room_type` holds it); the six event rooms (Blood Valley, Crystal Fortress, Inferno, Death Match, Snowball, Mount Race) set none, so they carry the native `MMOEventRoom` default, Event as the zone rows hold it (guessed); L_CastleDefenceWar has no room actor (guessed). The recorded values (the Land of Despair gift window of 2026-12-26, the Snowball start notice of 2026-12-25) are not decoded yet: `ro-pcap walk-zone` prints both records since BATCH26 (a queue job) |
| the list holds the item lines paid with the result; gold, experience and points are left out | `ro_game::event::gifts::gifts_of` | `EventGift` holds items only |
| a member paid no item gets no window; the window follows the paid result (`ClientGameEnded`) | `ro_game::world::event::service::rooms` | one recording, before the teleport out; the order beside the result is not decoded |
| `EventGift.ExpirationTime` is the reward line's own value (0, minutes after delivery, or Unix seconds) | `ro_game::event::gifts` | read from the name |

## Castle war, Sevenfold and king's title records (K383, G5)

| Value | Where | Why this value |
|---|---|---|
| `Client_SevenFoldStatusUpdate.OwnerNation` 0 without an owner | `ro_game::event::status_wire` | no source gives the value the official server sends then |

## The engine's streaming status at the join (K385 section F, P9-345)

K385 section F (`docs/phase-9/re-k385-section-f-reopens.md`) corrects K320: the official server sends `ClientUpdateMultipleLevelsStreamingStatus` (1 bit) and `ClientFlushLevelStreaming` (0 bits) in every recorded session of 2026-12-22 to -26, 1 to 5 times a session, at the moment of `ClientEnableNetworkVoice`.

| Value | Where | Why this value |
|---|---|---|
| both are sent at every join (a login, a zone or channel change), right after `ClientEnableNetworkVoice` and before `ClientCapBandwidth`, in that bunch: the status first, then the flush | `ro_game::zone::udp_join` (`join_write.rs`), `player::rpc_out` | the engine's `GenericPlayerInitialization` calls `ReplicateStreamingStatus` after the voice; the recordings show the same moment and as many sends as joins |
| the status carries an empty list (the parameter not sent) | `rpc_out::levels_streaming_status` | every official send is 1 bit, the parameter at its default |
| they are sent on every level, Narun Tower included, and never on a floor change inside the tower | the same | the engine skips a level with `bUseClientSideLevelStreamingVolumes` (the tower sets it), but no recording enters the tower; `ClientUpdateLevelStreamingStatus` stays never sent (K320) |


## World events run by the director (K390 (3), `docs/phase-9/world-events-plan.md`)

| Value | Where | Why this value |
|---|---|---|
| a Sevenfold that goes on after a restart begins again with its monument standing | `ro_game::world::event::service::world_events` | nothing can make the monument fall yet (RE open), so nothing is lost; the stored fall comes with the monument |
| the clients hear the Sevenfold status at each change and with their request for the event map (`ServerGetEventStatusMap`) | `ro_game::instance::event::world`, `zone::udp_join::join_write` | no recording shows when the official server sends `Client_SevenFoldStatusUpdate` |
| the Sevenfold monument stands all the time in its level (it is a level pawn); a kill counts only while an occurrence waits for it, else it comes back by its respawn time | `ro_game::instance::event::world::monument_died`, `npc::attach::spawnable` | the official server's behaviour outside the occurrence is not known; the level places one monument |
| the castle war's crystal and doors and the Sevenfold monument spawn like a field slot of one body at their placement | `ro_game::npc::spawn::schedule_first` | RE G5E-Q1 names them AI pawns placed in their levels; how the official server brings them in is not recorded |
| the Five Clan crystals spawn at their five placed points like a field slot of one body, all the time, as spawned actors | `ro_game::npc::spawn`, `npc::attach` (`SpawnerClass::is_event_pawn`) | RE-TA-6 reads them as spawned by the game mode; when, and whether the client keeps the placed ones, is not recorded |
| the clan that holds the crystal (the attacker at it, else the owner) and its allied clan (P11 WP-E: the holder's side, PN 12.0.0) come back at one of the two points inside the castle (`IsZoneOwnerArea`), drawn at random; the town return takes them there too; nobody else ever lands at those points (`ZoneTable::town_points`) | `ro_game::teleport::town::points_of` | RE G5E-Q2 names the points; which of the two the official server picks, and whether the ally uses them, is not recorded (PN 10.0.0 names only the clan that destroyed the crystal) |
| a placed pawn respawns after its `ActorRespawnTime` (the doors' 3600 s), else after the character's `RespawnTime` (20 s: the crystal and the monument), with `OnDeathDisappearTime` (60 s) as its corpse time | `ro-import level-spawner` (`Spawns::Pawn`), `content.spawn_point_entry` rows marked guessed | how the official server respawns them is not recorded (export v9 values) |
| a player the castle war puts out goes home from its room, as one that leaves it, to where it came from; the leave does not count as its own (K399 (1)) | `ro_game::instance::event::world` (`put_out`) | the official destination is not recorded |
| a player put out of a fight outside a room (the Five Clan arena's channels) goes to its nation's town in Narungard (5000) | `ro_game::instance::event::world::PUT_OUT_ZONE` | the official destination is not recorded |
| the castle gate's class checksum 0x035597b1: AICharacter_C's 0x5347882e (BP_NPC_Base_C's 0x3d06ca97 unfolded by [SpawnSSid int32, IsNpcSleep bool]) with DoorStatus bool folded on | `catalog/builds/*/udp/classes.toml` `BP_CastleDefenseWarInteractableDoor_C`, `tools/build-layer/class_checksum.py --unfold` | no recording of the castle war; the type spellings of BP_NPC_Base_C's two properties decide it |
| the castle gate's relevancy (cull distance 80 m, 5 updates a second, not always relevant) | `catalog/udp/facts.toml` `udp.relevancy.bp_castle_defense_war_interactable_door_c.*` | the values of BP_NPC_Base_C, its sibling under AICharacter_C, until a live read of the door's class default |
| when the crystal falls, every castle gate closes for the new holder (destroyed ones come back closed) | `ro_game::instance::event::world` (`crystal_died`), `event::castle_war::gates` | PN 10.0.0 item 19 names the respawn of destroyed gates, not the open state |
| the castle war's zone is 5000, the number the level `L_CastleDefenceWar` itself says, an event level of Narungard's zone fought in a room of its own (K399 (1)) | content 0921, `level_spawner/settings.rs` `CASTLE_WAR_LEVEL` | the wire number is not recorded; the level's ChatArea Zone Info names 5000 |
| one registered player is enough for the castle war's room, which takes every registered player up to the war's seats | `ro_game::world::event::service::registration` (`CASTLE_WAR_LEAST_PLAYERS`) | the official texts name no least number; the war's machine keeps out who may not fight |
| a clan's place for the first 15 is the clan place the ranking service last gave the player (`ranks.knights`) | `ro_game::instance::event::world::seat_in_the_war` | the official "common" clan ranking is race-agnostic (PN 10.0.0); ours is the ranking service's clan board |
| a player takes its seat when its clan is known in the war's zone, and a clanless player is put out at each change of the war's status | `ro_game::instance::event::world` | the clan reaches the instance after the entry; the official moment is not recorded |
| ~~the new owner of the castle has no alliance until the clans tell it~~ resolved (P11 WP-E): the new owner is written with the alliance its players brought into the war (PN 12.0.0: the owner and its ally defend) | `ro_game::world::event::service::world_war::write_owner` | — |
| the war's two sides (P11 WP-E, PN 12.0.0/12.0.1): the side that holds the castle (the clan at the monument, else the owner, and its alliance) is team 1, every other clan team 2 (friends of each other); the sides follow the holder when the monument changes hands | `ro_game::event::castle_war::war::CastleWarView::side_of`, `instance::event::world::write_war_sides` | official rule; that the holding side moves with the monument is the user's reading, K410 (11) |
| nobody fights during the castle war's preparation | `CastleWarView::side_of` | as every other event's room; no official text says |
| the first teleport point (start and relog, PN 10.0.0 item 18) is the level's first outer start point by actor name (`PlayerTown2` of `L_CastleDefenceWar`) | `ro_content::ZoneTable::first_teleport_point`, `world::event::service::registration` (`room_of`) | the level has nine outer points; which one the official server calls the first is not recorded |
| when the castle changes hands every living player in the war's room lands at its own revive points at once (the holder's side inside, the others outside) | `ro_game::instance::event::world::send_everybody_to_the_base` | PN 12.0.1 says "sent to the base area"; the moment and the points are not recorded |
| a refused castle war skill (Stealth Potion; Bloodlust, Curse, Great Cause at a gate or the monument) gets the area rule's refusal | `ro_game::magic::gates::castle_war_rule` | PN 10.0.6 item 11 names the limits, not the answer |
| the castle tax's week starts on Monday 00:00 Turkish time; the share collected in it reaches the balance at the first minute of the next week | `ro_game::world::event::schedule::week_start`, `world::event::service::castle_tax` | PN 10.0.6 says "on a weekly basis" only |
| the castle war every two weeks from Saturday 9 Jan 2027 21:30 (UTC+3), the guide's week (K409 (6)) | content 0980, `level_spawner/room_events.rs` `CASTLE_WAR_EVERY_TWO_WEEKS` | the hour is official, the week the guide's (riserehberi.com) |
| the castle's preparation and fight are the definition's 10 and 60 minutes, one after the other | `ro_game::world::event::service::world_events::war::begin_war` | official (forum 20959, PN 10.0.0), `observed-old` |

## Live-reflection parameters of build 3794 (Phase 9 live rows)

The peer read the parameter types of these RPCs from the running 17.0.1 client (`docs/phase-9/re-live-reflection-rpc-params-20261227.md`, `docs/phase-9/re-g1-2-competematchreward-eventgift.md`, `docs/phase-9/re-reb2-collectionrace-luckystatus.md`). The types are verified; the meanings below rest on the parameter names and are `guessed` in the catalog.

| Value | Where | Why this value |
|---|---|---|
| `Server_LuckyDrawClose.IsRollAndClose`: true = roll, then close; false = only close | catalog `SocialSystemComponent_C.Server_LuckyDrawClose`; `ro_game::gm::NotOffered::LuckyDrawClose` | the name and the peer's reading; the server decodes it and does not use it (the lucky draw buttons are not offered) |
| `Server_LuckyDrawSession.LuckySessionID` (int64 ids) names draw sessions, `LuckyDrawID` the draw | catalog `Server_LuckyDrawSession`; `NotOffered::LuckyDrawSession` | the names; decoded and not used |
| the GM's line for both: "Lucky draw: the draws open and close by their schedule; this button does nothing here. Nothing was changed." | `ro_game::gm::NotOffered::text` | the line Open and Clean already give; the official server has no such line |
| `UpdateZoneBonusByZoneID.iBonusRate` is a percentage, `eBonusType` the bonus kind | catalog `UpdateZoneBonusByZoneID` | as its two siblings `Server_GmActiveGameBonusEvent` and `…Global…`; a c2s call with no client caller, logged only |
| `Server_PartyLeaderGetRoll.MinValue` and `MaxValue` bound the leader's roll | catalog | the names; the answer record is open, so the call is not served |
| `ClientPartyListTarget.Level` and `GlobalMessageClinet.MessageLog`, `ClientWasKicked.KickReason`, `ClientReturnToMainMenuWithTextReason.ReturnReason`, `Client_PossesRiverMessage.MessageRiver`, `EventCompleteMatchReward.PlayerName` are source texts (`ftext_source`, history Base) | catalog | in a record the server sends, the server chooses the FText form; Base is the form the official server is recorded sending (fish messages, `AddInfoLogWindow`); none of these records is sent yet |
| `Client_UpdateAcceptedListTarget.IsRemoved?` true = leaves the list; `PlayerID`, `PlayerLvl`, `PlayerName` the player | catalog | the names and the clan removal call `('', 101, 0, id, true)`; not sent |
| `PartyLootNotification.ItemId`, `Count`, `Name` (the member who got it) | catalog | the names; `slot` stays without a meaning (box or inventory slot is open) |
| `ClinetMonsterLocation.ID` the monster, `MonsterLocation` its location in uu | catalog | the names; the request it answers is open |
| `ChatWhoResponse.NumberOfPlayers` the online count | catalog | the name; its trigger is open |
| `ServerPlayerRocoItem.itemslot` the inventory slot of the coin item | catalog | the dialog that sends it (kind 114, K210 (5)); `ItemNum` is the coin's item number: **observed 2026-12-19** (our own client's one call: `ItemNum` 508160105, the item of the dialog; P11-062, `docs/phase-11/p11-062-roco-item-num.md`); the catalog text follows with the next codegen batch |
| `Server_PossesRiverSlot.PossesObject` the river area taken | catalog | an `MMORiverArea` reference; the flow is open |
| `EventCompleteMatchReward`: one entry per player, the name and the reward items | catalog struct `EventCompleteMatchReward` | the member names; whether the list holds winners or every player is open |
| `LuckyDrawRollResult.Status` is a `LuckyDrawResultType` value | catalog struct `LuckyDrawRollResult` | the SDK names the backing enum; its values are open |
| a GM's (`Server_GmDisconnectPlayer`) or the admin API's kick sends `ClientWasKicked` just before the close reason, with "You were removed from the game by an administrator." (key `KickedByAdministrator`, no namespace, history Base); other kicks (the violation policy, a closing room, a duplicate login) send none | `ro_game::zone::udp_join::KickNotice`, `UdpSession::say_kicked` | K393: the user asked for our own short text; no recording shows the official server sending it; one kind, since the panel's and World's kicks both come from an administrator (World's order also carries the maintenance move-out of `ro-server/src/outage.rs`) |


## Mount race (K390 (3), docs/phase-9/mount-race-plan.md)

| Value | Where | Why this value |
|---|---|---|
| "an active mount" of the race is a registered mount whose time has not passed | `ro_game::animal::has_living_mount` | the guide names no more; whether a mount must be out or only owned is not said |
| the line for a rider without a mount: "You need a mount for this event." | `ro_game::event::registration::RegistrationLine::text` | our text |
| a check point gives each rider one gift per race, and every box is back for the next race | `event::mount_race::racing` | `canTakePuzzleActorReward` is native and was not read (RE c1cc5c485) |
| a check point gift that does not fit into the bag is not given | `instance/event/race.rs` `race_gift` | as a spin of the wheel is refused; the official handling is not known |
| known gap: a taken check point stays visible on the client | `instance/event/race.rs` | this server replicates no `GiftBox_C`, so it cannot destroy the box there |
| `ClientUpdateRaceRank` goes out at most once a second, when the order changes | `event::mount_race::racing::RANK_INTERVAL` | no recording of a race |

## Titan's Arena, the Five Clan crystal (K394, the official rules of PN 10.0.0, 10.0.4, 12.0.1 and forum thread 20957; docs/phase-9/world-events-plan.md)

| Value | Where | Why this value |
|---|---|---|
| a clan takes part by a member that enters and takes the lowest free base; a run without any clan at the end of the preparation is cancelled | `event::five_clan::FiveClan::enter`, `advance` | as the castle war; the official text names no start rule |
| when the time is up before the boss dies, nobody wins | `FiveClan::advance` | the official text names only the boss's death |
| at the 20 % stage a tie in players goes to the clan of the lowest base | `FiveClan::boss_health` | the official text names no tie |
| a clan or character back after its 5 hours has no losses or deaths | `FiveClan::enter` | the official text says only that it is out for 5 hours |
| a crystal whose point names no base belongs to the base nearest to it (every crystal of export v10 names its `PlayerTown_C`, `spawn_point.parameters.base_actor`) | `instance::event::five_clan::five_clan_crystal_died` | a fallback only |
| 60 minutes from the map's opening | content 0912, 0985 | as the castle war; no official length |
| the boss's moment is drawn evenly between 5 and 7 minutes after the map opens, to the second | `event::five_clan::FiveClan::draw_boss_delay`, content 0985 (`boss_delay_seconds`) | forum thread 20957 gives "between 5 and 7 minutes", not how the moment is chosen |
| the doors that open with the boss are the bases' firewalls: until the fight begins every gate stands and no base timer runs | `instance::event::five_clan::five_clan_bases_look` | thread 20957 says only that the doors open with the boss |
| the 72 hours of a slain boss run across fights and are forgotten at a server stop; a boss not back at the fight's start comes when its hours are over | `event::five_clan::FiveClan::view` (`boss_due`, `after_slain`) | PN 10.0.4 names the 72 hours only; every boss's wait is forgotten at a stop (K64 D4) |
| the boss comes once per fight, all at once and without respawn, and goes with the run | `instance::event::five_clan::bring_five_clan_boss` (`AttachMode::Once`) | thread 20957 names its appearance only |
| a Summoning Scroll is refused for a caster in a base too, and as a whole when one member it would bring stands in a base | `Instance::forbids_party_summon`, `cast_landing::teleport_blocked` | thread 20957 rule 7 names the player in the safe zone as the one who cannot be teleported |
| the Titan War punishment (`PunishmentTitanWar`) keeps a player out | `moderation::punishment::Forbidden::TitanWar` | Titan's Arena is the mode's zone |
| a player put out goes to Narungard; the clan rank is the one the ranking service last told the player; a crystal's fall kills its clan's players in the zone without a killer | `instance::event::five_clan` | as the castle war |
| `SetFiveClanCrystalClass` goes once per fight, as soon as the player's clan has its base | `instance::event::five_clan` | RE FC-CLASS: the official trigger (BeginPlay or the match start) is not read |
| the boss's share is read once a tick in the instance and sent when it is lower than the last one sent | `instance::event::five_clan::five_clan_pass` | the official text names the shares, not how they are read |
| a base's timer starts again from nothing once the base is empty; a base counts every living player standing in it | `event::titan_base::Bases::look` | the official text names the start and that it runs on, not its reset nor whose players count |
| the class network checksum of `FiveClansTownArena_C` is 0x7ee03db2, computed from the AActor checksum and `CurrentGateState` (no recording) | `catalog/builds/*/udp/classes.toml` | the checksum is not in the cooked asset |
| a dead fighter revives at the base point of its clan's base (bases by the actor names of the level's start points) | `instance::event::five_clan::five_clan_revive_points` | until G5's `PlayerTown_C.FiveClanCrystal` link names each base |

## Panel mails (K395)

| Value | Where | Why this value |
|---|---|---|
| the warning mail of a begun protection password reset: its subject and text in English and Turkish, plain, without a link | `ro_login::panel::recovery::seal_reset_warning` | K395 asks for a plain warning; the words are ours |

## The zone ranking's line, `USER_RANKING` (P9-497, Phase 9 group G6)

The meanings are RE 3daca1a05 (`docs/phase-9/re-p9-497-user-ranking-struct.md`); the ranking window reads none of these three fields (RE 7-20), so no player sees them.

| Value | Where | Why this value |
|---|---|---|
| `m_socketID` = the player's session slot (`session_idx`) | `ro_game::zone_ranking::RankedPlayer::of` | the RE names the field the connection (socket) id, not the character id; our connection id is the session slot an instance gives the player, as `NativePlayerState.SessionIdx` carries it; that the official number is the same is ours |
| `m_bEventRoom` = the room number of the player's event-room seat, 0 outside a room | `ro_game::zone_ranking::NO_EVENT_ROOM` | the RE reads 0 as none (the open world); the 0x31 block's `RoomID` says none with -1, so the none value rests on the RE's reading alone |
| `m_iLoyaltyPremiumBonus` = 0 | `ro_game::zone_ranking` (`Line::row`) | the SDK names it the premium's loyalty bonus; our line's points (`m_iLoyaltyDaily`) already hold the premium's part of each kill (`gain::kill_battle_points`), and whether the official sends that part again or the premium's per-kill bonus is not read |

## Security review fixes (P9-517 part B, 2026-12-28)

The engine closes a UDP connection only when bad packets keep coming faster than a quota (RE `docs/phase-9/re-p9-593-malformed-datagram-handling.md`); its values sit in a server config the client does not ship. The side services' rates follow the clan requests' guessed rate.

| Value | Where | Why this value |
|---|---|---|
| 16 bad packets a period (`EscalateQuotaBadPacketsPerSec`) | `ro_net_ue::fault::BAD_PACKETS_PER_PERIOD` | a correct client sends none; a burst of a few lost or mangled datagrams stays far below it (P9-593) |
| a period of 1 s | `ro_net_ue::fault::BAD_PACKET_PERIOD` | the engine's quota is per second (P9-593) |
| 3 periods over the quota close the link (`EscalationCountTolerance`) | `ro_net_ue::fault::BAD_PERIOD_TOLERANCE` | one bad second does not cost a player the game (P9-593) |
| 10 s without a period over the quota start the count again (`CooloffTime`) | `ro_net_ue::fault::BAD_PACKET_COOLOFF` | far-apart bursts never add up to a close (P9-593) |
| 2 item-recovery or ticket requests a second and socket, bursts of 12 | `ro_social::recovery` and `ro_social::tickets` `RATE` | the clan requests' rate (`clan::seat::RATE`); each request reads the database (P9-595) |
| 8 handshake datagrams per assumed player of an address in 10 s, for addresses without a link | `ro_game::zone::source_gate::SourceShares::handshakes` | a handshake takes two, a restarted one two more, a lost answer is sent again; the RestartHandshakes' share (P9-596) |

## Matrix-86, SocialSystemComponent_C results (RE 978889eb7 and 110952233, group G6)

| Value | Where | Why this value |
|---|---|---|
| a ticket's answer goes as `Client_LuckyDrawInterplayResult` when its code is one of the Interplay handler's cases (Unknown, InvalidItem, InvalidItemAmount, InvalidCharacterStatus, Success, PlayerWalletNotRegistered, LuckyProcessError, RegistrationError), else as `Client_LuckyDrawResult` | `ro_game::instance::event::lucky` (`is_interplay`) | the RE names Interplay the acknowledgement of a participation and Result the outcome, and lists the Interplay handler's cases; which cases the Result handler has is not read, so the split by the Interplay cases is ours |
| `Client_ClanNameChangeResult` comes after the payment's inventory records | `ro_game::item::notice` (`TxnNotice::ClanRenamed`) | the RE gives the code, the receiver and the trigger, not the order beside the inventory records; the item's slot is already empty or smaller when the window reads it |

## Phase 9 matrix audit M2, K403 (2026-12-28)

| Value | Where | Why this value |
| --- | --- | --- |
| `SendMyInfo` and `SendSkillPoint` go after the answer of a stat or skill point change (a spent point, a preset, a reset) | `ro_game::instance::points` (`tell_points`) | K403 (2); no recording shows when the official server sends them |
| `SendMyInfo.exp` and `MaxExp` are the decimal numbers as text | `ro_game::progression::records` (`my_info`) | the client passes them to `SetExpValue` / `SetMaxExpValue`; the form is not read |
| `SendSkillPoint.SkillPoint` holds every `skill_point` column in order (free points first) | `ro_game::progression::records` (`skill_point_info`) | the client calls `SetSkillPoint(index, value)` per element; that its index is the column's is not read |
| the reason "The connection broke the game's rules." of the `NMT_SecurityViolation` before a violation close | `ro_game::zone::udp_join::SECURITY_VIOLATION_TEXT` | K403 (3); the engine's text is the server's own, none is recorded |
| the `LootError` texts of a refused pick-up ("There is no room for this item.", "This item was taken already." and the rest) | `ro_game::loot::pickup::LootRefusal::text` | K404 (2); no recording holds an official text |
| `Client_LuckyDrawRollingResult` carries `Status` Success and empty winner and reward lists, to every ticket holder of a drawn round | `ro_game::instance::event::lucky` (`rolled`) | K403 (1); the client reads none of the struct, the winners stay on the server (Phase 7 Task 30a) |
| a refused clan rename with the item is answered `Client_ClanNameChangeResult` 1 (a wrong length), 2 (no clan), 3 (a taken name), 4 (any other reason) | `ro_game::social::clan::wire::rename_error_code` | the client's switch and its four texts are read (matrix-86 #65), but which case logs which text is inferred from the jump order |
| a refused rename names no clan (empty `NewClanName`) and no item slot (`UsedCouponSlot` -1) | `ro_game::social::clan::wire::rename_refused` | the client logs only the code's text for 1 to 4; no rename item was used |

## Event rewards, the death match class and the New Year monsters (Phase 9 sweep, agent C8)

| Value | Where | Why this value |
|---|---|---|
| `Client_GiveResultEventCompeteMatchReward` lists the winners of the room's pool (0 to 3 random players inside at the end, PN 11.0.0), one entry each with the line it won | `ro_game::event::gifts::pool_winners`, `Instance::show_pool_winners` (P9-556) | the RE gives one `EventCompleteMatchReward {PlayerName, rewardList}` per winner and `ExchangeRewardItemInfo` carries a pool row's `Droprate`; which winners it names is not recorded |
| every member of the room in the instance gets that record; a room whose pool paid nobody sends none; it goes after the result is paid | the same (P9-556) | the window (`WBP_Event_Reward`) lists the winners, so everybody can read it; nobody saw the end of such a room |
| the winner's name as a source text with an empty key; the four rune slots of a won item locked | `ro_game::event::gifts::pool_winners` | a player's name is no text of a table; a created item has four locked slots (the pool rows hold exactly that, `pool_rows_hold_locked_rune_slots_only`) |
| `playerAt` refused at level `high` | catalog key `refusal` (P9-561, K398 (1)) | no Blueprint caller and no name in the 2026-12-23 binary: only a changed client sends it |
| `IsResetPosition` is loaded and used by nothing; its meaning is open | `ro_content::LevelRuleTable::resets_position` (P9-532) | K406 (official play) replaces K404 (3) for it: a player who logs out and back in continues where it left on every map |
| `IsAlwaysSpawnTown` true: a landed revive skill offers nothing, so the dead revive in town only | `ro_content::LevelRuleTable::revives_in_town_only`, `Instance::offer_revive` (P9-532) | K404 (3): by its name; the only such row is L_RiseOfChampions, a level the client does not ship |

**The New Year monsters (P9-272).** The Phase 7 guesses for Snowman 62002 and Chestmunch 62006 (attack 21, defence 388, evasion 1, attack interval 1.4 s, base experience 6) are superseded by the content: level 70, health 200 and mana 25 observed in the official recording of 2026-12-22, experience 69 by the K161 rule r9 (content 0177, guessed), attack 1701 and defence 513 by the rule of K244 (3) (content 9005, guessed), the Snowman's attack interval 2255 ms (content 9009, measured 2026-12-25, rough, 8 observations, guessed), and the fixed 20 per basic hit (content 0542). Of the K357 data the Snowman's attack of about 107 (2 hits) is not in a migration. Santa's facing is the server's (RE `re-c5-p9-272`) and stays guessed.

## Security review part A, web shop and panel (P9-613, P9-614, P9-618, group C4)

| Value | Where | Why this value |
|---|---|---|
| a gift to a character that cannot use the product is told "This character cannot receive a gift.", the text of a name that does not exist | `ro_server::web_shop::gifts` (`recipient`) | a free refusal must not tell that a name exists or narrow its nation, class or level (P9-613); the official shop's own answers are not known |
| a purchase's or gift's request key is kept one hour after its request began; 16,384 keys at most, the oldest finished one goes beyond it; a key has 16 to 64 letters and digits | `ro_login::webshop::requests` (`KEY_LIFETIME`, `MAX_KEYS`, `MIN_KEY_CHARS`) | far beyond a retry after a lost answer; the page draws 32 hex characters (P9-614) |
| a request whose key still runs is told "This purchase is still running. Look in your orders box in a moment." (Turkish: "Bu satın alma hâlâ sürüyor. Biraz sonra siparişlerinize bakın."); a key no page of ours draws is told "The purchase was refused." | `ro_login::webshop::requests` | our texts (P9-614) |
| only a proxy on this machine (loopback) may be trusted; only the last entry of its one configured header is read | `[panel.trusted_proxy]`, `ro_login::forwarded` | a proxy elsewhere would still be one address for the connection places, and any host whose header is believed names whatever address it likes (P9-618) |



## Death match and Snowball War rooms in the zone information (C8 sweep, group G2)

| Value | Where | Why this value |
|---|---|---|
| a death match room announces `is_death_match_mode_active` with `death_match_preset_event_id` = the set of its characters (1 at level 85, 2 in the 17:00 round at level 65) | `ServerEvents::with_room`, `RoomMode::of` | no recording has a death match room (RE P9-143: zone 18000 has no frame); the Snowball War's own values are observed (snow war flag, death match flag off, set 3 in zone 18501, recording of 2026-12-25) |
| the points reset gates follow the room's mode as the player was told it | `Instance::special_mode` | the client's point bodies read the same flags |

## Skill matrix sweep S1 (2026-12-28)

| Value | Where | Why this value |
|---|---|---|
| a use of an item outside its `ReqLevel`..`ReqLevelMax` is answered by the line "Your level= N must be Minimum =A  Maximum= B !!" (s2c 0x27/0x15, `ErrorMsg`, `Error`, the `Status` group) before the failed s2c 0x20 | catalog `tcp.write_log.item_level_text`; `Player::item_level_line`, `magic::flow` | the text is the client's own (`CheckSkillPrerequisites_Log01`, 17.0.1 locres); that the official server sends it at this refusal, and in the form of the recorded refusal lines, is not recorded. The refusal itself follows the item's columns and the reference server's item use (HDKO `Upc::CanUseItem`, the level window) |


## K398 event trade (the event trade windows, K398 (4); docs/phase-9/event-trade-windows.md)

| Value | Where | Why this value |
|---|---|---|
| a Clan window needs two clan leaders of two clans, a Party window two party leaders of two parties | `ro_game::trade::event::leaders_fit` | the server half of `SendServerTradeTarget` checks no leadership; the clan window has a `ClanLeaderOkey` button and the party window lists both parties; the native `ExchangeAgree`'s type switch is unread |
| `ReadyActivateClinetSend(kind)` goes to both sides once both gave their OK | `ro_game::instance::trade::offers` (`trade_decide`) | the window keeps the Ready boxes hidden until it (RE-C7-2, RE-C7-3); that it waits for both OKs follows `TradeStatus` (OKEY 4 before PVPREADY 5), the native body is not in the client |
| the party window's OK checks no party size | `ro_game::instance::trade::offers` (`trade_decide`) | the official server half of `ServerTradeDecide` for Party compares `PlayersCount` with the party-versus count; the count's source is unread |
| `RESTART_QUIET` = 2 s: a restarted handshake moves a link only when the link's address has been quiet that long | `crates/ro-game/src/zone/endpoint_udp/handshake.rs` | P9-598: a real change of address silences the old one; the client repeats its RestartResponse until it is answered (the row proposed 1 to 2 s) |
| a RestartHandshake budget of its own, of the same size, for the client ids of attached links quiet for `RESTART_QUIET` | `ro_net_ue::StatelessHandshake::on_packet_awaiting` | P9-597: spoofed packets that use up the common budget never starve a client whose address changed |
| a walkable floor rises at most as far as it goes forward (45°): the slope part of the vertical bound is the horizontal allowance | `crates/ro-game/src/movement/rise.rs` | P9-521: the engine's default walkable angle is 44.765°; this client's value was not read (the step and the jump are measured, RE8-9) |
| the king's cape bonus (`UseKingBonus`) only for the holder of the king's own title (title 1) | `crates/ro-game/src/appearance.rs` | P9-601: the titles the king hands out are not the king |

## Monster calibration (K400, Phase 9 D1)

Every value below is regenerated by `tools/monster-calibration/calibrate.py` after each recording; the numbers of the run stand in `data/official-values/calibration/last-run.md` and `docs/phase-9/monster-calibration.md`.

| Value | Where | Why this value |
|---|---|---|
| HP, attack, defence and attack delay of every monster nobody measured | `data/official-values/calibrated-values.csv`, content `9010_monster_calibration.sql` | base(level) x family factor x band factor fitted to every measurement (K400); the form of the base by leave-one-out |
| the fit's weights: good 1, rough 0.7, only seen 0.4, decided 1; 1 pseudo-point of shrinkage; factors kept inside 0.2 to 5 | `tools/monster-calibration/calibrate.py` (`WEIGHT`), `fit.py` (`SHRINK`, `FACTOR_RANGE`) | a single sighting counts, but less than a counted measurement; one wild point cannot stretch a family |
| a defence at the solver's bound of 1500 (or with a lower bound of 0) and the EASY dungeon's monsters stay out of the fit | `calibrate.py` (`DEFENCE_BOUND`, K357 (9)) | the bound is the solver's, not the monster's; dungeon difficulty is reported until a MEDIUM recording (K357 (9)) |
| the drop chance of every slot without a measured or sourced chance | `data/official-values/build-2026-12-17/fitted-chances.csv`, merged into the copy's `drop-chances.csv` and content 9010 | the same item or group measured or sourced on other monsters, else the median of its class (kind and item or group), refined by family or level band with two targets there, else its category, else every target |
| the Skill Book's chance on every monster but the four Death Valley mini bosses: the scroll rate (0.3 % in the first run) | `calibrate.py` (`OWN_ONLY`, `CLASS_OVERRIDE`) | K404 (4): K236's 15 % holds for the mini bosses only; "a lower fitted rate": the book teaches a skill as a scroll upgrades an item, so the scroll class, not the potions' (ITEMBASE kind 97) |
| MP, experience and gold of every monster nobody measured | `data/official-values/calibrated-values.csv`, content `9012_monster_calibration.sql` | the K400 fit (MP and gold by level, experience as a share of the monster's own HP); a hand-written reward of 0 stays (K161) |
| the butchery animals' (55001 to 55009) drop chances: half the fit | `calibrate.py` (`BUTCHERY_ANIMALS`, `BUTCHERY_SHARE`) | K402 (1): they drop a box now and then, not every kill; the share is ours until a drop tally measures them |
| the floor of HP and attack: half of the fitted value | `data/official-values/calibration/floors.csv` (`FLOOR_SHARE`) | the heavy test's line under which a guessed value is "too low" (K400); a measured value is never held to it |
## A refused zone login (P9-509, group G6)

| Value | Where | Why this value |
|---|---|---|
| the close reason `PreLoginFailure` before `NMT_Failure` | `ro_game::zone::udp_join::LOGIN_CLOSE_REASON` | the engine's order and reason for a refused login (UE 5.8 `World.cpp`, the PreLogin failure); the official server's refusal is not recorded, and the text form follows `CLOSE_REASON` |
| "The login was refused. Please log in again." | `ro_game::zone::udp_join::LOGIN_REFUSED_TEXT` (`NMT_Failure`) | our text: the engine sends the game mode's error, Rise's is not recorded |

## The New Year pool of broken items (K412 (3), Phase 11 forum work package group 1)

Official (patch 17.0.0, F 31188, K411 (23)): Common, Rare, Epic and Unique items that break in an upgrade attempt to +7 or
higher during the New Year event go into a server-wide pool as +1; the Christmas present box gives one of them with
10 %, else a Christmas stocking. What the official texts leave open (`docs/data/tables/event_broken_item.md` section 4):

| Value | Where | Why this value |
|---|---|---|
| a drawn item leaves the pool (each row drawn once) | `ro_db::BrokenPoolWrite::Draw` (`drawn_at IS NULL`) | a pool that gives one item many times would multiply items; the K412 (3) suggestion |
| the pooled item comes as a fresh item: one piece, no runes, the item's own duration, no flag | `ro_game::broken_pool::present_opening` | "as +1": the +1 form is another item than the one that broke; the K412 (3) suggestion |
| a box draws the **oldest** undrawn item of the pool (by the time it broke, then its number) | `ro_db::BrokenItemPool::oldest_undrawn` | not published; deterministic, every pooled item reaches a box in the order it broke (a random pick is the alternative) |
| an empty pool on the 10 % roll, and a box opened while no New Year event runs, give the Stocking | `ro_game::instance` `settle_pool_draws`, `open_present_box` | the Stocking is the box's "else"; the K412 (3) suggestion |
| the refined Epic and Unique classes (5, 35) are pooled, as the +1 of their plain form (restored at their first refined step) | `ro_game::broken_pool::POOLED_QUALITIES`, `ro_content::UpgradeTable::first_grade` | a refined Epic or Unique item is still Epic or Unique; its own ladder has no +1 |
| the pool belongs to one occurrence of the event (`event_run_id`); the next season starts empty | `ro_game::broken_pool::running_new_year`, `game.event_broken_item.event_run_id` | the texts speak of the event's pool |
| the New Year event is the event of code `christmas` | `ro_game::broken_pool::NEW_YEAR_EVENT` | the code content 0542 gives the New Year (`event_start christmas`) |
| the wheel's answer names the Stocking as lot 1 (droprate 9,000) and a pooled item as lot 2 (droprate 1,000) | `ro_game::broken_pool::present_opening` | the box has no client lots (`RATE_INFO_EXCHANGE`); the droprates are the official 90 % and 10 % in the ten-thousandths of `loot::chest` |
| a desk failure or a full desk queue keeps the box (not opened) instead of giving the Stocking | `ro_game::instance` `open_present_box`, `settle_pool_draws` | a failed read must not change the odds; the player may open the box again |
| a box whose draw the database refused (another box drew the row first) is kept and answered as refused | `ro_db::POOL_ITEM_TAKEN` | spec 11.4: nothing changes on a refused transaction; the player may open it again |
| "bound" in K424 (4) is read as every flag the trade refuses (bound, soulbound, not-trade and the like); the rule is the trade's own `may_not_be_traded`, which also refuses time-limited and test-shop items | `ro_game::broken_pool::pooled` | a pooled item comes out of a box fresh and tradeable for any player, so only an item its owner could trade is pooled; the user named time-limited and bound items (K424 (4)) |

## Web shop showroom (Phase 11 BATCH17, BATCH18-D; RE-1.1, RE 1444b32a6, RE 704dec615, RE 9be702e4f, RE 58bec2b50)

Official, not guessed: the call `GET <base>/<n>/api.php?session_key=<key>&user_id=<account>&do=order&id=<product
id>&quantity=1`, the session proved by the query's key, `id` the product (listing) id, the answer's keys `type`,
`message`, `success` (a pass flag) and `balance` (Rise Cash), every one a JSON string as the client's VaRest parse
reads them, and `type == "success"` deciding (RE 58bec2b50); the base `GetURLToBrowserByType(4 = URLWebShop)` plus
`ShopBaseOverride`, the number before `api.php` the game instance's `ServerId` (1 on ours) and the list's pages counted
from 1 (RE 58bec2b50, `docs/phase-11/sweep-kismet-static-rows.md` on phase-4-item); the list `do=products&limit=200&page=<n>&
category_id=<id>` answered `{type, success, results[{item_id, item_id_1, id, formatted_price, price_type,
category_id, stock}], page_count}` with integers but `formatted_price`, `stock` -1 unlimited, `item_id_1` the second
item or 0; `do=info` answered `{type, success, balance}` (RE 704dec615, RE 9be702e4f; `ro_login::webshop::showroom`).

| Value | Where | Why this value |
|---|---|---|
| `<base>` is the shop's host (`shop.riseonlineworld.com`) | `webshop::router` (`/{number}/api.php`) | the client takes it from its browser URL table (`GetURLToBrowserByType`), whose value is not read |
| the number `<n>` before `api.php`: any number is taken, none checked | `showroom::api` | RE 58bec2b50: it is the game instance's `ServerId` (1 on ours); the server does not check it |
| `success` is the string `"true"` or `"false"` | `showroom::flag` | RE 58bec2b50: every key is read as a string and `type` decides; the words of `success` are not read by the client and are ours |
| a refusal answers 200 with its text; a call without a live session, beyond the call limit or while World is unavailable answers the shop's own statuses (403, 429, 503) | `showroom::failed`, `handlers::failure_status` | as the page's calls; the client shows "Purchase failed" or "The store did not answer (HTTP ...)" |
| an order of another quantity than 1, another `do`, a repeated or a missing key is refused unread, and the balance is sent with it | `showroom::read` | the client's literals are `order&id=` and `&quantity=1`; never trust the client (R-PROTO-7) |
| the list's pages count from 1; `page` 0, a `limit` outside 1 to 200 and a `category_id` outside the client's 15 values are refused unread; a page beyond the last is empty; `page_count` is 0 for an empty list | `showroom::list_query`, `showroom::listing` | RE 704dec615 sees the client walk the pages up to `page_count` with its own `limit=200`, not the first page's number; a recording of the official showroom confirms it |
| `category_id` -1 lists every product on sale, 17 the page "cosmetics", every other value of the client's set (0 to 5, 100, 105, 110, 112, 221, 222, 252) nothing; a result's `category_id` is 17 for a product of "cosmetics", else -1 | `showroom::shelf`, `showroom::client_category` | the client sends `ShopCatOf`'s value as it is and the server reads it (RE 9be702e4f); 17 is the official web shop's own page number of cosmetics (`data-cat="17"`, saved pages of 2026-12-20), no other value names a page of ours (252, 222 and 221 are also product numbers there); a recording of the showroom's tabs settles it |
| `price_type` is our own currency number (`CashShopCurrency`: 1 Rise Cash, 2 Action Point, the Glory shop's, 3 Coin) | `showroom::price_type` | the client parses an integer and tells Rise Cash from Glory (RE 9be702e4f), its set is not known; a recording confirms it |
| `formatted_price` is the price in plain digits (`4900`) | `showroom::result` | the client shows the text as it is; the official shop's pages show their prices so (`rn-current-price`, saved pages of 2026-12-20) |
| `item_id` of a product that gives no item (a premium without free pieces) is 0, like `item_id_1` of a one-item product | `showroom::result` | RE 9be702e4f names 0 for the missing second item only |

## Dragon's Lair key gates (Phase 11 BATCH18-D; K415 (8), K416, RE 638859d9b)

Official, not guessed: a gate takes one Missing Bones (800010010) from its opener's bag (K416 (1)); the client sends
`ServerRecvObjeTrigger` and checks nothing, the server validates and takes the key (RE 638859d9b); a gate brings the next
section by force-spawning its switched-off slots (A6); the Missing Mechanical Part (800010030) works the elevator, a move
of position (K416 (2)). Counted from the map, not guessed: one gate after section 1, one elevator in section 2
(`docs/phase-11/dragons-lair-key-gates.md` section 2). The devices' actors, positions and the elevator's destination are
open, not guessed (no device is placed).

| Value | Where | Why this value |
|---|---|---|
| the reach of a gate or the elevator is 1,000 cm | `lair::REACH_CM` | no source; the level's NPCs are clicked from 1,000 (`NpcClickMesafe`) |
| a gate opens once a run; a second use is refused and takes no key | `LairRoom::check`, `LairRoom::open` | no source; a section comes once |
| the elevator moves its user alone, with the same-zone gate's placement | `instance::dungeon::use_lair_device` | RE 638859d9b says "the party", untraced |
| a refusal of our own (no such device, the gate is open, no destination) shows "object destroyed" | `LairRefusal::code` | the client's enum has no closer message |

## Kingdom (WP-2.2, Phase 11 forum work packages; official F 18550 and F 19669, K411 (11))

Official, not guessed: the tax of 0 to 3 % on purchases from NPCs in the king's own kingdom and in Hagard, paid into the
treasury; the treasury of 2,000,000,000 gold (20 Golden Bars) at the start of every reign; events of at most 3 hours paid
from the treasury; gold sent from it to a named player (`ro_game::world::ranking::kingdom`).

| Value | Where | Why this value |
|---|---|---|
| the tax is rounded down and paid on top of the NPC's price | `kingdom::TaxRate::of` | no source names the rounding; the client's own `GetShopGold` adds no tax, so how it shows a taxed price is open (RE-2.4) |
| a buyer pays the tax of its own nation's king, also in Hagard | `kingdom::taxed_zone` | the guide names the own kingdom and Hagard without saying whose king is paid in Hagard |
| the tax is 0 at the start of a reign | `Kingdom::after_election` | the guide says only that the treasury is reset |
| one event of a kind runs at a time | `Kingdom::start_event` | no source; the panel shows one slider per kind |
| a tax the treasury cannot hold any more is lost | `Kingdom::collect` | an `i64` treasury; never reached in practice |
| the price of every king's event: 100,000,000 gold of the treasury; the ranges XP, gathering XP and crafting XP 10 to 50 %, gold and battle points 5 to 20 %; each lasts the official longest, 3 hours | `kingdom::KING_EVENT_OFFERS` | the official panels show mock-up numbers (F 18550); RE-2.4 is open |
| a king's event raises the rate of the server's bonus event of its kind for the king's nation; with a bonus event of the same kind the higher rate counts, never the sum; the battle point event is a percent like the bonus event's | `instance::bonus` (`with_king`) | no source says how the two meet; the bonus events of the server work so (`event::bonus`) |
| `options` answers the treasury in `current` {gold, tax, min_tax, max_tax, send_gold_limit}; `buffs` answers rows {id, title, value_type, cost, duration (minutes), min_value, max_value, active, value, end_at} | `ro_social::clan::king` | RE 7-29 and A9 (`docs/phase-11/re-p11-a9-king-tax-warehouse.md`) name the keys; where the window reads them and the unit of `duration` are not known; `notice_limit` (the most characters of a notice's text, RE 1444b32a6) is not sent while the king's notices are not served |
| `send_gold_limit` = 2,000,000,000 gold (the reign's starting treasury), a bound on one sending; the server refuses more itself | `kingdom::SEND_GOLD_LIMIT`, `Kingdom::send` | decided by the user, K415 (6), and still guessed: A9 says the client bounds its field by the server's number, which no source names; the guide says the king spends the treasury freely (F 18550, F 19669 note 2) |
| gold is sent only to a character of the king's own nation; it waits in the receiver's My Orders box (`MarketClaimReason::KingdomGift`) | `RankingService::send_kingdom_gold` | the guide says "a named player" |
| the taxes are written once a minute and before the service ends; a new reign is read right after the count that opens it (review r2-persistence-1), and again with every write; a tax whose write fails is given up | `service::kingdom` (`TAX_WRITE_INTERVAL`) | K171 (no write per purchase), as the castle owner's share |
| **known display difference** (K412 (7), RE 1c69bafcb): the client's purchase check `IsBuyingSucces` sums `BuyPrice` × pieces without a tax and its window shows the bare price; the server charges price plus tax, so a buyer whose gold covers the price but not the tax is refused with the ordinary "not enough gold" answer (`BuyingErrorCode` 6) | `shop::buy::check_taxed` | the user's decision K412 (7): charge the tax now |

## King title tax waiver and the clan bonus limit (Phase 11 forum work packages group 2; K412 (8), RE-2.5)

Official, not guessed: the Trader (king title 13; content 1005 `FreeAhTax` and `FreeMerchantTax`) pays no tax at the
Auction House nor at the offline merchant (F 18550); the limit of activated clan building bonuses is the server's, the
client has no gate (RE-2.5).

| Value | Where | Why this value |
|---|---|---|
| giving goods to a buy order counts as selling in the marketplace: a giver whose title grants `FreeAhTax` pays no tax, the title of who ordered spares nothing | `ro_game::social::market` (`judge.rs`, the seller of `open`) | the guide says the Trader pays no Auction House tax; the tax of a buy order comes out of the giver's price, so the giver is the seller |
| the clan Warehouse holds the higher of its level's "Item slot +N" effect and the official 6 kinds (the effect read as the total, not added to the 6) | `ro_game::social::clan::building::material_places` | decided by the user, K415 (7), and still guessed: RE-2.3 (A9) shows the client holds neither number and shows the `warehouse_slot` the server sends (P11-108) |
| a title given or taken counts for the market's sales from the ranking service's next pass on, 1 s later at most | `RankingService::publishing_titles`, `Market::sparing_tax_by_title` | ours: the market reads a published book and never waits for the ranking service |
| 3 activated clan building bonuses run at once; a 4th is refused until one has ended | `ro_game::social::clan::types::ACTIVE_BONUS_MAX` (`ClanRules::bonus_active_max`) | F 17332 (2023-03-29, GM): "only 2 or 3 bonuses could be active at once, to be decided"; nothing later settled it; the upper of the two, so no clan has less than the official one may have had |
| "Your clan cannot have more bonuses active at the same time. Wait until one ends." | `SocialRefusal::ActiveBonusLimit` | our words: no official text of this refusal is known |
| buildings whose effect is always on do not count toward the limit | `Clans::bonuses_running` (`social::clan::building`) | nobody activates them; the forum speaks of bonuses that are activated |
