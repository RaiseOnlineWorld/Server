# RiseOnline Rust Server — Design Document

- **Date:** 2026-12-06
- **Status:** **APPROVED (2026-12-06).** Plans: `docs/superpowers/plans/2026-12-06-roadmap.md`, `docs/superpowers/plans/2026-12-06-phase-0-foundation.md`. Items marked **(B)** were decided by Claude; they can be challenged.
- **Source decisions:** `docs/brainstorm/2026-12-06-decision-log.md` (K1–K43). This document turns those decisions into a design; in case of conflict, the decision log prevails.
- **Change notes:**
  - 2026-12-11, Phase 3 Task 3 (K129, K58, K132): changed the §17 summary rows of Phases 3 and 4, added §17 "Phase 3 — Combat" (twelve acceptance criteria), the serial sentence and the three item-transaction commit classes in §11.4, the Phase 3 server tables in §11.3.1, the no-injection rule in §18.3 and two risk lines in §20. Approved by the user on 2026-12-11 (K133).
  - 2026-12-10, Phase 2 Task 2 (K113 Q2/Q3/Q10/Q13, K116, K119): changed §8 "Capacity" and "Network routing" (channels like Rise: channel *n* of main zone *M* is wire zone number *M + n − 1* with its own endpoint; fill-first; channel change per the Phase 2 RE), added §17 "Phase 2 — World" (ten acceptance criteria) and updated §20 (channel defaults, Phase 2 risk lines). Content approved 2026-12-10, K119.

---

## 1. Purpose and rationale

Rewrite the dedicated server emulator that serves the RiseOnline (UE5.8) client **in Rust, at production quality**.

Today the Node.js emulator (`C:\riseonlinepoc\server`) is in a playable state: login, character selection, zone TCP and UDP replication work; you can walk around in the game, and many features exist, even if as stubs. But the code grew during the RE process: 15+ services in a single file, "just in case" port sweeps, replay blobs copied from pcaps, a single 364 KB UDP file. This base cannot carry the 3,000–5,000 CCU target. Node is dropped (K2); the accumulated knowledge (docs, data, tests) is carried over to Rust with a clean architecture.

## 2. Goals

1. With the real client: login → character create → character select → in game (Phase 1), followed by a fully playable MMO (Phase 2–7).
2. **3,000–5,000 CCU on a single machine** (K13), stable ticks, low latency. Criterion: in the Phase 8 load test (bot client, 5,000 connections), each instance's p99 tick duration stays below the tick period and the tick budget overrun counter does not increase (metrics §16).
3. **Single source of truth:** the protocol (enums, opcodes, sub-opcodes, RPCs, replication fields) lives in a machine-readable catalog; code and documentation are generated from it (K14).
4. **Single standard data model:** all static and dynamic tables redesigned, English snake_case, in Postgres (K11, K17).
5. **Server-authoritative** game logic from the start (K18).
6. Hot-reloadable quest/NPC/event content with Lua (K16).
7. Multiple instances on the same map at the same time, and multiple events on one instance at the same time (K7, K15).

## 3. Non-goals

- Client side: launcher, EOS/EAC side, client patches (K23).
- Multi-process / multi-machine distributed architecture (K4). Module boundaries are drawn so as not to prevent this, but no distribution is done.
- New development on the Node.js code (K2).
- Navmesh generation until Phase 8 (K18): the validation interface exists and returns `true` for every coordinate.

## 4. Anti-goals (count as failure even if technically working)

- **A server that runs on replay.** No responding with packets/blobs copied from pcaps in production code; every packet is generated from the model. If an unavoidable constant exists (e.g. a fixed export table the client expects), it is defined as a constant in the catalog together with its source (provenance), not embedded in the code. (B)
- **Port sweep / guessing.** Every listened port comes from the game-server tables (K116; the admin port from config) and corresponds to a single defined service (zone ports to a zone endpoint, the others to the login/social/admin service).
- **Two manually synchronized sources.** Writing an opcode separately in code and in docs; a table living under two different namings.
- **I/O that blocks the tick.** Waiting on DB, file or network inside an instance tick.
- **Trusting the client.** Damage, position and inventory operations are not accepted with the value the client claims.

## 5. Constraints

- The client cannot be modified: UE5.8 IpNetDriver behavior (NMT, bunch, RepLayout, NetGUID) must be matched **at the bit level**.
- On event/dungeon entry the client teleports to a different ZonePort (K12); TCP port = ZonePort + 20000 (Node finding).
- The development environment is Windows 11; **production is Linux** (K29). The code compiles on both platforms; Linux-specific optimizations (e.g. io_uring, jemalloc) are allowed in the production build, but there must be a fallback path on Windows.
- PostgreSQL (installed locally, v19).

## 6. Approaches

### 6.1 In-instance game state (K24)

| | A) Typed structs + ordered systems | B) Per-instance ECS (bevy_ecs) |
|---|---|---|
| Replication | UE actor class ↔ Rust struct one-to-one; the catalog schema binds directly | Class-based field order must be rebuilt from components for each actor |
| HDKO port | Logic is carried over almost line by line | OOP logic must be rethought |
| Event flexibility | `EventModule` trait + layered rules | Add/remove systems/resources, natural |
| Performance | Sufficient for a few hundred entities per instance | Cache advantage is marginal at this scale |
| Weakness | Needs a `Unit` core for shared behavior (solved in §9) | Version volatility, replication mismatch |

**Chosen: A.** Rationale: the most valuable asset is the class-based, field-by-field documented replication; A translates it directly into types. ECS's flexibility gain is covered by `EventModule` + layered rules.

### 6.2 Process architecture (K4)

Single process, modular. Multi-process was rejected: IPC complexity and debugging difficulty, and the target scale can be met on a single machine.

### 6.3 Protocol definition (K14)

Data file + codegen was chosen. Rejected: hand-written Rust (docs and code diverge), markdown + hand-written Rust (same problem, extra step).

### 6.4 Technology stack (K25)

Source: three research reports (`docs/research/01..03`). Versions were taken from crates.io as of 2026-12-06. The items marked **(B)** below are choices where I made the decision, with the rationale written down; the user can object.

