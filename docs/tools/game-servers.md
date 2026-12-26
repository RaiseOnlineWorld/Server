# Game servers: the server list and every address and port (K116)

Decision K116 (2026-12-10) moved the server list and every listen address, advertised address and
port out of `config/*.toml` into four database tables (HDKO's `GAMESERVER_LIST` as inspiration
only). The config keeps the database connection, the admin listener (always loopback, R-SEC-2), the
non-network tunables and `server_id`, which selects the row a process runs (default 1). A config
file that still holds a moved key (`login.bind`, `login.dev_bind`, `login.server_id`,
`login.server_name`, `social.bind_ip`, `social.*_ports`, `social.shard_name`, `[[zone_endpoints]]`,
`zone_endpoint_limits.tcp_max_connections`, `login.lan_public_ip`) is a boot error naming the key and the table it lives
in now.

The zone endpoints' timers and queue sizes are config tunables: the optional section
`[zone_endpoint_limits]` applies to every endpoint; both configuration files show it, commented out, with the
defaults. Unknown keys are refused. The connection cap is the row's `max_connections`.

| Key | What it bounds |
|---|---|
| `tcp_handshake_timeout_ms` | until a new TCP connection has exchanged its keys |
| `udp_login_deadline_ms` | a UDP login from the handshake to the login message |
| `udp_login_timeout_ms` | silence of a link while the client still loads its map |
| `udp_idle_timeout_ms` | silence of a link afterwards; also how long a player without one stays |
| `udp_recently_closed_ms` | late packets of a closed link are ignored so long |
| `udp_max_pending` | UDP logins under way at once |
| `udp_poll_interval_ms` | how often the timers are looked at |
| `udp_outbound_queue` | packets that wait to be sent |
| `udp_receive_bytes_per_connection` | bytes one client may leave unfinished |
| `udp_inbound` | what one UDP link may send, `{ packets_per_s, bytes_per_s, burst }`; an absent key keeps the default; a datagram over it is dropped, the link stays |

The rows are read once at boot, before any listener binds, and checked; a change (admin API or SQL)
applies at the next start. Nothing is rebound while the server runs.

## Tables (migration `migrations/game/0012_game_server.sql`; `crafting_recipe_list`: `migrations/game/0561_game_server_crafting_recipe_list.sql`)

