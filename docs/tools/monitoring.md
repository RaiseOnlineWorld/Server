# Watching the server: numbers, pictures, alarms

For the person who runs the server; no programming needed. What to do when something is broken:
[runbooks.md](runbooks.md). How to read the log lines: [logging.md](logging.md).

**State:** decided by K275 (2) and (3): the watching runs on the game machine itself for now, and the alarms reach
you by Telegram only. Written, never run. The server needs none of these programs: without them it runs the same,
and the numbers are still there to look at by hand. Every limit in the alarms, and every limit of memory, processor
and disk below, is a guess until the load measurement.

## Without any other program

On the game machine:

```bash
curl -s http://127.0.0.1:9130/metrics | grep -E '^ro_(up|db_up|instance_players|persist_queue_depth)'
/opt/rizeonline/current/scripts/db/economy-check.sh show
/opt/rizeonline/current/scripts/db/backup.sh status
```

A good picture: `ro_db_up 1`, `ro_persist_queue_depth` near 0, a line `ro_instance_players` for every channel.
Nobody wakes you up, though: for that somebody has to watch.

## With the watching programs

All of them run **on the game machine** (K275 (2)), next to the server.

| Program | Does |
|---|---|
| Alloy | reads the server's numbers, the machine's numbers and the log file, and hands them to Prometheus and Loki |
| Prometheus | keeps the numbers 90 days (at most 4 GB, guessed), checks the alarms every 15 seconds |
| Loki | keeps the log lines 14 days |
| Alertmanager | sends the alarms to your phone by Telegram, one message per cause; Telegram is the only way (K275 (3)) |
| Grafana | shows the pictures: the dashboards "Server" and "Economy" |

- **Nothing new is open to the outside.** Every one of these programs listens on `127.0.0.1` only, and the numbers
  and the log lines never leave the machine. Only the messages to Telegram go out.
- **The watching cannot command the server.** The admin API (port 9130) runs every command for any program on the
  machine, without a password. So the server has a second door for the watching, port 9131: it shows the numbers and
  nothing else, and asks for its own password (`RO_METRICS_TOKEN`). Never give a watching program port 9130.
- The numbers hold no names, no addresses and no numbers of players or accounts. **The log lines do** hold numbers
  of characters and addresses: Loki answers only on this machine; keep it so.
- If a watching program stops, nothing happens to the game. While Prometheus is stopped, Alloy keeps the numbers of
  up to two hours and sends them later.

### The game comes first

The watching shares the machine with the game, so it gets less of everything. Each program has a small file of
its own for systemd (in `ops/monitoring/systemd/`), and every number in them is guessed:

| Program | Memory at most |
|---|---|
| Prometheus | 1 GB |
| Loki | 1 GB |
| Grafana | 512 MB |
| Alloy | 512 MB |
| Alertmanager | 128 MB |

- **Memory:** together at most about 3 GB, which the machine needs on top of what the game needs. A program that
  wants more is ended by the kernel and started again by systemd; never the game. If the whole machine runs short,
  the kernel ends a watching program before the game server.
- **Processor:** when it is full, the game gets five times the share of each watching program, and they run with a
  lower priority (`Nice`).
- **Disk:** the database comes first. That works only where the disk scheduler can weigh (`bfq`); elsewhere the
  watching simply shares the disk.
- **Room on the disk:** Prometheus deletes its oldest numbers after 90 days or at 4 GB, whichever comes first. The
  server writes at most 1 GiB of log a day (`log.max_mib_per_day`), so Loki's 14 days hold at most about 14 GiB,
  usually much less. The alarm `DiskFilling` watches every disk, so it also sees when the watching's own data
  (`/var/lib/prometheus`, `/var/lib/loki`) fills the disk.

### When the machine itself dies

**A dead machine sends no alarm.** Everything that would send it dies with it: when the machine, its power or its
line is gone, your phone stays silent, exactly when it matters most.

What there is: the alarm `Watchdog` fires always. Its message reaches Telegram **once a day**, and says that Alloy,
Prometheus, Alertmanager and the way to Telegram all work. **If a day passes without it, the watching or the whole
machine is dead:** can players play? Then repair the watching. If not, the provider's console; runbooks, "The
machine is lost".