| Area | Choice | Rationale / note |
|---|---|---|
| Async runtime | tokio 1.53.x **LTS** (multi-thread, work-stealing) (B) | Work-stealing fits better since map loads will be uneven. compio/monoio/glommio are not mature or lack Windows support |
| UDP I/O | Our own `DatagramIo` abstraction. Windows/dev: tokio `UdpSocket` + `socket2`. Linux prod: `recvmmsg`/`sendmmsg` batched I/O, optional `SO_REUSEPORT` (B) | io_uring only if measurements call for it. On Windows `WSAECONNRESET` (10054) must be handled manually, otherwise a single disconnecting client takes down the whole port |
| TCP framing | tokio-util codec + manual STX/len/ETX + XOR | The frame relies on the length field; ETX is only for validation |
| TLS | rustls 0.23 + aws-lc-rs + tokio-rustls | TLS terminates inside the application; the certificate is read from config and can be reloaded (K31). Applies to both the login HTTPS and the Socket.IO WSS ports. ring is the fallback option. A small migration will be needed when rustls 0.24 comes out |
| HTTP / admin WS | axum 0.8 + tower-http | socketioxide is a tower layer, which makes axum mandatory |
| Socket.IO | socketioxide `=0.19.1` (pinned to the exact version), websocket transport only | Single-maintainer 0.x project → **spike with the real client in Phase 0**. Plan B: a hand-written EIO4/SIO-v5 subset that supports only websocket |
| Channels | Bounded `tokio::sync::mpsc`, drained with `try_recv` at tick start. flume if a sync/async bridge is needed | — |
| Tick | Per-instance `tokio::time::interval` + `MissedTickBehavior::Skip`, measured `dt` | `timeBeginPeriod(1)` in the Windows dev environment |
| Postgres | sqlx 0.9 (offline `.sqlx`, `UNNEST` batch writes) | Plan B: tokio-postgres + deadpool + cornucopia |
| Migration | sqlx migrate; separate `migrations/content/` and `migrations/game/` folders. Automatic at boot in dev, command-only in prod (B) | Since both folders are applied to the same database, each must have **its own migration table** (via a per-schema `search_path`: `content._sqlx_migrations`, `game._sqlx_migrations`; Phase 0 plan Task 11); if a single table is shared, sqlx counts the other folder's versions as "missing migrations". At prod boot only an "is the schema version the expected one" check is done; on mismatch the server does not start |
| Catalog / config | TOML (`toml` 1.x, `toml_edit`), JSON Schema via schemars (editor validation); confique for config (B) | YAML's maintenance was abandoned, KDL's serde support is not mature |
| Codegen | Separate `ro-codegen` binary; output is committed to the repo, `--check` in CI. quote + prettyplease. No proc-macro for replication (B) | K14 was updated in the decision log accordingly (`ro-codegen` instead of `build.rs`). The single source + codegen principle stays the same. Committed code is visible in the IDE and build times stay low |
| Bit I/O | Hand-written `ro-bitstream` (UE `SerializeInt(max)`, packed int, FString, NetGUID). Test oracle: bitstream-io | No crate matches UE semantics |
| zlib (TCP 0x04) | A thin `ro-zlib` wrapper over **libz-sys static + stock zlib**. Golden test against Node's 1.3.1 port, self-check at startup, zlib-ng ban via cargo-deny | Measured: stock zlib 432/432 byte-exact. zlib-rs, zlib-ng and miniz_oxide produce **different bytes**. Since the system zlib on Fedora is actually zlib-ng, there is no linking against the system library |
| lz4 | lz4_flex 0.14 (safe defaults) | The C `lz4` crate if byte-exact compression is needed. Where it is used is clarified in Phase 0 |
| Password / JWT | argon2 (Argon2id, `spawn_blocking` + semaphore); jsonwebtoken 12 | Header order differs from Node (`typ` first). If the token bytes matter, HS256 is signed manually; verified in Phase 0 |
| Mail (SMTP) | lettre 0.11 (`smtp-transport`, `tokio1-rustls`, `aws-lc-rs`, `rustls-native-certs`; no `builder`) | K309 (3): the account panel's reset and confirmation mails over rustls, no native TLS or OpenSSL. The panel writes the plain-text mail itself: the builder's quoted_printable is 0BSD and `webpki-roots` CDLA-Permissive-2.0, neither on the `deny.toml` allow-list |
| Import tools | rusqlite (bundled, running the schema dump in in-memory SQLite), serde_json + serde_path_to_error | — |
| Lua | **mlua + Luau** (B), one VM per instance, with the `send` feature | `send` is mandatory: since the instance task runs on the work-stealing runtime via `tokio::spawn`, it must be `Send`; therefore every closure and userdata given to the VM must also be `Send` (`Rc`/`RefCell` cannot be captured). The VM is used only from its own instance task and is not shared with other tasks. The interrupt fires on every call and loop, so the tick budget is protected; the sandbox is built in. HDKO's 796 scripts are compatible with Lua 5.1 syntax (no `goto`, no 5.3+ operators) and can be ported. LuaJIT cannot enforce a reliable time limit |
| Entity storage | slotmap 1.x (`get_disjoint_mut`, `SecondaryMap`) | On the network a separate NetId is used, not the slotmap key |
| AOI | Our own uniform grid (hysteresis between enter/exit radius, per-player visible entity limit, distance-based priority) | — |
| Allocator | Linux prod: tikv-jemallocator (+ heap profiling); Windows dev: mimalloc (B) | Compared against mimalloc in the Linux load test |
| Hash | foldhash by default; std SipHash for client-controlled string keys | Against HashDoS |
| Log / metrics | tracing + tracing-subscriber (JSON) + tracing-appender; metrics 0.25 + Prometheus exporter | No OpenTelemetry for now |
| Profiling | Tracy (behind a feature), samply; perf + pprof-rs on Linux | No Superluminal (B) |
| Test | cargo-nextest, insta (golden), proptest, criterion; for load testing, a bot client that shares the protocol crate | — |
| Other | thiserror + anyhow, glam, jiff (+jiff-sqlx), std locks, arc-swap (static content reload) | — |
| Coordinates | f32 inside the server (glam `Vec3`); on the wire, the format UE expects (B) | f32 precision is ~0.06 uu even at 10 km, sufficient for MMO maps. f64 only in wire conversion |
| Navmesh (Phase 8) | Decision in Phase 8. Preliminary suggestion: export the geometry from UE and re-bake it on the server with the same Recast parameters (rerecast) | — |

---

## 7. Architecture overview

```
                         ┌────────────────────── ro-server (single process) ─────────────────────┐
 Client ── HTTPS ───────►│ login (HTTP/JWT, auto_register)                                        │
        ── WS/Socket.IO ►│ social (chat / auction / clan / luckydraw)                             │
        ── TCP zone ────►│ zone endpoint ─┐                                                       │
        ── UDP zone ────►│ zone endpoint ─┼─► router (token/session → instance) ─► Instance task  │
                         │                │                                      (tick: input →  │
                         │                │                                       movement → ai →│
                         │                │                                       combat → events│
                         │                │                                       → replication) │
                         │  world (instance manager, teleport, global state)                      │
                         │  content (static content, Arc, reload)   script (Lua)                  │
                         │  persistence (async DB queue) ──► PostgreSQL                           │
                         │  admin (HTTP/WS, loopback only)                                        │
                         └────────────────────────────────────────────────────────────────────────┘
```

### 7.1 Workspace structure (proposal, the Rust equivalent of HDKO's layer separation)

```
rizeonline/
  Cargo.toml                 # workspace
  catalog/                   # PROTOCOL CATALOG (single source of truth, TOML); internal layout §7.3
    enums/
    tcp/opcodes/
    udp/classes/
    udp/rpcs/
    http/
    socketio/
    builds/<build>/          # layer specific to a client build (K36, §18.4)
  migrations/                # DB migrations (sqlx)
    content/                 # static content schema
    game/                    # dynamic data schema + server_settings table
  config/                    # development.toml, production.toml
  scripts/lua/               # Luau scripts (hot reload)
    quests/
    npc/
    events/
  crates/
    ro-util/                 # id types, time, error types, shared helpers
    ro-bitstream/            # UE FBitReader/FBitWriter semantics
    ro-protocol/             # enum/opcode/packet/RepLayout types GENERATED from the catalog
    ro-zlib/                 # stock zlib (libz-sys static) wrapper, byte-exact 0x04
    ro-net-tcp/              # zone TCP framing (STX/ETX) + XOR cipher
    ro-net-ue/               # IpNetDriver: NMT, packet/bunch, channels, NetGUID, replication engine
    ro-db/                   # repository traits + Postgres impl + in-memory stub
    ro-content/              # static content model, loading at boot, reload
    ro-game/                 # Unit, Player, Npc, Instance, systems, EventModule
    ro-script/               # Lua binding layer
    ro-login/                # login HTTP API
    ro-social/               # Socket.IO services
    ro-admin/                # admin HTTP/WS API
    ro-server/               # binary: config, wiring, startup
  tools/
    ro-codegen/              # catalog/ → generates ro-protocol + docs
    ro-import/               # data/builds/<build>/ snapshot → content schema
    ro-pcap/                 # pcap corpus → tests/golden/ fixtures
  data/
    builds/<build>/          # per-build snapshot of the external data pipeline (§18.4); input of ro-import
  tests/
    golden/                  # byte-exact golden fixtures (ro-pcap output, tagged with build identity)
  docs/
    brainstorm/  research/  superpowers/specs/
    data/tables/           # table design documents (§11.3)
    data/mapping/            # new name ↔ original Rise/KO mapping (§11.2)
    protocol/                # GENERATED from the catalog, not hand-written (§7.3)
```

**The dependency direction is one-way** (HDKO rule; `A ← B` = B depends on A): `ro-util ← ro-bitstream ← ro-protocol ← ro-net-*`; `ro-zlib ← ro-net-tcp`; `ro-zlib ← ro-protocol` (K58, catalog field type `zlib_message`); `ro-db ← ro-content ← ro-game ← ro-script`; `ro-protocol ← ro-content` (the content model uses the catalog enums: race, nation, class, zone and room types). `ro-game` depends on `ro-protocol` for the generated replicated types and packet types, and on `ro-net-*` for transport; `ro-net-*` does not know the game types and works only through the traits in `ro-protocol` (`Replicated` etc.). `ro-login` does not import `ro-game`; only `ro-server` wires everything together.

### 7.2 Services and ports

**Amended by K116 (2026-12-10):** the server list and every port and address come from the database, not from `config/*.toml`: `game.game_server` (id, name, shard name, open/closed, sort order), `game.game_server_listener` (per service: listen IP, port, advertised host, TLS), `game.game_server_zone_endpoint` (listen IP, advertised IPv4 `ZoneIP`, UDP port; TCP = UDP + `tcp.port_offset` 20000, never stored) and `game.game_server_endpoint_zone` (the channels an endpoint serves: zone *M* and channel *n*; the client is sent zone number *M + n − 1*, K113 Q2; the channel count of a zone is its number of rows, gapless from 1). The config keeps the database connection, the admin listener (loopback) and non-network tunables (among them `[zone_endpoint_limits]`, the endpoint timers); its `server_id` selects the row. The rows are read once at boot and changed through the loopback admin API or SQL, applied at the next start (`docs/tools/game-servers.md`). The known values in Node are the development seed `ro-import import` writes into an empty table (Dorion UDP 7000 / TCP 27000; login 443 + dev 9200; game-events 3492; chat/auction 8443/8444; subevent 8435; clan 2096/2097/8084; Lunaskar 2000 / 22000 when its zone is added). The real values are verified in Phase 0 against the Node peer and the docs.

### 7.3 Protocol catalog (K6, K14, K36)

