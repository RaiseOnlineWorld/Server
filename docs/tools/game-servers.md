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
`[zone_endpoint_limits]` (`tcp_handshake_timeout_ms`, `udp_login_timeout_ms`,
`udp_idle_timeout_ms`, `udp_recently_closed_ms`, `udp_max_pending`, `udp_poll_interval_ms`,
`udp_outbound_queue`, `udp_inbound`; unknown keys refused) applies to every endpoint; each key defaults to
the code default. `udp_inbound` is what one UDP link may send, `{ packets_per_s, bytes_per_s, burst }`:
an absent key keeps the UDP default; a datagram over it is dropped, the link stays. The connection cap is the row's `max_connections`.

The rows are read once at boot, before any listener binds, and checked; a change (admin API or SQL)
applies at the next start. Nothing is rebound while the server runs.

## Tables (migration `migrations/game/0012_game_server.sql`)

| Table | One row per | Columns |
|---|---|---|
| `game.game_server` | server | `game_server_id` (the `/servers` `ID`, 1..), `name` (the `/servers` `Name`), `shard_name` (clan `get-server` reply), `state` (`open` = listed by `/servers`, `closed` = not listed), `sort_order` (order of the `/servers` entries), `lan_public_ip` (NULL by default: the LAN's public address, written as the pre-login ticket's `ip` claim for a peer inside the LAN; Task 42, guessed; neither unspecified nor loopback), `created_at`, `updated_at` |
| `game.game_server_listener` | listening socket | `listener_id` (generated; the admin command names it), `game_server_id`, `service`, `listen_ip`, `port` (0: the system chooses, tests), `advertised_host` (NULL: the catalog host), `tls`, `enabled`, `sort_order` (bind order within the service, then the port), timestamps |
| `game.game_server_zone_endpoint` | zone endpoint (ZonePort pair) | `game_server_id`, `endpoint_id`, `listen_ip`, `advertised_ip` (the login API's `ZoneIP`, IPv4), `udp_port` (the `ZonePort`), `max_connections` (TCP), `enabled`, timestamps |
| `game.game_server_endpoint_zone` | channel an endpoint serves | `game_server_id`, `endpoint_id`, `zone_id` (the content zone *M*), `channel` (*n*, from 1); key `(server, endpoint, zone, channel)`, unique `(server, zone, channel)`: one instance is started per row |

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

The zone endpoint's TCP port is never stored: the client adds the catalog's `tcp.port_offset`
(20000) to the `ZonePort` itself, so TCP = `udp_port + 20000` (Dorion: UDP 7000, TCP 27000).

Channels (K113 Q2): channel *n* of zone *M* has its own UDP/TCP pair; it is a
`game_server_endpoint_zone` row `(zone_id = M, channel = n)` on its endpoint. The zone number the
client is sent for it is *M + n − 1* (Dorion 1..5 = 7000..7004, `docs/phase-2/re/R-06-07-channels.md`;
used from Phase 2 Task 17 on). The number of channels of a zone is the number of its rows: K116
puts every endpoint in the database, which supersedes the "fixed count from config" of K113 Q3 for
the endpoint list. The enabled channels of a zone must be 1..*n* without a gap, so disabling an
endpoint never renumbers the others (the boot refuses the gap instead).

## Boot checks (`crates/ro-server/src/network.rs`)

The boot refuses, naming the server and the row:

- no row for the config's `server_id`;
- no enabled `login_tls`, `chat_auction` or `clan` listener, or no enabled zone endpoint; more than
  one enabled `login_tls` or `login_dev` listener;
- a `tls` value that does not match the service;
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
hosts NULL, and the zone endpoints of the Phase 2 zones (K113 Q6, Task 24) on `127.0.0.1`,
advertised as `127.0.0.1` (`tools/ro-import/src/seed.rs`, `DEVELOPMENT_ZONES`):

| Endpoint | Zone | Channel | UDP / TCP | Basis |
|---|---|---|---|---|
| 1 | 7000 Dorion | 1 | 7000 / 27000 | official (spec 7.2) |
| 2 | 7000 Dorion | 2 (wire zone number 7001) | 7001 / 27001 | official session 2 |
| 3 | 2000 Lunaskar Kingdom | 1 | 2000 / 22000 | official session 2 (there on another server address) |
| 4 | 1000 Protean Kingdom | 1 | 1000 / 21000 | the ZonePort rule (`zone_definition.md` decision 3); not observed, guessed |
| 5 | 6000 Death Valley | 1 | 6000 / 26000 | proxy captures |

The official server runs the zones on separate server addresses; locally every zone runs in this
one process. Each instance opens its zone's default level (`content.zone_map`, Task 9). In
development each Dorion channel has 2 seats (`[[channel_capacity]]` in `config/development.toml`,
guessed) for the fill-first check: the third player goes to channel 2; production keeps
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

## Ports below 1024

Protean's ZonePort is UDP 1000 and the login API's TLS port 443. On Linux (K29) binding a port
below 1024 needs the capability `CAP_NET_BIND_SERVICE`; without it the boot stops with the
listen error of that endpoint. Give it to the binary
(`sudo setcap 'cap_net_bind_service=+ep' target/release/ro-server`; repeat after each build) or to the
service (`AmbientCapabilities=CAP_NET_BIND_SERVICE` in a systemd unit). Windows needs nothing.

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
channels; other servers untouched). The format (`tools/ro-import/src/game_server_rows.rs`; unknown
keys refused, `tls` follows the service, optional keys default as shown):

```toml
[server]
id = 1
name = "Rizeonline"
shard_name = "Rizeonline"
# state = "open", sort_order = 0, lan_public_ip = "203.0.113.6"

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