An outside check, which would notice by itself that the daily message stopped, is **not set up**, and the user
decided so: no outside watchdog, the daily message is enough (K376 (1)). The daily message and every guessed limit
here stay as built until Phase 10 looks at them again on the rented machine (K377 (1)).

### Setting it up

The files lie in `ops/monitoring/`: `game/` is Alloy's, `central/` the files of the programs that keep and show
the numbers, `systemd/` the limits above. All of them go on the game machine. Replace nothing in them but what is
said here.

As root on the game machine:

1. The password of the numbers: `openssl rand -hex 32`. Put it as `RO_METRICS_TOKEN=…` into
   `/etc/rizeonline/server.env`, restart the server at a quiet time. *See:* the journal says `metrics listening
   (read-only)`; `curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:9131/metrics` says `401`.
2. Install `alloy`, `loki` and `grafana` from Grafana's package source
   (<https://grafana.com/docs/alloy/latest/set-up/install/linux/>), `prometheus` and `alertmanager` from the
   system's own packages. All of them listen on `127.0.0.1` only: the start options stand at the top of each file
   of `central/` (on Debian they go into the line `ARGS=` of `/etc/default/prometheus` and of the Alertmanager's
   file there); Grafana: `http_addr = 127.0.0.1` in `/etc/grafana/grafana.ini`.
3. Alloy: `game/config.alloy` → `/etc/alloy/config.alloy`. The password of step 1 alone into
   `/etc/alloy/metrics-token`, owner `alloy`, mode 0400. In `/etc/default/alloy`:
   `CUSTOM_ARGS="--disable-reporting --server.http.listen-addr=127.0.0.1:12345"`.
4. Alloy may read the log folder and nothing else of the server (do not put it into the server's group: that group
   can read the TLS key):
   `setfacl -m u:alloy:rx /var/log/rizeonline; setfacl -d -m u:alloy:r /var/log/rizeonline; setfacl -m u:alloy:r /var/log/rizeonline/ro-server.log.*`
5. The others: `central/prometheus.yml` → `/etc/prometheus/`, `central/rules/` → `/etc/prometheus/rules/`,
   `central/loki.yml` → `/etc/loki/config.yml`, `central/loki-rules/rizeonline.yml` → `/etc/loki/rules/fake/`,
   `central/grafana/datasources.yml` and `dashboards.yml` → `/etc/grafana/provisioning/datasources/` and
   `…/dashboards/`, `central/grafana/dashboards/` → `/etc/grafana/rizeonline-dashboards/`.
6. Telegram: make a bot with Telegram's `@BotFather` and write it one message from your phone. The bot's token alone
   into `/etc/alertmanager/telegram-token`, readable by the Alertmanager's user only (0400).
   `central/alertmanager.example.yml` → `/etc/alertmanager/alertmanager.yml`, and put the number of your chat with
   the bot in place of the `0` of `chat_id`. No other receiver: Telegram only (K275 (3)).
7. The limits: for each program,
   `install -D -m 0644 systemd/<name>.service.d/rizeonline.conf /etc/systemd/system/<name>.service.d/rizeonline.conf`,
   where `<name>` is the name of its unit (`systemctl list-unit-files` shows them; Debian names the Alertmanager
   `prometheus-alertmanager`: then the folder takes that name). Then `systemctl daemon-reload`. *See:*
   `systemctl show prometheus -p MemoryMax -p CPUWeight` shows the numbers of the file.
8. The hourly economy check: `systemctl enable --now rizeonline-economy-check.timer` (its files come with
   `ops/systemd/`).
9. Start them: `systemctl enable --now prometheus alertmanager loki grafana-server alloy` (the names as in step 7).
10. *See:* `promtool check config /etc/prometheus/prometheus.yml`, `amtool check-config …`, `alloy validate …` find
    nothing; Prometheus shows `up{job="ro-server"}` as 1; `ss -ltn` shows the ports 3000, 3100, 9090, 9093, 9095 and 12345
    on `127.0.0.1` only. Within minutes the first `Watchdog` message reaches your phone.
11. Grafana from your own computer: `ssh -L 3000:127.0.0.1:3000 <machine>`, then `http://127.0.0.1:3000`.

**Try the alarms once** before you rely on them: stop the game server for two minutes while nobody plays. The
message must reach your phone. Afterwards, watch for the daily `Watchdog` message: it is the only sign that the
watching itself still lives.

## The alerts

`critical`: now, also at night. `warning`: today. All of them come by Telegram. Each message says what to do; here
is the same in short.

| Alert | Means | Then |
|---|---|---|
| `Watchdog` | always on: its message once a day says the watching works ("When the machine itself dies") | nothing. A day without it: the watching or the machine is dead |
| `ServerDown` | the game server does not answer for a minute | the last lines of its journal name the reason; runbooks, "The server does not start". Expected during a deployment |
| `MonitoringSilent` | no numbers of the game server arrive: Alloy stopped | only the watching is broken: `systemctl status alloy`; ended for lack of memory? "The game comes first" |
| `ServerRestarted` | the server started anew | nothing if it was you; else find out why it ended |
| `ChannelCrashed` | a fault ended one channel, its players were thrown out | save the log lines, announce and do a restart: the channel stays closed until then |
| `TickTooSlow` | the world of a channel moves too slowly, players feel it | one channel: too many people in one place. All: the machine is too busy |
| `ServerDropsWork` | a channel throws players' input away | a flood? Else as above, but now |
| `DatabaseGone` | the database does not answer | **do not restart the game server**: it holds what was played since. Bring the database back |
| `SavesBehind` | saves wait and are not written | as above; look at the database and its disk |
| `DatabaseStalled` | something has waited over 30 s to be saved: the database is gone, hangs or is full | as above, at once: at 60 s the logins close, at five minutes all players are moved out. Both end by themselves with the first answer |
| `ServerFault` | the program caught a fault of its own and went on | save the log lines (`panic`); nothing to do at night |
| `CharacterHeldBack` | one character broke its channel twice; it cannot enter now | runbooks, "One character breaks its channel" |
| `LogFull` | the log of today has reached its limit, only errors are written | what floods it? The newest lines before the limit say it |
| `GmLoginRefused` | somebody knows a GM's password and is not where the GMs log in from | was it the GM on another line? Else change that password at once |
| `GmSessionElsewhere` | the session key of a logged-in GM came from another address than the GM's login; it was refused and the GM's session ended (K309 (6)) | the GM logs in again. The GM's line changed? Then nothing more. Else the key was stolen: find the leak |
| `GmLoggedIn` | a GM logged in | was it one of you? Then nothing. Else close the account and look at what it did |
| `SavesDropped` | the database refused a save for good | the log names the character; many of them: a fault of the last release |
| `DiskFilling` | a disk is over 80 % full | make room; the runbook says what may be deleted |
| `BackupNotInOrder` | no proven backup for 90 minutes, or one failed its proof | `backup.sh status`; no deployment meanwhile |
| `RestoreDrillDue` | no backup was tried out for 35 days | do the drill |
| `LoginsFail` | most logins are refused, or the server cannot check them | look at the reason in the dashboard: our fault (`server_error`, `hash_queue_full`) or somebody trying passwords |
| `ManyPlayersRefused` | the server refuses things to many players | one player: a cheater. Twenty at once: **our fault**, most likely the last release |
| `PlayersNotSaved` | the server stopped without saving somebody | write the names down; find out why the database was away |
| `OwnedFromNowhere` | gold, Cash or items appeared or vanished without a record | below |
| `UnusualGold` | five times as much gold as yesterday from one source | an event? Else a trick: see who got the most in the economy log |
| `EconomyCheckStopped` | the hourly check does not run | `journalctl -u rizeonline-economy-check` |

Before a deployment, silence them for half an hour: `amtool silence add alertname=~"ServerDown|ServerRestarted" -d 30m -c deployment`.

## Money or items from nowhere

Every coin and every item that a player gets or gives has a line in the economy log, written together with the
change itself. `economy-check.sh`, every hour, looks whether what players own moved by exactly what the log says.

- `show` lists what does not fit: the time, what (gold in the bag, bank, Cash, item), the number of the character,
  account or item, and by how much. **Plus** means from nowhere, minus means vanished.
- One line: look the character up in the economy log. Several at once: stop the server; runbooks, "A character or
  item is wrong, or somebody has too much".
- Explained? `accept` puts the lines away and ends the alarm.
- `forget` begins anew. Needed after a restored database and after a repair by hand in the database: those have no
  line in the log. `deploy.sh` does it itself when it goes back and after an approved change (`--expected-change`),
  and no check runs while it works.
- What it cannot see: used-up and destroyed items have no line, so missing items are not reported, and the kinds of
  items a new character starts with are left out. A trick that **has** its lines in the log (buy cheap, sell dear)
  is not "from nowhere": `UnusualGold` and the dashboard "Economy" are for that.

## What each number means

`{…}` says what a number is split by. **counts up** means: since the server started; only its growth says something.

**The server**

| Number | Means | Good |
|---|---|---|
| `ro_up` | 1: the server runs | 1 |
| `ro_build_info{client_build,mode,profile}` | which client version it serves, live or test, fast build or test build | `production`, `release` |
| `ro_process_start_time_seconds` | when it started (seconds since 1970) | changes only when you restart it |
| `ro_process_resident_bytes` | memory it uses; Linux only | flat after some hours |
| `ro_net_bytes_total{carrier,direction}` | bytes sent (`out`) and received (`in`) in the game, without login, chat and shop; counts up | grows with the players |

**The channels** (`instance_id` is the channel's number inside the server; the start lines in the log name them. A
channel that ended disappears from the numbers)

| Number | Means | Good |
|---|---|---|
| `ro_instance_open` | the channel runs | 1 for each |
| `ro_instances_ended_total{reason}` | channels that ended: `stopped` on purpose, `panic` by a fault; counts up | `panic` 0 |
| `ro_instance_players` | players in it | at most 500 |
| `ro_tick_duration_seconds` | how long one step of the world takes; 30 steps a second, so 0.033 at most | 99 of 100 under 0.0166 |
| `ro_tick_budget_overruns_total` | steps that took longer than that; counts up | does not grow |
| `ro_actor_channel_failures_total{class}` | things we sent that a client could not build, by kind; the player does not see them; counts up | 0 |
| `ro_ue_receive_bytes` | bytes the server holds because an earlier packet of a player is missing: the fullest connection of the channel. At 4 MiB (4,194,304) it is closed | under 100,000 |
| `ro_server_latency_seconds` | from the arrival of a player's packet until the answers left, without the way through the internet; ten samples a second and channel | 99 of 100 under 0.0666 |
| `ro_inbound_dropped_total` | input of players thrown away because the channel did not keep up; counts up | does not grow |
| `ro_outbound_dropped_total{queue}` | messages to players thrown away because their line was too slow; counts up | grows slowly |
| `ro_visible_actors` | how many players and monsters one player sees | at most 128 |
| `ro_appear_total`, `ro_disappear_total{reason}` | how often something came into or left a player's sight; counts up | – |
| `ro_appear_deferred_total` | came into sight a moment later, because much came at once; counts up | grows only in crowds |
| `ro_ai_active_npcs` | monsters with a player near them | – |
| `ro_ai_thinks_total`, `ro_ai_scans_total` | how often monsters decided something, and looked for a target; counts up | – |
| `ro_tcp_stale_frames_total` | messages of a connection that a newer login replaced; counts up | hardly grows |
| `ro_permissive_equips_total` | items put on although the rules forbid it; only with a test setting; counts up | 0 |
| `ro_udp_overflows_total` | game connections closed because the client was too far behind in confirming what it got (what others do can fill that, so it is no violation); counts up | hardly grows |
| `ro_script_errors_total{kind}` | quest script calls that failed (Phase 5): `runtime` an error in the script, `timeout` and `stalled` it ran too long, `memory` it used too much; counts up. The log has one line per file and second | 0 |

**The log**

| Number | Means | Good |
|---|---|---|
| `ro_log_lines_dropped_total` | lines left out of the log file because the day's limit (`log.max_mib_per_day`) was reached; errors are still written; counts up | 0 |

**Saving and the database**

| Number | Means | Good |
|---|---|---|
| `ro_db_up` | 1: the database answers; asked every 15 seconds | 1 |
| `ro_db_pool_connections{pool,state}` | connections to it, `used` or `idle`; `main` has 10, `writer` (the saves) 2 | not all used for long |
| `ro_persist_queue_depth` | writes that wait | near 0 |
| `ro_persist_stalled_seconds` | how long something has waited to be saved without an answer of the database. From 60 nobody can log in, at 300 all players are moved out (`[outage]`) | 0, for moments 1 or 2 |
| `ro_persist_last_commit_timestamp_seconds` | when something was written last | under a minute ago while people play |
| `ro_db_transactions_total{kind}` | written: `save` of a character, `item` exchange, `trade`; counts up | one save a minute and player |
| `ro_persist_db_latency_seconds` | how long one write takes | 99 of 100 under 0.05 |
| `ro_persist_failures_total{kind}` | tries that failed: `unreachable` and `contended` are tried again; `permanent`, `panic`, `outcome_unknown` are not; `timed_out` (no answer within `persistence.save_limit_s`): a save is tried again, an item transaction is not; counts up | does not grow |
| `ro_persist_retries_total` | second tries; counts up | grows only when the database was away |
| `ro_persist_superseded_total` | failed saves replaced by a newer one: nothing is lost; counts up | as above |
| `ro_persist_rejected_total{reason}` | writes refused because the queue was `full` or the writer had `stopped`; counts up | 0 |
| `ro_persist_item_txn_refused_total` | item exchanges the database refused: they did not happen; counts up | hardly grows |
| `ro_persist_unsaved_at_shutdown_total` | characters not saved when the server stopped. It ends right after, so look into the log instead | 0 |
| `ro_world_failed_final_saves_total` | players who left and whose last save failed; counts up | 0 |

**Getting in** (`endpoint_id` is the number of the zone address in the server's own table)

| Number | Means | Good |
|---|---|---|
| `ro_login_duration_seconds` | how long the answer to a login takes; its count is the number of logins tried | 99 of 100 under 2 |
| `ro_login_refused_total{reason}` | logins turned away; counts up. `password`: wrong. `invalid_name`, `closed`: no such name possible, account closed. `name_waits`, `source_waits`, `too_many_at_once`, `new_accounts`: too many tries. `ticket`, `ticket_name`: a login ticket that is not valid. `hash_queue_full`, `server_error`: **our** fault | the last two 0 |
| `ro_login_prelogin_secrets_total{result}` | what the client sends before the login, compared with `RO_PRELOGIN_SALT`: `right` or `wrong`; both stay 0 without the setting. A new client build with another text shows as only `wrong`; nobody is refused; counts up | `wrong` near 0 |
| `ro_gm_logins_total{kind,result}` | right passwords of GM accounts, in the `game`, the `panel` or the content `editor`: `accepted`, or `refused` because this GM may not log in there; counts up | `refused` 0 |
| `ro_gm_session_elsewhere_total{kind}` | session keys of GMs refused because they came from another address than the GM's login, each refusal ending the GM's session (K309 (6)): at the `zone` TCP entry, the `zone_udp` login (the GuidHash, from the datagram's source), the `login_api`, the `web_shop` or the `clan` socket; counts up | 0 |
| `ro_shop_session_away_total` | players' session keys (and so page tokens) the web shop refused because they came from another address than the login's (K407 (3)); nothing ends, the shop answers at the login's address again; counts up | 0 |
| `ro_login_slowed_total` | answers held back because somebody tries passwords for one name; counts up | hardly grows |
| `ro_source_refused_total{limit}` | refused because one address asks too much, by the limit; counts up | a few |
| `ro_zone_tcp_logins_total{result}` | entries into the world, `accepted` or `refused`; counts up | few refused |
| `ro_zone_tcp_connections` | open connections of players | about the players |
| `ro_zone_tcp_refused_total{reason}` | closed because the zone address was full; counts up | 0 |
| `ro_zone_udp_links{stage}` | second connection of each player: in its `login`, or `attached` | `login` small |
| `ro_zone_udp_dropped_total{reason}` | packets that belong to nobody; counts up | jumps in a flood |
| `ro_zone_udp_panics_total` | packets whose handling hit a fault in the program; the packet was dropped, the game goes on; counts up | 0 |
| `ro_zone_udp_bunches_refused_total{reason}` | pieces of a player's packets the server dropped while the connection stays open (G-P8-36): `client_open` (the client tried to open a channel, which only the server does), `static_channel` (a voice or data stream channel the game does not use), `before_open` (on a channel before it was opened), `partial_out_of_order` (a piece of a split message that does not fit the one being joined); counts up | `client_open` and `static_channel` 0; the other two hardly grow (lost packets) |
| `ro_zone_udp_recv_errors_total{kind}` | errors while receiving; counts up | – |
| `ro_zone_tcp_outbound_queue_depth`, `ro_zone_udp_outbound_queue_depth` | messages waiting to be sent | small |

**What players try**

| Number | Means | Good |
|---|---|---|
| `ro_violations_total{kind}` | requests the server refused; counts up. `speed_exceeded`, `invalid_position`: moved too fast or to an impossible place. `flood_rate`: too many at once. `malformed_packet`, `unknown_opcode`, `unexpected_message`, `refused_call`: a real client does not send this. `unauthorized_gm`: a GM command without the right. `duplicate_item`: one item in two places, stopped | a few; `duplicate_item` 0 |
| `ro_refused_calls_total{level}` | requests we refuse by decision, `expected` ones included, the side services' Socket.IO events too; counts up | – |
| `ro_moves_off_navmesh_total` | moves of players to a place beside the level's navmesh; observed, never refused (Phase 8 Task 18); counts up | rare; many from one place means a hole in the mesh, many from one player a cheat |
| `ro_zone_tcp_frames_dropped_total{reason}` | messages thrown away: too many, or unknown; counts up | a few |
| `ro_social_violations_total{kind}` | the same in chat and clan; counts up | a few |
| `ro_social_chat_dropped_total` | chat lines not delivered to a line that was too slow; counts up | hardly grows |
| `ro_social_chat_panics_total` | chat requests whose handling hit a fault in the program; the request was dropped, the chat goes on; counts up | 0 |
| `ro_social_lenient_targets_total` | chat and clan connections whose address was not written cleanly and was let in all the same; counts up | – |

**The economy** (reasons are the names in the game's own lists)

| Number | Means | Good |
|---|---|---|
| `ro_economy_gold_total{direction,reason}` | gold players got (`in`) and paid (`out`); counts up. `Banka` (bank) and `TradeGold` (trades) only move gold | no reason shoots up |
| `ro_economy_items_total{direction,reason}` | pieces of items, the same way; counts up. Used-up potions and arrows are not in it | as above |

**From the machine** (files in `/var/lib/rizeonline/metrics`, sent along by Alloy)

| Number | Means | Good |
|---|---|---|
| `rizeonline_economy_findings{kind}` | findings of the economy check nobody accepted yet | 0 |
| `rizeonline_economy_held{kind}` | gold in bags, gold in banks, Cash, of all players together | – |
| `rizeonline_economy_check_timestamp_seconds` | when the check ran last | under an hour ago |
| `rizeonline_backup_proven_timestamp_seconds`, `rizeonline_backup_full_timestamp_seconds` | the newest proven backup, the newest full one | under 90 minutes, under 26 hours |
| `rizeonline_backup_drill_timestamp_seconds` | the last restore on another machine | under 35 days |
| `rizeonline_backup_failed_recently` | backups of the last two days that failed their proof | 0 |
| `node_…` | the machine itself: processor, memory, disks | – |

## For whoever changes the server

- A new number gets a row above, a label only from a fixed list, a histogram its buckets in
  `crates/ro-server/src/monitor.rs`. `ro-server::monitoring` fails otherwise, also when a dashboard or an alarm
  names a number that does not exist.
- A new place that holds gold or items, or a new way to get them, must write the economy log, or `economy-check.sh`
  reports it. Gold that waits in such a place left the character with its line, so the check stays right.
- The recorder keeps every sample of a histogram until somebody reads or `run_upkeep` runs; the thread `ro-monitor`
  runs it every five seconds.