```
catalog/
  enums/            # from SDK/dump (2677 enums; `game-enums.txt` is outdated and partial): EEVTRoomType, AuthorityTypes, ... (one file per group)
  tcp/
    framing.toml    # STX/ETX, cipher parameters
    opcodes/        # group by group: login, character, movement, actor-lifecycle, system-zone-time, ...
                    # each opcode: id, direction, sub-opcodes, fields (name, type, length), source document, status
  udp/
    nmt.toml        # NMT control messages
    classes/        # RepLayout per actor class: field, handle, type, condition
    rpcs/           # RPCs per class: name, direction, parameters
    constants.toml  # constants (with provenance)
  http/             # login API request/response shapes
  socketio/         # side service events
  builds/<build>/   # values that vary by build (§18.4); same substructure, overrides the base layer per record
```

- Every record must have a `source` field (which document/pcap/dump it came from) and a `status` field (`verified` / `observed` / `guessed`).
- `ro-codegen` generates from the catalog: Rust types + encoder/decoder (`ro-protocol`), documentation (`docs/protocol/` — not hand-written), a coverage report (known / implemented / required for Phase 1).

---

## 8. Map / zone / instance / event model (K7, K12, K15 — approved)

1. **MapTemplate** (static, `Arc`, shared): umap path (e.g. `/Game/Maps/Dorion/L_Dorion`), navmesh/mapgrid (none for now), fixed spawn points, gates, region boundaries.
2. **ZoneDefinition** (purpose): MapTemplate + a rule set: type (town/field/pvp-war/pvp-match/dungeon/event), player limit, PvP rules, death rules, default events. The same map can be used in more than one ZoneDefinition.
3. **Instance** (runtime): a live copy of a ZoneDefinition. It has its own actors, NetGUID space, connections and tick. There can be N of them from the same definition at the same time.
   - **Capacity (K34, channels like Rise per K113 Q2/Q3):** ~300–500 players per instance. Extra players go to a **channel**, which is another instance of the same definition (Dorion 1, Dorion 2…).
     - **Wire zone number.** Channel *n* of a ZoneDefinition with main zone number *M* runs as its own instance with wire zone number *M + n − 1*, computed with checked arithmetic. Rise numbers them this way (R-07, verified: Dorion 1..5 = 7000..7004, Lunaskar 1..2 = 2000..2001; "Dorion 7" = 7006 in `docs/data/event-spawn-model.md` §1.3). The 0x35 zone card names the channel "`<Zone> n`".
     - **Boot checks.** The server refuses to boot when a channel number collides with another zone's number or another channel's number, or when the addition overflows.
     - **Placement.** **World picks the channel**, at character selection or at teleport time, and binds the result to the credential. Placement is fill-first: the lowest channel with room, with the per-instance capacity from config. A player who asks for a channel through a channel change gets that channel if it has room.
     - **The client knows its channel.** It connects to the channel's own endpoint ("Network routing" below).
     - **Opening and closing.** Channels are designed to open and close at runtime (World `open_channel` / `close_channel`). Phase 2 opens a fixed set per zone at boot. That set is the zone's channel rows in the game-server tables (K116; K113 Q3 said "from config", which K116 amends).
     - **Slot reservation.** To prevent the limit from being exceeded in a race condition, a time-limited slot is reserved in the target instance when the credential is issued; if the client does not connect, the slot is freed when the time expires.
   - **NetGUID scope (verified in Phase 0, `udp.netguid.scope`):** NetGUIDs belong to the **instance**, as in UE's `UNetDriver::GuidCache`; connections to the same server share them. Their values differ in every session (`udp.netguid.values_session_dependent`), so they need not equal Node's or the official server's. Golden tests map NetGUIDs (for example by order of first use) before comparing bytes. Node's per-connection allocation is not followed.
4. **EventModule**: multiple events can be attached to one instance at the same time. Each has its own state machine (`EEVTRoomStatement`-like: WaitingEvent → … → Running → Finished → Completed), config and rule overrides. They can be attached and detached at runtime; they can run in mutually independent states.
   - **Rule resolution:** `ZoneDefinition default ← active event overrides` (in a fixed priority order). For conflicting overrides, the priority is specified in the event definition.
   - **Hooks:** `on_attach`, `on_detach`, `on_tick`, `on_player_enter/leave`, `on_unit_killed`, `on_item_used`, `can_attack(a, b)`… Most of the event logic can come from Lua (§12).

**Network routing (K12):** each ZonePort is an *endpoint* (a `game.game_server_zone_endpoint` row, K116; a channel with its own port pair, K113 Q2, is one more endpoint row with its zone row). The session/teleport token brought by the client is resolved to an `instance_id` at the endpoint, and the connection is handed over to that instance's task. The same port can serve more than one instance; the number of ports is independent of the number of instances. Rules the builder must follow:

- **Credentials and their mapping live in World.** Verified in Phase 0 (`catalog/tcp/facts.toml`, `catalog/udp/facts.toml`), there are three:
  - **First zone login (TCP 0x01, LoginType=1):** no token; the client sends the SessionKey from `POST /login` and its character id.
  - **Zone change (TCP 0x01, LoginType=2):** `TeleportHash`, issued by the old instance (RPC `TeleportUserSucces`), plus the SessionKey.
  - **UDP (NMT_Login):** `GuidHash`, which the new instance issues in its accepting s2c 0x01.
  Each is bound to the `(account, character, instance_id)` triple; the endpoint resolves it by asking World, and a connection that cannot be resolved is rejected. Lifetime and single use were not observable on the official server: **they are our design decision** (R-PROTO-10): single-use and time-limited. While the old instance still holds the player, the new instance refuses with s2c 0x01 result 0 and `?ErrorMessage=Teleport Wait?ReLogin=1`; this refusal does not consume the token (observed: the same token was accepted 10.1 s later). The string the client sends in c2s 0x05/03 is a static gate GUID from the level, not a token.
- **The socket belongs to the endpoint, not to the instance.** On UDP the endpoint listens on a single socket and separates datagrams by remote address (`ip:port`). The handshake until the token arrives (NMT Hello/Challenge) runs at the endpoint, independent of the instance; once the token is resolved, a `remote address → (instance, connection)` entry is opened and subsequent datagrams are written to that instance's inbound queue. Non-handshake datagrams from an unknown address are dropped.
- **The TCP and UDP connections of the same session land on the same instance**; both are resolved from the same token/session record.
- **Every channel has its own endpoint (K113 Q2, K116).** Its port pair comes from the game-server tables, not from config:
  - The UDP port is the `ZonePort` the client is given.
  - The TCP port is UDP + `tcp.port_offset`.

  How the client reaches the channel:
  - **On a transfer:** the client connects to the port named in `BeaconTeleportUser.ZonePort` (with `ZoneAdress` and `ZoneKanalID`; `catalog/udp/structs.toml`).
  - **At selection:** the login API names the port in the `/servers` channel row (`KanalIP`, `KanalPort`).

  Rise's own data says ZonePort = zone number (`docs/data/tables/zone_definition.md` §4 decision 3), which gives Dorion ch2 = 7001. That is observed for channel 1 and **guessed** for channels ≥ 2 until the proxied official session (plan Task 13). Because the endpoint rows hold whatever port is chosen, the design does not depend on the answer.

  K12 stays true: the endpoint still resolves the credential through World, and one endpoint may still serve more than one instance (events, dungeons).
- **Channel change (Phase 2 RE R-06; `docs/phase-2/re/R-06-07-channels.md`).**
  - **Channel list.** The client learns the list from `SocialGameState_C.zoneChannelInfo`, a replicated `TArray<ZoneNetworkChannel>` with RepNotify. Each row is `{m_nZoneNumber, ZoneName, ZoneSpesificParameters}` and carries no load or user count. The current channel's rules are `CurrentChannelSpesificRules`, whose `ChannelId` is the index 1..n.
  - **Request.** The client asks with the server RPC `MMO_Native_Player.ServerChangeChannel(ChannelNumber)`. `ChannelNumber` is the channel index 1..n, not the zone number. Do not confuse this with the chat-channel RPC `Server_JoinChannelID`.
  - **Transfer.** World treats the request as a teleport of `EDoTeleportType` Channel. The enum is {None 0, Channel 1, Gate 2}; a gate teleport is Gate. The old instance gives the player up behind the final-save barrier (§11.4). The client receives `BeaconTeleportUser{ZoneKanalID = n, ZoneAdress, ZonePort, …}` and the `TeleportHash` (RPC `TeleportUserSucces`, as for a zone change) and reconnects to the channel's endpoint with TCP 0x01 LoginType 2. This is the same handover as a zone change, and the new instance sends 0x35 "`<Zone> n`".
  - **Open points.** The exact wire sequence after the RPC is in no capture, and neither are the client-side change gate (`bCanChangeChannelState`) conditions. Their ordering is **guessed** until plan Task 13.
- **Single active session:** an account can be in only one instance at a time. A new login drops the old session, and the new instance does not load the character before the old instance's final save has completed (§11.4).

**World (instance manager):** creating/closing instances, the teleport flow (exit from the old instance → token generation → new endpoint info to the client → entry into the new instance), dungeon/event matchmaking, global state (rankings, king, war schedule). It talks to instances only via messages.

## 9. In-instance model (K24)