| Table | One row per | Columns |
|---|---|---|
| `game.game_server` | server | `game_server_id` (the `/servers` `ID`, 1..), `name` (the `/servers` `Name`), `shard_name` (clan `get-server` reply), `state` (`open` = listed by `/servers`, `closed` = not listed), `sort_order` (order of the `/servers` entries), `lan_public_ip` (NULL by default: the LAN's public address, written as the pre-login ticket's `ip` claim for a peer inside the LAN; Task 42, guessed; neither unspecified nor loopback), `crafting_recipe_list` (game 0561, K374; NULL by default: the server offers the crafting recipe list of its own `game_server_id`, as its clients' crafting windows show it; 0 to 7 offers that number's list instead, 0 Default, 1 AArvad, 2 Tournament, 3 test server, 4 to 7 Galantis, and refuses the recipes of the list the window shows; set by SQL or a rows file, no admin command; shown by `GET /game-servers`), `created_at`, `updated_at` |
| `game.game_server_listener` | listening socket | `listener_id` (generated; the admin command names it), `game_server_id`, `service`, `listen_ip`, `port` (0: the system chooses, tests), `advertised_host` (NULL: the catalog host), `tls`, `enabled`, `sort_order` (bind order within the service, then the port), timestamps |
| `game.game_server_zone_endpoint` | zone endpoint (ZonePort pair) | `game_server_id`, `endpoint_id`, `listen_ip`, `advertised_ip` (the login API's `ZoneIP`, IPv4), `udp_port` (the `ZonePort`), `max_connections` (TCP), `enabled`, timestamps |
| `game.game_server_endpoint_zone` | channel an endpoint serves | `game_server_id`, `endpoint_id`, `zone_id` (the content zone *M*), `channel` (*n*, from 1); key `(server, endpoint, zone, channel)`, unique `(server, zone, channel)`: one instance per row, the first of a zone with several rows at the boot and the others by load (Phase 8 Task 25) |

**Zones of rooms (Phase 7 Task 4a).** The zone of an event or dungeon that runs in rooms (`content.event_definition.run_mode` = `instance`) is never opened as a channel: its row here (channel 1) names the endpoint its rooms are reached at, any number of rooms on one endpoint. Without a row the event stays off, and the boot names it with a warning.

Services (`game_server_listener.service`):

| Service | Client protocol (`tls`) | Port (development) | Advertised host |
|---|---|---|---|
| `login_tls` | HTTPS (`true`) | 443 (spec 7.2) | must stay NULL: the client has the login URL built in |
| `login_dev` | plain HTTP (`false`), loopback only, never enabled in production | 9200 (prototype) | must stay NULL |
| `chat_auction` | WSS (`true`) | 8443, 8444 (`socketio.chat.port[_alt]`); the first one is announced in s2c 0x35 | must stay NULL: chat and auction share these listeners and are told apart by their catalog hosts (`Host` header) |
| `clan` | WSS (`true`) | 2096, 2097 (`socketio.clan.port[_alt]`); the first one is announced in s2c 0x35 | only the first enabled clan row (sort order, then port) may set it: the host of the s2c 0x35 clan URL (NULL: `clan.riseonlineworld.com`); the other clan rows must stay NULL |
| `clan_http` | HTTPS (`true`), served by the clan router | 8084 (`socketio.clan_http.port`) | must stay NULL: built into the client |
| `subevent` | WSS (`true`) | 8435 (`socketio.subevent.port`) | must stay NULL: built into the client |
| `game_events` | plain WebSocket (`false`, K94 P11) | 3492 (`socketio.game_events.port`) | must stay NULL: built into the client |
| `account_panel` | HTTPS for ordinary browsers (`true`; `false` only on loopback) | 9250 (ours) | must stay NULL: its address is `[panel] origin` of the configuration ([`web-panel.md`](../phase-8/web-panel.md)) |

The zone endpoint's TCP port is never stored: the client adds the catalog's `tcp.port_offset`
(20000) to the `ZonePort` itself, so TCP = `udp_port + 20000` (Dorion: UDP 7000, TCP 27000).

Channels (K113 Q2): channel *n* of zone *M* has its own UDP/TCP pair; it is a
`game_server_endpoint_zone` row `(zone_id = M, channel = n)` on its endpoint. The zone number the
client is sent for it is *M + n − 1* (Dorion 1..5 = 7000..7004, `docs/phase-2/re/R-06-07-channels.md`;
used from Phase 2 Task 17 on). The number of channels of a zone is the number of its rows: K116
puts every endpoint in the database, which supersedes the "fixed count from config" of K113 Q3 for
the endpoint list. The enabled channels of a zone must be 1..*n* without a gap, so disabling an
endpoint never renumbers the others (the boot refuses the gap instead).

**Channels by load (Phase 8 Task 25, K113 Q3).** The rows of a zone with more than one row are its pool:
the boot opens only its first channel, the next one opens while the server runs when every open channel
of the zone has 80 % of its seats taken, and a channel that stayed empty for ten minutes closes, never
the first (both guessed, `docs/phase-8/guessed-values.md`). A channel that opens is planned from its row
like the boot's channels and is a new instance each time; no port is made up, and the endpoints are bound
at the boot for every row, so nothing is bound later. A zone with one row keeps it open.

## Boot checks (`crates/ro-server/src/network.rs`)

The boot refuses, naming the server and the row:

- no row for the config's `server_id`;
- no enabled `login_tls`, `chat_auction` or `clan` listener, or no enabled zone endpoint; more than
  one enabled `login_tls`, `login_dev` or `account_panel` listener;
- a `tls` value that does not match the service (an `account_panel` row may be plain on loopback);
- an enabled `login_dev` listener in production, or one that does not listen on loopback;
- an advertised host anywhere but the first enabled `clan` row, or one that is neither a host name
  nor a reachable address;
- a TCP port twice over every enabled listener and every zone endpoint's TCP port, or a zone UDP
  port twice, whatever the address (the wildcard address covers every specific one; port 0 may
  repeat);
- a zone endpoint without a channel, with UDP port 0, or whose TCP partner is above 65535;
- a gap among the enabled channels of a zone, or one channel on two endpoints;
- an advertised zone address that is unspecified or not IPv4; in production also a documentation
  address (RFC 5737/3849) or loopback while the endpoint listens on another address.

The instance plan (`crates/ro-server/src/wiring.rs`, `plan_instances`) then refuses a channel the
content cannot open:

- its zone has no `content.zone_definition` row or no default level (`content.zone_map`);
- its default level has no WorldSettings or placed actor (`content.map_replicated_actor`; every
  level of the build has at least its WorldSettings actor, so the level actors were not imported);
- channel n ≥ 2 has a wire zone number (`zone + n - 1`) that is another zone of the content (K119 (1));
- a `[[channel_capacity]]` entry names no enabled channel row.

## Development seed (`ro-import import`)

`ro-import import` writes the development row set when `game.game_server` has **no row at all**:
server 1 "Rizeonline", every listener above on `127.0.0.1` with its development port, advertised
hosts NULL, and the zone endpoints of the Phase 2 zones (K113 Q6, Task 24), of Haddar, Hagard, Narungard, Arden Valley and Narun Tower (K219) and of the closed dungeons and arenas (Phase 5 Task 5b) on `127.0.0.1`,
advertised as `127.0.0.1` (`tools/ro-import/src/seed.rs`, `DEVELOPMENT_ZONES`):

| Endpoint | Zone | Channel | UDP / TCP | Basis |
|---|---|---|---|---|
| 1 | 7000 Dorion | 1 | 7000 / 27000 | official (spec 7.2) |
| 2 | 7000 Dorion | 2 (wire zone number 7001) | 7001 / 27001 | official session 2 |
| 3 | 2000 Lunaskar Kingdom | 1 | 2000 / 22000 | official session 2 (there on another server address) |
| 4 | 1000 Protean Kingdom | 1 | 1000 / 21000 | the ZonePort rule (`zone_definition.md` decision 3); not observed, guessed |
| 5 | 6000 Death Valley | 1 | 6000 / 26000 | proxy captures |
| 6 | 3000 Haddar Lighlands | 1 | 3000 / 23000 | official session of 2026-12-12 (K190, K219) |
| 7 | 4000 Hagard Castle | 1 | 4000 / 24000 | number: the client's gate table (verified); port: the ZonePort rule, not observed (K219) |
| 8 | 5000 Narungard | 1 | 5000 / 25000 | number: the client's gate table and the level (verified); port: the ZonePort rule, not observed (K219, Phase 5 T5b) |
| 9 | 3500 Arden Valley | 1 | 3500 / 23500 | number: the client's gate table and the level (verified); port: the ZonePort rule, not observed (K219, Phase 5 T5b). No gate leads there: a GM's way in only |
| 10 | 19000 Narun Tower | 1 | 19000 / 39000 | number: the client's gate table (verified); port: the ZonePort rule, not observed (K219) |
| 11 | 5500 Exile Island | 1 | 5500 / 25500 | **entry closed** (`content.zone_entry_closed`, content 0310; K271 (2)): only a GM goes in (Phase 8 Q15). Number: the level (guessed); port: the ZonePort rule, not observed |
| 12 | 7500 Sevenfold | 1 | 7500 / 27500 | **entry closed** (`content.zone_entry_closed`, content 0310; K271 (2)): only a GM goes in (Phase 7). Number: the spawner slots and quests (verified); port: the ZonePort rule, not observed |
| 20 | 2500 Titan's Arena | 1 | 2500 / 22500 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 21 | 8000 Clan Boss | 1 | 8000 / 28000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 22 | 8500 Svaland | 1 | 8500 / 28500 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 23 | 9000 Kaleb's Dungeon | 1 | 9000 / 29000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 24 | 15000 Land of Despair | 1 | 15000 / 35000 | **entry closed** (`content.zone_entry_closed`): the dungeon window enters. Level: L_SoloDungeon, guessed (K316, content 0550; until then this endpoint served the level's own number 16000 on 16000 / 36000, and game 0544 moves such rows); port: the ZonePort rule, not observed |
| 25 | 16500 Arachne's Den | 1 | 16500 / 36500 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 26 | 17000 Darkness Cavern | 1 | 17000 / 37000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 27 | 17500 Abandoners Cave | 1 | 17500 / 37500 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the client dungeon table (verified); port: the ZonePort rule, not observed |
| 28 | 10000 Crystal Fortress | 1 | 10000 / 30000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the level only (guessed); port: the ZonePort rule, not observed |
| 29 | 11000 Mount Race | 1 | 11000 / 31000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the level only (guessed); port: the ZonePort rule, not observed |
| 30 | 12000 Inferno Temple | 1 | 12000 / 32000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the level only (guessed); port: the ZonePort rule, not observed |
| 31 | 13000 8v8 Arena | 1 | 13000 / 33000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the level only (guessed); port: the ZonePort rule, not observed |
| 32 | 18000 Death Match | 1 | 18000 / 38000 | **entry closed** (`content.zone_entry_closed`, Phase 5 Task 5b): only a GM goes in. Number: the level only (guessed); port: the ZonePort rule, not observed |
| 33 | 15500 Dragon's Lair | 1 | 15500 / 35500 | **entry closed** (`content.zone_entry_closed`): the dungeon window enters. Level: L_ClanDungeon, guessed and flagged until the RE peer names the shared group host (K316, content 0550; game 0544 adds it to a server that served 16000); port: the ZonePort rule, not observed |
| 34 | 18501 SnowWar | 6 | 18501 / 38501 | **entry closed** (`content.zone_entry_closed`): the Snowball War's registration enters. Level: L_SnowBall (K349, content 0553; it was zone 18000's second level; game 0546 adds the row to a server that serves 18000). Its row is channel 6, which a room's entry tells the client with the zone's own number 18501 (recorded, RE 76f35af1e); port: the ZonePort rule, not observed |

The official server runs the zones on separate server addresses; locally every zone runs in this
one process. Each instance opens its zone's default level (`content.zone_map`, Task 9). In
development each Dorion channel has 2 seats (`[[channel_capacity]]` in `config/development.toml`,
guessed) for the fill-first check: the second player opens channel 2 (2 of 2 seats is over 80 %),
the third goes there; production keeps
`world.instance_capacity` (500, K34). The `login_dev` row is written **disabled**, so the seed
also boots in production; enable it in development with
`UPDATE game.game_server_listener SET enabled = true WHERE game_server_id = 1 AND service = 'login_dev';`.
The seed never changes an existing row. Production has no seed: run the import there with
`--skip-game-server-seed` and insert the rows (SQL below); a seed written by mistake boots on
loopback only and is changed or deleted with SQL.

## Phase 2 zones in an existing development database

A database seeded before Task 24 serves Dorion channel 1 only, and the committed
`config/development.toml` (whose `[[channel_capacity]]` names Dorion channel 2) then refuses to
boot. The seed never changes existing rows, so add the Phase 2 endpoints with SQL (the admin API
changes existing rows only). The SQL assumes the development rows of server 1 with its zone
endpoint 1 (Dorion channel 1); it adds only what is missing, so it may run again, also over
endpoints added by hand (`tools/ro-import/tests/game_server_seed.rs` runs it twice). Use the ports
and addresses of your setup: on a LAN setup `listen_ip` is `0.0.0.0` and `advertised_ip` the
machine's address, as on endpoint 1 (docs/phase-2/two-pc-setup.md).

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
VALUES
    (1, 2, '127.0.0.1', '127.0.0.1', 7001, 4096, true),
    (1, 3, '127.0.0.1', '127.0.0.1', 2000, 4096, true),
    (1, 4, '127.0.0.1', '127.0.0.1', 1000, 4096, true),
    (1, 5, '127.0.0.1', '127.0.0.1', 6000, 4096, true)
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 2, 7000, 2), (1, 3, 2000, 1), (1, 4, 1000, 1), (1, 5, 6000, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

Check the result with `GET /game-servers` on the admin API (or restart: the boot names any row it
refuses). Alternatively delete every game-server row and run `ro-import import` again, which
writes the whole development row set.

## Haddar and Hagard in an existing development database

The migrations give both zones their level, but a zone is served only with an endpoint. A database seeded
before Phase 5 gets them with this SQL, which adds only what is missing and may run again. As above, use the
addresses of endpoint 1; in production too (there the ports UDP 3000 and 4000 and TCP 23000 and 24000 must be
open to the players).

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, z.endpoint_id, e.listen_ip, e.advertised_ip, z.udp_port, 4096, true
FROM game.game_server_zone_endpoint e, (VALUES (6, 3000), (7, 4000)) AS z (endpoint_id, udp_port)
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 6, 3000, 1), (1, 7, 4000, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

Check the result with `GET /game-servers`, then restart the server. Without the migrations of Phase 5
(content 0110) the boot refuses the two rows: the zones have no default level.

## Narun Tower in an existing development database

As above, after the migration content 0280 (without it a player finds no way up). In production UDP 19000 and
TCP 39000 must be open to the players.

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, 10, listen_ip, advertised_ip, 19000, 4096, true
FROM game.game_server_zone_endpoint
WHERE game_server_id = 1 AND endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 10, 19000, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

## Narungard and Arden Valley in an existing development database

As above, after the migrations content 0300 to 0302 (without 0300 the content loader refuses the database: the
landing column is missing; without 0302 Arden Valley has no landing). In production UDP 5000 and 3500 and TCP 25000
and 23500 must be open to the players.

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, z.endpoint_id, e.listen_ip, e.advertised_ip, z.udp_port, 4096, true
FROM game.game_server_zone_endpoint e, (VALUES (8, 5000), (9, 3500)) AS z (endpoint_id, udp_port)
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 8, 5000, 1), (1, 9, 3500, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

## Exile Island and Sevenfold in an existing development database

Both zones are prepared (level, ground, landing, Sevenfold's monsters: content 0303 and 0304) and their entry is
**closed** (`content.zone_entry_closed`, content 0310): the official way in is a GM's jail (Exile Island, Phase 8 Q15)
and a world event (Sevenfold, Phase 7); until then only a GM goes in. Like the other closed zones they are served in
development and production (K271 (2), 2026-12-23): in production open UDP 5500 and 7500 and TCP 25500 and 27500 to the
players, with the block of the production template below.

K326 (2026-12-25) confirms it: both zones are served on the development endpoints 11 and 12, and K271 (2) is read as
covering them. The comments of content 0303 and 0304 that say they get "no endpoint in the development rows" date from
before K271 (2); a migration that ran is not edited, so this note corrects them.

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, z.endpoint_id, e.listen_ip, e.advertised_ip, z.udp_port, 4096, true
FROM game.game_server_zone_endpoint e, (VALUES (11, 5500), (12, 7500)) AS z (endpoint_id, udp_port)
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 11, 5500, 1), (1, 12, 7500, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

## The closed zones in an existing development database

The dungeons and event arenas of Phase 5 Task 5b (packages 3 and 4), after the migrations content 0310 to 0319. Their
entry is closed (`content.zone_entry_closed`): a gate refuses every player but a full GM, and a GM's order moves anyone
in, until the Phase 7 task named in the row opens the zone. **Production serves them too** (K271, 2026-12-23): add them
there with the block of the production template below. The provisional
zones (−1 to −5) cannot be added: the database refuses a zone number below 1, the boot refuses it too.

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, z.endpoint_id, e.listen_ip, e.advertised_ip, z.udp_port, 4096, true
FROM game.game_server_zone_endpoint e,
    (VALUES (20, 2500), (21, 8000), (22, 8500), (23, 9000), (24, 15000), (25, 16500), (26, 17000), (27, 17500),
            (28, 10000), (29, 11000), (30, 12000), (31, 13000), (32, 18000), (33, 15500)) AS z (endpoint_id, udp_port)
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 20, 2500, 1), (1, 21, 8000, 1), (1, 22, 8500, 1), (1, 23, 9000, 1), (1, 24, 15000, 1), (1, 25, 16500, 1),
       (1, 26, 17000, 1), (1, 27, 17500, 1), (1, 28, 10000, 1), (1, 29, 11000, 1), (1, 30, 12000, 1), (1, 31, 13000, 1),
       (1, 32, 18000, 1), (1, 33, 15500, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```


## The Snowball War in an existing development database

K349 (content 0553): the Snowball War runs in zone 18501 on endpoint 34, whose row is channel 6 as the official
recording tells the client. Migration game 0546 adds the row to a server that serves 18000 when it runs; a database
whose 18000 row came later (the block above) takes it with this block. The boot lets a zone of one row name another
channel than 1 only when it is a room zone (`check_lone_channels`).

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, 34, e.listen_ip, e.advertised_ip, 18501, 4096, true
FROM game.game_server_zone_endpoint e
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 34, 18501, 6)
ON CONFLICT DO NOTHING;
COMMIT;
```


To close a zone's door again without a migration, disable its endpoint (`UPDATE game.game_server_zone_endpoint SET
enabled = false WHERE game_server_id = 1 AND endpoint_id = …`); to open its entry, delete its row of
`content.zone_entry_closed` (that is the opening task's migration, not an operator's edit).

## Ports below 1024

Protean's ZonePort is UDP 1000 and the login API's TLS port 443. On Linux (K29) binding a port
below 1024 needs the capability `CAP_NET_BIND_SERVICE`; without it the boot stops with the
listen error of that endpoint. Give it to the binary
(`sudo setcap 'cap_net_bind_service=+ep' target/release/ro-server`; repeat after each build) or to the
service (`AmbientCapabilities=CAP_NET_BIND_SERVICE`, as `ops/systemd/ro-server.service` does). Windows
needs nothing. The production firewall is written from these rows: `scripts/ops/firewall.sh`
([deployment.md](deployment.md)); there no zone may use a UDP port from 30000 on.

## `/servers`

`/servers` lists this process's own row while its state is `open` (a `closed` row is not listed;
the process still runs). Other open rows are not listed: `/characters` and `/create-character`
serve only this process's `server_id`, so a client could pick such a server and never enter it.

## Admin API

Reached like every admin route (R-SEC-2, `ro_admin::check_request`): from loopback (the default
admin bind `127.0.0.1:9130`), or, only when `admin.bind` is outside loopback, from an
`admin.allowed_cidrs` address with the admin token (`RO_ADMIN_TOKEN`).

`GET /game-servers` lists every server with its listeners, zone endpoints and channels as stored
(with the derived `tcp_port`). The commands (`POST /cmd/<name>`, body `{"args": [...]}`) run as one
transaction each: the server's row is locked, its rows are reloaded under the lock, the change is
applied and checked with the boot's rules (this process's mode), and only the changed columns are
written; two concurrent changes of one server are serialized, so neither is lost and their
combination is checked. The answer carries `"applies": "at the next start"`. Every change writes
an `admin:` log line with the row before and after. Listener and zone endpoint changes are allowed
for the server this process runs only (another server's rows are checked by its own process, or
changed with SQL); name and state for every server. A command that runs into the admin timeout is
aborted and rolls back unless its commit had already been sent: after a timeout check
`GET /game-servers`.

| Command | Arguments |
|---|---|
| `game-server-name` | `<server_id> <name>` (1 to 64 characters) |
| `game-server-state` | `<server_id> open\|closed` |
| `game-server-lan-public-ip` | `<server_id> <ip>\|-` (`-` clears it; this process's server only) |
| `game-server-listener` | `<listener_id> [listen_ip=<ip>] [port=<port>] [advertised_host=<host>\|-]` (`-` clears it) |
| `game-server-zone-endpoint` | `<server_id> <endpoint_id> [listen_ip=<ip>] [advertised_ip=<ip>] [udp_port=<port>]` |

Example (PowerShell on the server, admin listener `127.0.0.1:9130`):

```powershell
Invoke-RestMethod http://127.0.0.1:9130/game-servers | ConvertTo-Json -Depth 5
Invoke-RestMethod -Method Post http://127.0.0.1:9130/cmd/game-server-zone-endpoint `
  -ContentType application/json `
  -Body '{"args":["1","1","listen_ip=0.0.0.0","advertised_ip=192.168.1.103"]}'
```

Rows are added or removed with SQL; the admin API changes existing rows only.

## Row files (`ro-import game-server-rows`)

`ro-import game-server-rows --file <rows.toml> [--replace] [--db <url>]` applies pending migrations
and writes the rows of a TOML file: only into an empty `game.game_server` (exit code 1 when rows
exist), or with `--replace` over every row of the file's server id (listeners, zone endpoints and
channels; other servers untouched). A replace prints what it deleted first (`replaced server 1:
deleted 1 server row, 9 listeners, 5 zone endpoints, 5 channels`), so a wrong `RO_DB_URL` or server
id shows at once. The tool checks only the table constraints; the boot's rules (`validate_network`:
the LAN address, channel gaps, port clashes) are applied by the next boot, which refuses rows that
break them. The format (`tools/ro-import/src/game_server_rows.rs`; unknown
keys refused, `tls` follows the service, optional keys default as shown):

