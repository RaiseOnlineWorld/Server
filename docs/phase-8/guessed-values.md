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
| a captcha is open for 120 s; an answer before 2 s does not count | `captcha::DEADLINE`, `FASTEST_ANSWER` | the client closes its window after 80 to 95 s; four digits are typed |
| the client is told 90, in seconds | `captcha::TOLD_INTERVAL_S` | it reads the number nowhere |
| one report about the same player in 10 minutes, 10 reports in that time | `policy/player_report.rs` | the plan; ours |
| the upgrade captcha comes after every 50 upgrade attempts, a setting (`[items] upgrade_captcha_every`, 0 = off) | `upgrade::tally::DEFAULT_EVERY`, `config/*.toml` | official: patch note 2.0.8 "after every 50 upgrades", 3.0.0 "reduced to 50" from 100 (K324) |
| an attempt that drew its roll counts, in every window (anvil, accessories, relics and Nyra), success or failure; a preview, a refused request and the list of needs do not | `upgrade/tally.rs`, `instance/upgrade.rs` (`try_upgrade`) | decided by K328 (2026-12-25): the notes say "upgrades" and name no outcome or window |
| the attempt that reaches the number goes ahead and then opens the captcha; while it waits every upgrade request (the preview too) is refused with `UpgradeMacro` and takes nothing; solving it starts the count from 0 | `instance/upgrade.rs`, `instance/policy/captcha.rs` | guessed order; the refusal is Phase 8 Task 20's |
| an owed captcha that is not open (the player left with it open, or its time ran out) is opened again by the next upgrade request, which is refused | `instance/upgrade.rs` (`on_upgrade_rpc`) | ours: a relog must not skip it |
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
| sight is a walkable straight line | `NavMeshValidator` | the collision of the meshes cannot be read; wrong over water and low fences |
| every area but `NavArea_Null` is walkable; jump links are not used | `ro-content/src/navmesh` | their meaning for monsters is an open question |
| a search that stops at its 256 polygons searches on off the tick with 4,096; at most 4 such searches of one instance at a time | `ro-game/src/nav/steer.rs` (`LONG_POLYGONS`, `LONG_SEARCHES`) | ours: a way across some dozens of cells, a bounded number of blocking threads |
| a way is kept while its goal stays within 200 cm of the one it was found for | `steer.rs` (`REPATH_CM`) | ours: a target that steps aside keeps its hunter's way |
| a way from a search off the tick is cut short to the farthest of its next 8 corners the body can walk to | `steer.rs` (`SKIP_CORNERS`) | ours: the body walked on while the search ran |
| without any way a body walks straight; at the end of a partial way a chase stands, a wander, flight or walk home goes on straight | `steer.rs` | ours: no body may be stuck; the chase's give-up rule ends it. Kept by K372 (3) (P8-NAV-1) |
| a chase whose straight walk to its stand-off point is blocked (or whose row asks for sight it does not have) walks toward the target itself | `ro-game/src/ai/mod.rs` `movement` | ours: the stand-off point lies on the far side of the obstacle |
| the spot of a town return, a town revive, a same-zone gate and a spawn draw within 300 cm of the mesh is moved onto it (X and Y), its feet a player's half height (95 cm) below the point or at the slot's own ground | `ro-game/src/nav.rs` (`PROJECT_CM`, `onto_mesh`) | the path search's snap; a farther spot keeps its place (a roof, a rock) |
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
| the announcement is the clan socket's `notice-message` banner to every verified clan socket, not the official `shout-iteminfo` card | `ro-game/src/loot/announce.rs` | `shout-iteminfo` was never captured with values and some of its keys have no resolved meaning (R-PROTO-1); the banner is the carrier of the GM's global notice |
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

| Value | Where | Why this value |
|---|---|---|
| a sold item is bought back for what its sale paid (`sale_price`) | `ro_game::item_recovery::sold` | the sale is undone at the same price; no source names another |
| the `price` a lost row is kept with: its `BuyPrice` × pieces × 30 (`LOST_PRICE_FACTOR`), at most the gold carry cap. No path charges it any more: a lost item is reclaimed for its recovery row's `RecovedCostPrice` (R-K319-3, verified; next rows), and the instance refuses a lost row without those terms | `ro_game::item_recovery::lost` | HDKO's buy-back price of a destroyed item (`Upc::RepurchasePrice`, inspiration only); kept so the row stays complete |
| an item can be claimed for 7 days after it was kept (`KEPT_FOR`) | `ro_game::item_recovery` | a player who plays every week finds it; HDKO's 72 minutes would hide a loss from one who logged out |
| a window lists the 50 newest items of its source (`LISTED`) | `ro_game::item_recovery` | a page of the window; HDKO keeps 250 |
| a claim writes `EGiveItemType::ItemRecoveryModule` (24) and `EGoldLossType::ItemRecoveryModule` (24) | `ro_game::item::EconomyReason::ItemRecovery` | the client enums name the item recovery; 29 `ItemRecoveryModuleRecover` stays the GM page's soulbound recovery |
| kept: every NPC sale line and the item an anvil or accessory failure destroys; not kept: test-shop items, relic and Nyra failures | `ro_game::item_recovery` | the two windows name sales and failed upgrades |
| `buy_index` counts from 0 in the order sent (newest first) | `ro_social::recovery::recovery_results` | the client sends it back as it got it; a position that no longer holds the entry is refused |
| `item-recovery` entry types: `buy_index`, `buy_id` strings; `buy_price`, `amount`, `itemId` numbers; `is_claimed` a boolean. Pool entries: `character_name` a string, `item_id` a number | `ro_social::recovery` (catalog `item_recovery_list`, `item_failed_pool_list`) | the client sets `buy_id` and `buy_index` as strings in its buy; UE's JSON reads a number from a string and the other way round |
| every buy is answered with the refreshed `item-recovery` list, whatever its outcome | `ro_social::recovery` | the window must leave its loading state; `item-recovery-success`'s own payload and an error form are not known |
| a refused buy (`not_listed`, `stale_index`, `already_claimed`, the list not readable, and every refusal of the instance) and one whose outcome is not certain (`NotHere`, `Unknown`) are told after the list with the clan socket's `notice-message` banner at the top (position 1) to the buying socket alone; a claimed one sends none. The texts are ours, Turkish then English in one line, one per case (`refusal_notice`, `claim_notice`; e.g. "Yeterli altınınız yok. / You do not have enough gold.") | `ro_social::recovery` (K329) | K329 (user): "Bizim metnimizle"; the banner is the carrier of the GM notice and the rare-drop announcement; K300 (1): the game tells the server no language |
| the Gift of Reclamation pool leaves claimed items out | `ro_social::recovery::pool_results` | its entry has no key that would show a claimed item |
| the player's reclaim of a lost item is the `item-recovery` buy; `Server_RecoverItem` stays the GM page's conversion, served for a full GM alone | `ro_server::item_recovery`, `instance::item_service::on_recover` | verified (RE: no player window emits `Server_RecoverItem`), recorded here for the list's form below |
| the Item-recovery list carries the lost rows that have a recovery row beside the sold rows, merged newest first (then the higher row number), at most 50 together; the pool lists every loss | `ro_server::item_recovery::RecoveryDesk::buyable` | the RE shows the buy is the only reclaim and the pool window only lists, so a reclaimable loss must be in the buy's list; its place and the cap are not known (`recoverable_item.md` section 5, question 3) |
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