### 9.1 Shared `Unit` core (composition, no inheritance)

- `Unit`: the shared state of players and NPCs: `UnitRef` identity, position/rotation/velocity, base + derived stats, HP/MP, `BuffSet`, state flags (dead, stealth, stun…), combat state (target, cooldowns, last attack time), nation/faction.
- `Player { unit: Unit, account, inventory, equipment, quests, conn: ConnHandle, … }`
- `Npc { unit: Unit, template: Arc<NpcTemplate>, ai: AiState, spawn: SpawnRef, … }`
- `trait AsUnit { fn unit(&self) -> &Unit; fn unit_mut(&mut self) -> &mut Unit; }` + hooks with default implementations for type-specific behaviors (`on_death`, damage modifiers, loot behavior).
- Combat, buff and stat calculation systems are written **only against `Unit`**: written once, they work the same for players and NPCs. This removes the weakness of approach A.
- `UnitRef = Player(PlayerId) | Npc(NpcId) | …`; `Instance::unit(r)` / `unit_mut(r)` hide the arena difference.

### 9.2 Storage

Inside the instance, typed arenas with generational IDs: `Arena<PlayerId, Player>`, `Arena<NpcId, Npc>`, dropped items, objects. On ID reuse, old references become invalid (generation). The arena crate is slotmap (§6.4). Arena keys stay inside the instance; they are not used on the network or in the DB (NetId/NetGUID on the network, a persistent id in the DB).

### 9.3 Two-phase tick

```
tick(dt):
  1. input     — take commands from connections in order (validation starts here)
  2. compute   — movement, ai, combat, buff durations, event on_tick:
                 runs READ-ONLY, produces Effect commands
                 (Damage{from,to,amount,kind}, Heal, ApplyBuff, RemoveBuff, Kill, Spawn, Despawn, Teleport, GiveItem…)
  3. apply     — applies Effects in order; event hooks (on_unit_killed…) fire here,
                 may produce new Effects (limited depth)
  4. persist   — push persistent changes to the persistence queue (non-blocking)
  5. replicate — serialize dirty actors per each connection's area of interest and send;
                 dirty bits are cleared only after all connections have been processed
```

There is no `await` inside the tick: inbound queues are drained with `try_recv`, outputs are written with `try_send` (§10). Waiting happens only between two ticks.

Gains: attacker and victim are never `&mut` at the same time; all state changes go through a single place (anti-cheat, logging, testing with replay); event hooks fit in naturally.

### 9.4 Packets are produced inside the entity (K24)

- **UDP replication:** each replicated actor struct implements the `Replicated` trait generated from the catalog: class identity, field schema and `write_props(&self, w: &mut BitWriter, mask, ctx)`. Field order, handle, type and width come from the catalog. The replicated structs and trait implementations are generated by `ro-codegen`; no proc-macro is used (§6.4). Game-logic-specific, non-replicated fields are kept in a separate struct and attached to the generated struct by composition.
- **Single canonical copy (B):** the values used by game logic (position, HP/MP, state flags… inside `Unit`) are canonical; the generated replicated struct is their wire projection. The projection is updated only in the apply phase, as Effects are applied. Systems do not read the replicated struct and do not write it directly; otherwise the two copies of the same value diverge.
- **Change tracking:** replicated fields are held in a dirty-bit wrapper (`Rep<T>`: the generated setter marks the relevant bit). A per-connection acknowledged state (UE `RepChangelist` / shadow state logic) is kept; only changes that connection has not seen are written. The exact mechanism is settled in Phase 0 with reference to the working implementation in Node and the docs; whichever mechanism is chosen, the following invariants must hold:
  - A single dirty bit set per actor is not enough for N connections. A dirty bit only means "changed this tick"; in the replicate phase it is folded into a per-field change version, and each connection keeps a "last version I sent / acknowledged" per actor.
  - When an actor **newly enters** a connection's area of interest (channel open), the full initial state is written regardless of dirty state.
  - UDP is unreliable: delivery is tracked with the `FNetPacketNotify` port (256-packet window, ACK/NAK, keep-alive; `packet-notify.js` in Node). It is **mandatory**, otherwise the client drops packets. Field changes in a NAK'd packet are marked for resending for that connection; reliable bunches (RPCs, channel open/close) are resent in order.
  - Per-connection state belongs to the instance task (no locks); it is released when the connection closes.
- **RPCs:** client→server RPCs are decoded into types generated from the catalog and enter the input phase as commands; server→client RPCs are called as entity methods (`player.client_receive_loot(..)`), and serialization comes from generated code.
- **TCP:** same principle; the entity writes its own body (`player.write_self_state(&mut pkt)`), framing/cipher/sending is in the transport layer.

### 9.5 Interest management

A uniform grid per instance (cell size from config). Each connection's visibility set is computed from grid neighborhood; channel open/close for entering/leaving actors, and only visible actors are replicated. This is the main tool for bandwidth control at 3–5k CCU. The data structure is our own uniform grid from §6.4: hysteresis between enter/exit radius, per-player visible entity limit, distance-based priority. Node has no relevancy at all (§20), so the reference for channel open/close behavior is pcap, not Node.

## 10. Concurrency (K13 — approved)