```toml
[server]
id = 1
name = "Rizeonline"
shard_name = "Rizeonline"
# state = "open", sort_order = 0, lan_public_ip = "203.0.113.6", crafting_recipe_list = 4

[[listener]]
service = "login_tls"
listen_ip = "0.0.0.0"
port = 443
# advertised_host = "...", enabled = true, sort_order = 0

[[zone_endpoint]]
endpoint_id = 1
listen_ip = "0.0.0.0"
advertised_ip = "192.168.1.103"
udp_port = 7000
channels = [{ zone_id = 7000, channel = 1 }]
# max_connections = 4096, enabled = true
```

The acceptance scripts (`scripts/phase0-acceptance.ps1` step 8, `scripts/phase1-acceptance.ps1`
step 5, `scripts/lib/acceptance-common.sh`) boot on free loopback ports this way: they write such a
file and apply it with `--replace` to their scratch database.

## SQL template (a new server, production)

```sql
BEGIN;
INSERT INTO game.game_server (game_server_id, name, shard_name, state, sort_order)
VALUES (1, 'Rizeonline', 'Rizeonline', 'open', 0);
INSERT INTO game.game_server_listener
    (game_server_id, service, listen_ip, port, advertised_host, tls, enabled, sort_order)
VALUES
    (1, 'login_tls',    '0.0.0.0', 443,  NULL, true,  true, 0),
    (1, 'chat_auction', '0.0.0.0', 8443, NULL, true,  true, 0),
    (1, 'chat_auction', '0.0.0.0', 8444, NULL, true,  true, 1),
    (1, 'clan',         '0.0.0.0', 2096, NULL, true,  true, 0),
    (1, 'clan',         '0.0.0.0', 2097, NULL, true,  true, 1),
    (1, 'clan_http',    '0.0.0.0', 8084, NULL, true,  true, 0),
    (1, 'subevent',     '0.0.0.0', 8435, NULL, true,  true, 0),
    (1, 'game_events',  '0.0.0.0', 3492, NULL, false, true, 0);
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
VALUES (1, 1, '0.0.0.0', '<public IPv4>', 7000, 4096, true);
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 1, 7000, 1);
COMMIT;
```

### The closed zones on a production server (K271)

Phase 5 Task 5b, after the migrations content 0300 to 0319: the 16 zones whose entry is closed
(`content.zone_entry_closed`) are served in production as in development, on the same endpoint ids (11, 12 and 20 to
33) and the ZonePort rule (UDP = the zone number, TCP + 20000; guessed, never recorded). Only a full GM goes in until
the task of each row opens it. Open UDP 2500, 5500, 7500, 8000, 8500, 9000, 10000, 11000, 12000, 13000, 15000, 15500, 16500,
17000, 17500, 18000 and TCP 22500, 25500, 27500, 28000, 28500, 29000, 30000, 31000, 32000, 33000, 35000, 35500, 36500, 37000,
37500, 38000 to the players. The addresses are those of endpoint 1; the block may run again (it adds only what is missing).

```sql
BEGIN;
INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT 1, z.endpoint_id, e.listen_ip, e.advertised_ip, z.udp_port, 4096, true
FROM game.game_server_zone_endpoint e,
    (VALUES (11, 5500), (12, 7500), (20, 2500), (21, 8000), (22, 8500), (23, 9000), (24, 15000), (25, 16500), (26, 17000), (27, 17500),
            (28, 10000), (29, 11000), (30, 12000), (31, 13000), (32, 18000), (33, 15500)) AS z (endpoint_id, udp_port)
WHERE e.game_server_id = 1 AND e.endpoint_id = 1
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
VALUES (1, 11, 5500, 1), (1, 12, 7500, 1), (1, 20, 2500, 1), (1, 21, 8000, 1), (1, 22, 8500, 1), (1, 23, 9000, 1), (1, 24, 15000, 1), (1, 25, 16500, 1),
       (1, 26, 17000, 1), (1, 27, 17500, 1), (1, 28, 10000, 1), (1, 29, 11000, 1), (1, 30, 12000, 1), (1, 31, 13000, 1),
       (1, 32, 18000, 1), (1, 33, 15500, 1)
ON CONFLICT DO NOTHING;
COMMIT;
```

The same rows in a row file (`ro-import game-server-rows`) are 16 `[[zone_endpoint]]` blocks with these ids, ports and
`channels = [{ zone_id = <zone>, channel = 1 }]`.