- Each Instance runs in its own async task with a fixed tick (actor-per-instance). The tick rate comes from catalog/config. The net update rate the client expects is verified in Phase 0 from the docs and official server captures (K33).
- **Numeric targets (B):**
  - **Tick rate:** 20 Hz (50 ms) until verified.
  - **Phase 8 acceptance** (500 players per instance, 5,000 connections in total):
    - Tick duration p99 ≤ 50% of the period (≤ 25 ms at 20 Hz).
    - Server-added latency (from the packet's arrival until the effect is sent to the client) p99 ≤ 2 ticks.
    - The tick budget overrun counter does not increase during the test.
- Inter-instance and world ↔ instance communication happens only via messages (channel); there is no shared mutable state.
- **The tick is CPU-bound and contains no `await`** (§9.3). Tick duration and budget overruns are measured from day one (§16). Heavy work that could exceed the tick budget (pathfinding batches later on, etc.) is moved to `spawn_blocking`, and the result comes back via message. If measurements show that network/HTTP tasks are affected by ticks, or ticks by them, we switch to two separate runtimes for "sim" and "io"; since the boundaries are already channels, this change is cheap.
- Static content is shared via a read-only `Arc`; reload is done by an atomic pointer swap (arc-swap). Each instance takes a content snapshot once at tick start and uses only that during the tick; it sees a reload at the start of the next tick. Long-lived `Arc<…Template>` references held in entities are re-resolved by id at that tick start; otherwise a reload never reaches living NPCs.
- Network I/O tasks decode packets and write them to the relevant instance's inbound queue; the I/O tasks also send the instance's outbound queue.
- **Backpressure (B, corrected after the final review):**
  - **Flood detection is not done at the queue.** A per-connection rate limit is applied in the I/O task (packets/s and bytes/s, token bucket). A violation record is logged for a connection that exceeds the limit; if it persists, the connection is dropped. This way innocent players are not kicked when the instance tick lags.
  - **If the inbound queue overflows** (tick lag, etc.) the connection is not dropped. Unreliable inputs such as movement are dropped and a metric is incremented; reliable commands wait in a limited extra buffer.
  - Thresholds come from config.
- **Outbound direction:** outbound queues are also bounded and the instance uses only `try_send`; the tick never waits for a slow client. On UDP, a packet that cannot be written to a full queue counts as lost and the NAK/resend path in §9.4 kicks in. On TCP a frame cannot be dropped (the stream would break); a connection whose queue fills up is treated as a slow consumer and dropped. Queue depths and dropped packet counts are metrics.
- DB writes are queued to the persistence layer; the tick never waits for the DB. Critical operations (item transfer, trade) are written as transactions and their result comes back to the instance via message (rules in §11.4).

## 11. Data layer (K10, K11, K17, K21)

### 11.1 Schemas

- **`content`**: static game content (item, item ext, set, skill/magic, NPC/monster, spawn, drop, upgrade rates, level/exp, quest definitions, zone, shop…). It contains two kinds of tables: those imported from the client and those owned by the server (drop/upgrade rates, spawns…); the distinction and the editing rules are in §11.1.1.
- **`game`**: dynamic data (account, character, inventory/item instance, quest progress, clan, friend, auction and its "My Orders" box `market_claim`, log tables; the client has no mail, `docs/phase-6/re-mail.md`).
- **`server_settings`** (not a separate schema but a table; it lives in the `game` migrations): key-value as in HDKO (`key`, `value`, `description`, `updated_at`). First key: `auto_register = true` (K21). Same model as `TB_SHARED_SETTINGS (Key, Value)` in the client.

### 11.1.1 Data from the client vs. server settings (B)

- **Tables imported from the client** (item, skill, quest… rows): their source is client data. They are not edited manually in production. A re-import **rewrites** these tables: in a single transaction per table, with the rows synchronized to the source (insert / update / delete what is no longer in the source). A row referenced from the `game` schema (e.g. an item template that a player holds an instance of) is not deleted if it is missing in the new build; the import stops and reports these rows. `game` → `content` references are never `ON DELETE CASCADE`, otherwise a re-import would delete player data. The imported build identity is written to the DB (§18.4).
- **Server-owned tables** (drop/upgrade rates, spawns, event settings, `server_settings`): **the single source of truth is the DB itself.** They are edited from the admin panel; the import tool **does not touch** these tables.
- If a value coming from the client needs to be changed on the server, separate **override tables** are used for this (e.g. `content.item_template_override`). During loading, the imported value is read first, and if an override exists it is written over it. This way a re-import does not wipe out the adjustments that were made.

### 11.2 Naming standard (K17)

- English snake_case tables/columns (`ITEMTABLE` → `content.item_template`, `MAGIC_TYPE4` → `content.skill_buff`…).
- Each table's original Rise/KO counterpart is kept in a **mapping file** (`docs/data/mapping/*.md` + the machine-readable mapping used by the import tool) and in column comments.
- Consistent suffixes: `*_id`, `*_at` (timestamptz), `is_*` (bool), a single unit rule for percentage values. Finalized in Phase 0 as `docs/data/naming-standard.md`.

### 11.3 Table design process (K11)

For each table, before import:
1. **Source analysis** — placed side by side (authoritativeness: `docs/brainstorm/authoritative-source-map.md`):
   - Rise client DB schema: `signature_scan/sqlite_master_game_db.sql` (88 tables, authoritative schema)
   - Live row data: `live_ram_*.jsonl` (authoritative), `pcache_*.jsonl` (partial)
   - **`TableRowBase`-derived structs in the SDK (123 of them, K26):** `PlayerInfoDb`, `MMOPlayerHelperDb`, `NpcTable`, `NpcTablePos`, `QuestDb`, `ITEMTABLE`, `ZoneInfo`, `DungeonsInfoDT`, `GateTeleportInfoDT`, `MountInfoServerDT`, `CareerLevelUP`… These are the shape of the rows the server sends to the client. In particular, dynamic data structs such as `PlayerInfoDb` are **the main input of the `game` schema**: the character table must cover these fields (zone/old_zone/room/event/team, punishment list, ranks, action points, awake level, gear score…). Nested structs (`PunishmentDetails`, `DateTime`, `SKILLSHOTCUT`…) are evaluated as separate tables or JSONB.
   - Type hints: numeric fields that are `FString` in the SDK (`Gold`, `experience`, `Loyalty`, `PvPGold`) are `bigint` in the DB; the conversion to string on the wire is done in the encoder.
   - **Pak DataTables:** `data/database/pak_mmo_datatables.jsonl`: 154 tables, 94,301 rows; for each `path` the last record is taken. **MonsterInfoDb:** `data/database/monster-info.jsonl`, 1104 rows; the key is the row key, `SSID` is not used. Details are in `authoritative-source-map.md` §9c. `docs/datatable-findings/` is now notes only.
   - **HDKO database — inspiration source only (K40):** `C:\ko\hdko\Server\DatabaseBackup\05.10.2026-clean.sql` (PostgreSQL custom dump, 237 tables, data included; restored into the `hdko_ref` DB). It is not a base source: it gives ideas for server-side structures that have no counterpart in Rise; its values are not accepted as correct.
   - How the base sources (Rise: structs, DataTables, SQLite, pcaps, enums) and the inspiration source (HDKO) are to be used, and the mapping of HDKO tables to groups: `docs/data/db-design-sources.md`.
2. **Design:** new name, columns, types, constraints, indexes, differences from KO, server-specific additions.
3. **Document:** `docs/data/tables/<table>.md` (sources, mapping, decisions).
4. **Migration + import mapping.**
5. **Validation:** a post-import report comparing row counts and sample rows.

### 11.3.1 Tables without row data

According to the Node peer, the following server-side tables **have only a schema, no row data**: `ZONE_BONUS`, `RATE_INFO_*` (drop/upgrade/exchange rates), `GATHERING_*`, `RANK_REWARDS`, `BONUS_*`, `CLASS_REDUCE`, `ItemList`, `SPESIFIC_TITLE_BONUS`. In Phase 0 only their schema is set up; in the relevant phase they are filled table by table via proposal + user approval, based on official server observations (K27, K33; §18.3).

Tables Phase 3 fills (each proposed table by table and approved, K27, K46): `content.npc_stat` rows of the Phase 3 monsters, drop chances and gold drops, and the new server-owned `content.mechanic_setting` (named constants of regeneration, combat windows, death, loot and AI cadence, each with a status and a source). The new `game.economy_log` (append-only audit of item and gold exchanges) is written by the item transactions of §11.4.

For NPCs/monsters:
- **Template and visual/AI data** come from `MonsterInfoDb`: name, nation, BP class, rank/title, AISetting.
- **Locations** come from `worldmap-pois.jsonl` (K28, Phase 0.9b).
- **Combat stats** (HP/MP/level/attack/defence/resist/exp/money/drop) are not in the client; they are in the server's NpcTable. These are observed from official server sessions (K33).

### 11.4 Access

- Repository traits (HDKO `I*Repository` model): `AccountRepo`, `CharacterRepo`, `ItemRepo`… Postgres implementation + an in-memory stub for tests.
- Static content is bulk-loaded at boot (`ro-content`) and reloaded via an admin command.
- **Anti-dupe:** item serials are random 63-bit numbers from a CSPRNG (K58); the primary key refuses a collision and the generator draws again, so a serial is never reused (HDKO `ItemSerialAllocator` is only the model for server-side generation); inventory/trade/bank operations are a single transaction; the same serial cannot exist in two places (DB constraint + in-memory registry). Since writes are decoupled from the tick (write-behind), the following rules are part of anti-dupe:
  - **Item transaction commit classes (Phase 3).** Items and gold change only through one item-transaction core, in one of three classes. *Consume*: a decrement-only change of the owner's own stack or gold with no counterpart (potion, arrow or scroll use; gate or repair cost); applied at once and written behind as a relative decrement that refuses to go below zero. Every used item is kept in memory instead (K173 (1), widened by K176: whatever an item use or a cast landing takes, arrows, potions, food, scrolls and self-revive items included): it queues no write of its own; an item transaction that touches the stack carries the pieces first, and the character saves write the rest as one relative decrement per stack (`docs/phase-3/anti-dupe.md` §7). The revive stones taken when a skill revive is accepted, the reset item, the gate cost and the repair cost stay queued Consumes. *Rearrange*: a change inside one character's containers (move, swap, split, merge, equip, unequip, sort, destroy); applied at once and written behind as conditional updates; a conflict disconnects the player, so that the next entry loads the character's items from the database, and is logged at `error` (K145). *Exchange*: anything that creates an item or gold, destroys an item for gold, or crosses an owner or the ground (shop buy and sell, loot and pick-up, drop to the ground, GM give); the involved serials, slots and gold are locked in memory, the transaction goes to persistence, and the change is applied only when the commit reply arrives (the next rule). A character with a pending Exchange cannot leave its instance until the reply (handover barrier).
  - **Lock first, apply after commit.** In an operation that requires a transaction (trade, bank, market and its "My Orders" box), the relevant items and money are locked in memory and the transaction is sent to persistence; the Effect is applied only when the "committed" message arrives. When the commit is refused (an error before the commit), the lock is released and nothing changes. When the outcome is unknown (an error at or after the commit, or a writer that ends without answering), the operation is never retried and the player is disconnected, so that the next entry loads the state the database holds (K145); a pending Exchange has no timeout. A locked item cannot be used, dropped, or enter a second operation.
  - **Per-character order is preserved.** Writes belonging to the same character are applied in the order they were queued. Periodic character saves (snapshots) can be coalesced (last state wins); transactions are never coalesced or skipped.
  - **Handover barrier.** When a character leaves an instance (teleport, channel change, logout, disconnect), its final save is queued; the target instance loads the character from the DB only after this save has been committed. The same character cannot be in memory in two instances at the same time (single active session, §8).
  - **Registry scope:** the in-memory serial registry is instance-scoped (no shared mutable state, §10); cross-instance uniqueness is ensured by the unique constraint in the DB and the handover barrier. The serial generator is persistent so that it does not produce the same value again after a restart.
  - **Queue and shutdown.** The persistence queue tolerates no loss: its depth and the DB latency are metrics (§16); if the DB is unreachable, writes are retried and new transactional operations are rejected. On shutdown (systemd `SIGTERM`, K30; on Windows also Ctrl+C, console close and system shutdown; one idempotent path, K94), new logins are stopped first, the instances push their final saves to the queue, and the process drains the queue until a configurable deadline (`persistence.drain_deadline_s`, K94). If the database is unreachable and the deadline passes, every character whose save was not committed is logged at `error` (character id and job kind, never values) and counted in a metric before the process exits; a healthy drain finishes before the deadline.

## 12. Script layer (K16, K214 (1), K225, K226 (2))

- mlua + **Luau**, one VM per instance, in the crate `ro-script`. Scope: quests and event flows; NPC dialogue only for NPCs of our own events.
- **Quests:** every accept and every turn-in runs the quest's Lua entry. A plain quest is one call, `quest.simple(key)`, which hands over to the data-driven Rust function; a quest that needs more has hooks (`can_accept`, `accepted`, `killed`, `can_turn_in`, `turned_in`). Kills are counted in Rust without entering Lua. Events work the same way (Phase 7).
- **No dialogue state for quests:** the client builds the quest dialogue itself, and no record carries a dialogue step. The KO/HDKO-style event id (a stateless handler that branches on an `EVENT` number, the state kept in the player record) stays the model for a dialogue of our own.
- **A script never changes state.** It reads copies and returns requests (`ScriptAnswer::Standard` with a list, or `Refuse`); Rust checks each again and carries it out in the transaction of the accept or the turn-in (R-ARCH-11).
- **No script lives in a VM.** The files are compiled and checked once; the bytecode is shared by all instances. Every call runs its file afresh, so nothing survives a call.
- Sandbox: our own list of allowed functions; no file, network, operating system, random, `pcall` or coroutines.
- **Limits count steps, not time** (a step is one Luau interrupt: call, return, loop turn), per call and per tick, so the same script stops at the same place on every machine. The clock is a wide backstop only. The interrupt cannot cut off a running Rust callback, so script API functions have bounded cost. Memory is limited per call and per VM. The numbers are settings (Phase 5 plan, Task 4).
- Hot reload: the admin command `reloadlua` checks the complete new set off the tick; every instance swaps it at a tick boundary. If one file fails, the old set stays and the error goes to the admin API.
- Quest data comes from the `content` schema (Rise `QUEST_MANAGER`, `QuestDb`, `data/quests/*`).

## 13. Anti-cheat (K18)

- **Server-authoritative from the start:** movement speed (position delta stamped with the server clock vs. the maximum speed from stats + tolerance; the timestamp sent by the client is not trusted), attack/skill range, cooldown, cast time, target validity (dead, same nation, safe zone), inventory and trade operations via transactions.
- **Navmesh:** `trait NavValidator { fn is_walkable(&self, pos) -> bool; fn line_of_sight(&self, a, b) -> bool; }`; for now an implementation that returns `true` for every coordinate; real navmesh in Phase 8.
- **Violation system:** each violation is a typed record (`ViolationKind`, severity, context); the threshold policy is in config (log / correct / kick / ban). Monitored from the admin API.
- Signals sent by the client's own cheat detection (`Server_SetMyMacAddressAndHardwareID`, macro captcha flow) are recorded; policy later.

## 14. Admin API (K20)

Skeleton in Phase 0: separate runtime/thread, loopback only; token + CIDR are mandatory for a non-loopback bind (HDKO rule). `GET /health /metrics /sessions /world/instances`, `WS /events`, `POST /cmd/<name>`. The command registry is shared with the in-game GM chat commands. GM commands are added with the relevant phases.

## 15. Test strategy

- **Golden (byte-exact) tests:** the pcap corpus used by Node (`C:\riseonlinepoc\tests\pcap-golden`, `data/*.jsonl`) is converted by `ro-pcap` into fixtures under `tests/golden/`, tagged with the build identity; the Rust encoder output is compared at the bit level. Lesson learned from the Node tests: protection against vacuous passes is mandatory (each test reports the number of samples it compared and is red if that is below the lower bound defined in the fixture), and there is no arbitrary tolerance. Captures containing live credentials (`captures/session-keys-*.md`) are not copied into fixtures.
- **Determinism:** for byte-exact comparisons and simulation tests, the clock, RNG, nonce and NetGUID allocation must be injectable; production code does not read them directly from a global source.
- **Unit tests:** bitstream, codec, cipher, stat/damage formulas (with the values from HDKO).
- **Simulation tests:** thanks to the two-phase tick, an instance is run deterministically with fake connections (Effect stream snapshot).
- **End-to-end:** manual acceptance with the real client (each phase's acceptance criteria); later, load testing with a bot client (Phase 8).
- **CI:** fmt, clippy (warning = error), tests (cargo-nextest), `ro-codegen --check` (is the committed generated code identical to the catalog), sqlx offline validation, cargo-deny (including the zlib-ng ban, §6.4).

## 16. Observability

Structured logs (with instance/session/player fields), metrics (tick interval and tick duration p50/p99/max, tick budget overrun counter, players per instance, inbound/outbound bandwidth, queue depths and dropped packet counts, persistence queue depth, DB latency), profiling support. The crates are in §6.4 (tracing, metrics + Prometheus exporter, Tracy). Per K32, local for now: rotating JSON log files and `/metrics` in the admin API; a centralized system in Phase 8.

---

## 17. Phases (K19)

### Phase 0 — Foundation ("have everything in hand before we start", K5)

**Status: completed and accepted by the user on 2026-12-08 (K92).** Acceptance report: `docs/phase-0/acceptance-report.md`. The catalog criterion (all Phase 1 records `verified`) is accepted with the gap list by K86; the remaining Phase 1 blockers are the first tasks of Phase 1.

| # | Work | Output |
|---|---|---|
| 0.1 | Finalize the source inventory (with the Node peer's answers) | `docs/brainstorm/source-inventory.md` up to date, the authoritative source defined for each area |
| 0.2 | Collect and group enums / opcodes / sub-opcodes / RPCs / replication fields | `catalog/` complete; coverage report |
| 0.3 | Table analysis (Rise 88 tables + ~130 DataTables + KO schema) and redesign | `docs/data/tables/*.md`, naming standard, mapping |
| 0.4 | DB schema and migrations | `migrations/content/`, `migrations/game/` (`server_settings` table inside `game`) |
| 0.5 | Import tools | `ro-import`; import + validation report (row count parity) |
| 0.6 | Workspace skeleton | crates, config, logging, error types, CI |
| 0.7 | Codegen + bitstream | `ro-codegen`, `ro-bitstream`, `ro-protocol` compile |
| 0.8 | Admin API skeleton | health/metrics/sessions + command registry |
| 0.9 | Golden test infrastructure | `ro-pcap` + tests running on at least the NMT handshake corpus |
| 0.9b | NPC/mob/boss/gate locations | `worldmap-pois.jsonl` (verified against the live client) is imported into the `content` POI/spawn tables (K28). Mob locations are cross-checked against the Lunaskar and DeathValley pcaps. Since stats are not in the client, these columns stay empty and are added to the observation work list (K33) |
| 0.9c | Verify protocol facts | From the Node port, the TCP 0x04 zlib parameters: level, windowBits, memLevel, strategy, dictionary, and whether the stream persists across packets. If it persists, that means about 1.3 GB of memory at 5k connections. Also: where and in which direction lz4 is used; whether the JWT bytes matter; whether the client sends the raw password or a derived value. The results are marked `verified` in the catalog |
| 0.9d | Socket.IO spike | Try socketioxide against the real client with the chat/clan/auction handshake; if it fails, switch to Plan B (hand-written EIO4) |
| 0.10 | Gap list | Unknowns / things bypassed with hacks in Node, under `docs/` |
| 0.11 | Build versioning (K36, §18.4) | `client_build` identity, `catalog/builds/<build>/` layer, `data/builds/<build>/` snapshot format, build compatibility check at boot. The build diff tool can be deferred to Phase 8 |

**Scope ("everything" per K5):**
- **Catalog:** covers the entire known protocol: 2677 enums, 44 TCP opcodes, 143 layouts and 1519 fields, 359 c2s RPCs, 443 channels and the class field tables. Cataloging does not mean implementing; the 328 stub RPCs are in the catalog, and their implementations are done in the relevant phase.
- **Tables:** every table that has row data in its source (authoritative source `live_ram_*.jsonl` / `pcache`) is designed and imported. For tables without row data, only the schema is set up (K27).
- **Pak DataTables (154 tables):** are classified. Tables used by the server (affecting gameplay) are designed and imported, and row parity is required. Tables used only by the client (VFX, material, camera, UI) are listed, not imported. The classification is submitted for user approval (Phase 0 plan Task 14g). `datatable-findings` and `gamedata.sqlite` are notes only.
- **Review (B):** table designs are presented to the user **in domain groups**: item, skill/magic, character/level, quest, economy, world/NPC, pak DataTables. Once each group is approved, its migration is written.

**Acceptance criteria** (each shown by a command output or a recorded approval):
- **Import:** every table that has row data in its source is imported; in the `ro-import` validation report, the per-table row count equals the source (difference 0). Tables without row data (K27) are listed as "schema only" in the report and are excluded from parity.
- **Table design:** user approval is recorded for each domain group (item, skill/magic, character/level, quest, economy, world/NPC, pak DataTables); each table has its `docs/data/tables/` document and mapping.
- **Catalog:** all opcodes/RPCs/replicated classes marked "required for Phase 1" in the coverage report are `verified`; every question in 0.9c is answered by a `verified` record in the catalog.
- **Codegen:** `ro-codegen --check` is clean; the workspace compiles; CI (§15) is green.
- **Golden:** the NMT handshake corpus passes byte-exact (number of compared samples above the lower bound); `ro-zlib` is byte-exact on 432/432 samples.
- **Socket.IO spike (0.9d):** the outcome is written down: continue with socketioxide or Plan B.
- **Build (0.11):** config, catalog and imported content show the same `client_build`; on mismatch the server does not start.
- **Gap list** reviewed with the user (approval recorded).

### Phase 1 — Entering the game (K8)

**Status: completed and accepted by the user on 2026-12-10 (K118).** Acceptance report: `docs/phase-1/acceptance-report.md`; open items carried in `docs/phase-1/gap-list.md`.

- Login HTTP (`/check`, `/pre-login`, `/login`, `/servers`, `/characters`, `/select-character`…), token/secret algorithms, `auto_register`.
- Character create (rules + initial values from `content`), character select.
- Dorion seed (K35): static level actors that prevent the kick (including `NPC_C`; their positions come from the level, not on the wire) + NPC/merchant records sourced from `worldmap-pois`. Real NPC spawning and AI in Phase 3.
- Zone TCP: handshake, cipher, the opcodes required in Phase 1.
- Zone UDP: NMT handshake → Welcome → actor channels → replication of the player pawn + Dorion level actors.
- Side services as minimal stubs (K22).
- Character state is written to Postgres.

**Acceptance criteria:**
- With the real client: new username → automatic account → create character → select → spawn in Dorion. With `auto_register = false`, an unknown username is rejected.
- The client stays in game uninterrupted for at least 10 minutes: no kick/disconnect record for this session in the server log. The character moves; Phase 1 has a basic speed check (movement that exceeds the speed limit is rejected and a violation record is logged), full movement validation is in Phase 2.
- The client connects to the side service ports (chat/auction/clan/luckydraw) without errors (K22).
- The golden tests for this flow are green (login burst, NMT handshake, opening of the pawn and the Dorion level actors).
- Persistence: after logout/login **and** after a server restart, the character's zone, position and appearance come back the same from the DB.
- Anti-goal check: no packets/blobs copied from pcaps in production code; constants only in `catalog/udp/constants.toml`, with provenance.

### Phase 2 — World

**Status: completed and accepted by the user on 2026-12-11 (K137).** Acceptance report: `docs/phase-2/acceptance-report.md`; open items carried in `docs/phase-1/gap-list.md` (approved K135).

**Plan:** `docs/superpowers/plans/2026-12-10-phase-2-world.md`. Planning answers: K113.

**Scope:**
- Movement validation.
- Interest management (§9.5).
- Two or more real players seeing each other.
- Channels (§8).
- Chat: Socket.IO general and whisper.
- Zone change by gate, town return and GM/admin teleport, in Dorion, Lunaskar, Protean and Death Valley.
- Skill-bar persistence.

**How it is proven:**
- **Multi-player checks (K113 Q10):** two real clients on two PCs. There is no bot client.
- **No load test (K113 Q13):** load testing stays in Phase 8.

**Acceptance criteria** (the plan's table "Spec §17 Phase 2 acceptance → tasks" maps each criterion to the tasks that build and prove it):
1. **Seeing each other:** two real clients on two PCs in Dorion ch1 see each other appear, with name, nation, appearance and equipment visual. They see each other move and turn, and blink on arrival until it ends. Each disappears on logout, on disconnect and on leaving the interest radius, and reappears on coming back.
2. **Chat:**
   - General and whisper carry the right sender name and nation.
   - A whisper to an offline name is handled, and `pmBlock` is honoured.
   - Party and clan lines are logged only.
   - Socket.IO reconnects after a server restart and after a zone change without `invalid URI`.
3. **Zone change by gate:** Dorion ↔ Lunaskar, Protean and Death Valley as the gate chain allows, plus town return and GM/admin teleport.
   - Each lands within the point's RandomRadius, and the other client sees the departure or arrival.
   - Level range and click distance are enforced.
   - The cost is computed and logged (not deducted until Phase 3, K113 Q7 as amended by K129).
   - The state persists across relogin and restart.
4. **Channels:** Dorion ch1 → ch2 → ch1.
   - Different channels do not see each other.
   - 0x35 and the zone name show the channel.
   - The wire zone number is *M + n − 1*.
   - Fill-first works with a small configured capacity.
5. **Movement validation:**
   - A too-fast move is refused and corrected (snap back), and nobody is kicked (K113 Q8).
   - There are no false refusals in 30 minutes of normal play (walk, run, teleports, zone changes).
   - The anchor is re-seeded at every server-side position set.
   - 0x24 is sent whenever the run cap changes.
6. **Interest:**
   - Actors outside the radius are not opened (visible-count metric).
   - The login burst no longer opens every level actor.
   - The packet-notify window never overflows.
7. **Skill bar:** skill-bar edits survive logout and restart.
8. **Tests:** every Phase 2 message has golden tests (where a capture exists), round-trip tests and malformed-input tests, with vacuum guards.
9. **K112 gate:** every `phase = 2` record is implemented and tested, and no record is without a phase.
10. **Anti-goal:** the replay guard is green, and the guessed values are listed and approved (R-PROTO-10).

### Phase 3 — Combat

**Plan:** `docs/superpowers/plans/2026-12-11-phase-3-combat.md`. Scope decision: K129; planning answers: K132.

**Scope:** inventory, equipment, NPC shop, spawned NPCs and monsters, AI, skills and magic, combat, death and revive, experience and levels, drop and loot, HP/MP regeneration with sitting. Player-versus-player damage, kills, death and revive in zones whose rules allow it (with class reduction and loyalty on a kill) belong here; the anger gauge, rankings and wars are Phase 7. Trade, bank, upgrade, set bonuses, runes, the mount summon, the appearance RPCs, the 0x83 helper and premium stay in Phase 4. Death Valley towers and time bosses are event actors and arrive with the events in Phase 7. Formulas and values come from official observation (§18.3), which never injects into the official client.

**Acceptance criteria:**
1. **NPC shop:** potions and arrows are bought and an item is sold back at the observed prices; gold is real and persisted; the test shop (1000) is open and its items are unsellable (K55, K59); a far shop answers with the distance error.
2. **Inventory:** moves, stacks, split and merge, destroy, consumables from the bag and the skill bar, and bags work; the 0x12 weight is pushed on every change; the state survives logout and restart.
3. **Equipment:** equip and unequip follow the item-table rules (K103); stat effects reach 0x13/0x02 and combat; the visual 0x29/0x02 reaches observers; durability and repair work if observed.
4. **Monsters:** spawned from the spawn tables in the served zones, they appear and disappear in the official dynamic-actor form, move, aggro, chase, leash, attack, die and respawn after their time.
5. **Combat and magic:** basic attacks and magic types 1-9 and 18 (mounts and pets in Phase 4) with range, cooldown, cast time, cost and target validation; buffs and debuffs with their speed effects and no false movement refusals; spawn protection (K111).
6. **Death and progression:** players and monsters die and revive; experience and levels recompute maximum HP/MP; regeneration is faster while sitting; town return is refused with reasons 2/3 after recent damage; a channel change is refused in combat (K121 U-8).
7. **Drop:** drop groups, gold drop, loot ownership and pick-up into the inventory work.
8. **Parity (§18.3):** damage and experience match the recorded official samples one to one (deterministic parts exact, the random spread by the approved rule); drop is compared statistically with the sample size and threshold approved before collection.
9. **Anti-dupe (§11.4):** proven for inventory moves, shop buy and sell, drop and pick-up, including a refused commit and a handover with a pending transaction.
10. **Tests and K112 gate:** every Phase 3 message has golden tests (where a capture exists), round-trip and malformed-input tests with vacuum guards; every `phase = 3` record is implemented and tested, and no record is without a phase.
11. **Guessed values:** listed and approved (R-PROTO-10); the replay guard is green.
12. **Real client:** the roadmap exit list works on the real client: shop, equip in combat, kill monsters with skills, pick up items and gold, sell back.

### Phase 2–8 (summary; each is detailed in its own design/plan round)

| Phase | Scope |
|---|---|
| 2 — World | Movement validation, interest management, multiplayer, channels (K34), chat (Socket.IO chat service; clan/auction in Phase 6), zone change/teleport |
| 3 — Combat | Inventory, equipment, NPC shop (K129), NPC/monster spawn + AI, attack/magic (HDKO MagicEngine as reference), player-versus-player damage and death in zones whose rules allow it, death/revive, exp/level, drop and loot, HP/MP regeneration with sitting |
| 4 — Item | Trade, bank, upgrade (`RATE_INFO_UPGRADE`), set bonuses, runes, the mount summon, the appearance RPCs, the 0x83 helper, premium |
| 5 — Quest | Lua quests + NPC dialogue |
| 6 — Social | Party, clan, friends, auction/market |
| 7 — Event | EventModules, scheduler, dungeon/PvP instances |
| 8 — Hardening | Navmesh generation, load test (3–5k CCU, bot client), profiling and optimization, centralized logs/metrics (K32), build diff tool (K36) |

Each of Phases 3–7 starts with an observation step and is accepted with parity tests (§18.3).

---

## 18. Risks and cross-cutting requirements

### 18.1 Risk table

| Risk | Impact | Mitigation |
|---|---|---|
| Bit drift when porting replication to Rust | Client kick (`ObjectReplicatorReceivedBunchFail` etc.) | Golden tests from the same pcap corpus as Node; the source of every field in the catalog |
| Size of the table redesign (88 + ~130 tables) | Phase 0 runs long | Tables are approved in domain groups; the groups Phase 1 needs come first. Scope is not reduced (K5) |
| Unknowingly carrying over hidden hacks from Node | Fragile behavior | 0.10 gap list; anti-goal: no replay blobs |
| Lua slowing down the tick | Latency | Per-call time limit (Luau interrupt), Effect-based API, profiling |
| Timer resolution in the Windows dev environment (15.6 ms) | Tick instability in dev; dev measurements do not represent production | `timeBeginPeriod(1)` (§6.4); tick interval as a metric; real tick measurements are taken on Linux (K29) |
| Protocol change with a client update | Breakage | Versioned catalog + codegen (§18.4); build compatibility check |
| An instance tick exceeding its budget (crowded channel) | Latency for everyone in that instance; I/O on the same worker is delayed | Channel capacity (K34), AOI limits, tick metrics, sim/io runtime split if needed (§10) |
| socketioxide incompatibility with the real client | Side services do not connect | Phase 0.9d spike; Plan B hand-written EIO4 |

### 18.2 Working assumptions (B)

- **Official server traffic:** the official server can still be captured through the proxy (there are captures dated 2026-12-06 under `captures/`). The 0.9c and 0.9d verifications in Phase 0 can be done by taking new captures.
- **Real client:** only the user runs the client (the hosts redirection and the certificate are on their machine). Every verification that requires the real client is planned as a **batched checkpoint**: the builder prepares, the user runs, and the results are read from the logs.
- **Node peer:** remains available for questions during implementation as well.

### 18.3 One-to-one mechanics with official Rise (K33)

- **Column meaning is preserved:** in the table redesign, column names change, their meaning does not. A 1:1 mapping of each new column to the original Rise column is kept in the mapping file. Unit and scale conversions are documented.
- **An observation step in every gameplay phase** (Phase 3, 4, 5, 6, 7): before implementation, official server sessions are captured (proxy capture + live reading with UE5CEDumper if needed). Formulas and values are derived from these captures, not guessed. The `status: verified | observed | guessed` field is mandatory in catalog and content values. At phase acceptance, the values that remain `guessed` are listed and the user approves them.
- **Official observation never injects into the official client** (EAC is active): official evidence is the proxy capture plus what the user reads off the screen. Live memory reads run only against our own server's client.
- **Parity tests at phase acceptance:** for the same input (e.g. the same attacker and victim stats, the same skill), the values our server produces are compared with the recorded official values (damage, exp, drop distribution, upgrade rate). For deterministic values (damage, exp, stats) the match is exact, with no tolerance. Random outcomes such as drops and upgrades are compared statistically; the sample size and acceptance threshold are written down in the observation step, before the data is collected, and the user approves them.
- **Data not present in the client is observed from the official server:** NPC/mob stats, drop/upgrade rates and server-side tables (`RATE_INFO_*` etc.). The table-by-table approval flow in K27 is based on these observations; HDKO is only a fallback source for gaps that cannot be filled by observation.
- **Impact:** Phases 3–7 take longer. When the phases are planned, the observation step is estimated as a separate work item.

### 18.4 Client version tracking (K36)

- **Build identity:** each client version is identified by a `client_build` identity (e.g. `2026-12-04` or a version number/exe hash).
- **One binary = one build.** The target build is selected during codegen and embedded in the generated code; the committed generated code belongs to a single build, and `ro-codegen --check` runs against that build. `client_build` in config is not a selector but a **check**: at boot three identities are compared (config, the catalog build embedded in the binary, the content build imported into the DB); if any of them differs, the server does not start. Two client builds are never served at the same time.
- **Versioned catalog:** `catalog/` holds the records that do not vary by build. Varying values (export checksum, NetGUID bases, RepLayout handles, class field tables) are placed as a per-build layer under `catalog/builds/<build>/`; the build layer overrides the base layer per record. The `status` of a record in a build layer applies to that build: a record copied to a new build does not count as `verified` until it is re-verified with that build's pcap/dump. Golden fixtures are also tagged with the build identity (`tests/golden/`).
- **One binary = one client build (B, accepted):** on patch day, clients with the old build are rejected. Since the official server also forces the client to update on a patch, this behavior is consistent with parity.
- **Snapshots do not go into git (B):**
  - `data/builds/` is in `.gitignore`. Only a manifest per build is committed to the repo: file list + hashes, source tool versions, generation command. The snapshot can be regenerated from this manifest and the data pipeline.
  - Captures containing live credentials (`captures/session-keys-*`) never go into any snapshot or fixture.
- **Versioned content:** the data extraction tools (CUE4Parse, RAM scanners, pcap decoders) remain an **external data pipeline**, as in riseonlinepoc (B). They are rerun on every patch and write their output as a standard snapshot under `data/builds/<build>/`. `ro-import` reads this snapshot. The extraction tools do not need to be ported to Rust; the pipeline's commands and verification steps are documented.
- **Build diff tool:** reports the catalog and content differences between two builds (added/removed fields, changed handles). Where a patch will break the server is visible in advance.
- **Phase 0 work:** 0.11 (§17). The diff tool can be deferred until Phase 8, but the structure is set up from the start.

## 19. Left to the builder

- In-crate module organization, details of the error type hierarchy.
- Tuning values such as grid cell size and queue capacities (they go into config).
- The table order in Phase 0.3 (with the rule that Phase 1 needs come first).

## 20. Open issues

- [x] Technology stack research → §6.4
- [x] Operations decisions → K30 bare-metal/VM + systemd, K31 TLS in the application, K32 logs/metrics local for now
- [x] Node peer answers → `docs/brainstorm/authoritative-source-map.md`
- [x] Server tables without row data → K27 (in the relevant phase, table-by-table proposal + approval; the HDKO drop group logic is adopted)
- [x] NPC/monster/boss/gate locations → K28: `data/worldmap/worldmap-pois.jsonl` (49 maps, 1764 points). Verified 1764/1764 one-to-one against live client memory. See `authoritative-source-map.md` §9a.
- [x] Mechanical fidelity → K33, instance capacity → K34, Phase 1 NPCs → K35, client version → K36.
- [x] Production OS → K29 Linux
- [x] Mage/Priest L1 HP/MP unknown (creation is rejected in Node). **Decision K37 (user):** all classes (including Kurian) are **open from the start**, no restriction. L1 values are derived from `COEFFICIENT` (per-class hp/mp coefficient) + `LEVEL_UP` and marked as `guessed`. They are corrected once the official value is observed (K33).
- [x] Channel behavior (K34, B): the official behavior is recorded in Phase 2's observation step and followed (K33). Defaults before observation:
  - Placement is "fill first". **Settled by K113 Q2 / K119 (1):** fill-first unless the player picks a channel (§8).
  - The player can change channel via the client's channel change flow (`ServerChangeChannel`). **Settled by K113 Q2 and the Phase 2 RE (R-06):**
    - `ServerChangeChannel(ChannelNumber)` with the channel index, handled as an `EDoTeleportType` Channel teleport.
    - Each channel is its own instance with wire zone number *M + n − 1* and its own endpoint (§8).
    - The exact wire sequence is confirmed in plan Task 13.
  - Party and clan members are placed in the same channel if there is room. **Still a default:** not settled by K113. Party and clan arrive in Phase 6.
  - The capacity of indivisible war/siege instances comes from the event config and is not split into channels. **Still a default:** not settled by K113. Event instances arrive in Phase 7.
- [x] Assumptions added by the final review are accepted (B):
  - A new login drops the old session.
  - `Unit` is canonical; the replicated struct is its projection.
  - If the outbound queue overflows, the packet is dropped on UDP and the connection is dropped on TCP.
  - If the DB is unreachable, new operations that require a transaction are rejected.
- [ ] Inter-zone transition (TeleportHash) not verified live → Phase 2 risk, owned by plan Task 27 (zone change via gate: transfer flow, TeleportHash, LoginType 2).
- [ ] Actor relevancy does not exist in Node (pcap: 592 merchant / 50 pawn openings); it will be done for the first time in Rust with interest management → Phase 2 risk, owned by plan Task 13 (official relevancy distance) and Task 19 (open/close by interest). The radii come from the client classes' `NetCullDistanceSquared` (R-01).
- [ ] Spawned NPC relevancy (monsters opened and closed as dynamic actors) has no Node precedent → Phase 3 risk, owned by plan Tasks 17 and 20 (official dynamic-actor form from captures, relevancy through interest management).
- [ ] The damage formula may not be separable from a single observation character → Phase 3 risk, owned by plan Q6 and Task 34 (deterministic parts exact, approved rule for the random spread, unseparated terms stay `guessed` and registered).
- [x] Builder check → completed; findings incorporated into this document
