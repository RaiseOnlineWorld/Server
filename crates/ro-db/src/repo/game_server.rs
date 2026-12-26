//! The server list and its network data (decision K116): `game.game_server` and its listeners and
//! zone endpoints (migration game 0012). Read once at boot; changed by the admin API (or SQL) and
//! applied at the next start. The rows hold no secret (R-SEC-1).
//!
//! This module stores and loads; the rules a row set must meet before a server can run on it
//! (required services, addresses a client can reach, unique ports, gapless channels) are checked by
//! the server wiring. A change goes through [`PgGameServerRepo::change`]: one transaction that locks
//! the server's row, reloads its rows, lets the caller decide (and check) the change on them and
//! writes only the changed columns, so two changes of one server never lose each other or pass a
//! check only their combination breaks.

use std::net::IpAddr;
use std::str::FromStr;

use sqlx::{Connection, PgConnection, PgPool};

use crate::DbError;

/// The `game_server_id` of the development row, and the config's default `server_id` (K91 (8),
/// guessed): one source for both.
pub const DEVELOPMENT_SERVER_ID: i32 = 1;

/// Reads the three tables of one server in one snapshot.
const BEGIN_SNAPSHOT: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";

/// `game.game_server.state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameServerState {
    /// Listed by `/servers`.
    Open,
    /// Not listed (maintenance); a process may still run it.
    Closed,
}

impl GameServerState {
    /// The stored text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }
}

impl FromStr for GameServerState {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text {
            "open" => Ok(Self::Open),
            "closed" => Ok(Self::Closed),
            _ => Err(()),
        }
    }
}

/// `game.game_server_listener.service`: which service a listener serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ListenerService {
    /// The login API over TLS.
    LoginTls,
    /// The login API's plain-HTTP development listener (loopback only, never in production).
    LoginDev,
    /// Chat and auction (one Socket.IO server told apart by the `Host` header), TLS.
    ChatAuction,
    /// The clan socket (and its HTTP API on the same router), TLS.
    Clan,
    /// The clan HTTP API port (catalog `socketio.clan_http.port`), TLS, served by the clan router.
    ClanHttp,
    /// The subevent (lucky draw) socket, TLS.
    Subevent,
    /// The game events socket, plain WebSocket (K94 P11).
    GameEvents,
    /// The account web panel (Phase 8 Task 12): HTTPS for ordinary browsers, plain only on loopback.
    AccountPanel,
}

impl ListenerService {
    /// Every service, in the order the wiring binds them.
    pub const ALL: [Self; 8] = [
        Self::LoginTls,
        Self::LoginDev,
        Self::ChatAuction,
        Self::Clan,
        Self::ClanHttp,
        Self::Subevent,
        Self::GameEvents,
        Self::AccountPanel,
    ];

    /// Whether the client speaks TLS to the service: plain HTTP to `login_dev`, plain WebSocket to
    /// `game_events` (K94 P11), TLS to every other service. The `tls` column must equal it; only the
    /// account panel's may be plain on a loopback address.
    pub const fn uses_tls(self) -> bool {
        !matches!(self, Self::LoginDev | Self::GameEvents)
    }

    /// The stored text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LoginTls => "login_tls",
            Self::LoginDev => "login_dev",
            Self::ChatAuction => "chat_auction",
            Self::Clan => "clan",
            Self::ClanHttp => "clan_http",
            Self::Subevent => "subevent",
            Self::GameEvents => "game_events",
            Self::AccountPanel => "account_panel",
        }
    }
}

impl FromStr for ListenerService {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        Self::ALL
            .into_iter()
            .find(|service| service.as_str() == text)
            .ok_or(())
    }
}

/// A row of `game.game_server`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameServerRow {
    /// `ServerListEntry.ID`, 1..=2147483647.
    pub id: i32,
    /// `ServerListEntry.Name`.
    pub name: String,
    /// The clan `get-server` reply's server name.
    pub shard_name: String,
    pub state: GameServerState,
    /// Order of the `/servers` entries (then the id).
    pub sort_order: i32,
    /// The LAN's public address: the `ip` claim of a pre-login ticket asked from inside the LAN
    /// (Task 42, guessed). `None`: the peer's own address.
    pub lan_public_ip: Option<IpAddr>,
    /// The server number whose crafting recipe list this server offers (K374, game 0561: 0 to 7, the
    /// numbers the client's crafting window has a list for). `None`: the server's own `id`.
    pub crafting_recipe_list: Option<i16>,
}

/// A row of `game.game_server_listener`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenerRow {
    /// The id the admin command names.
    pub id: i64,
    pub service: ListenerService,
    pub listen_ip: IpAddr,
    /// 0 lets the operating system choose.
    pub port: u16,
    /// `None`: the catalog host of the service (or the client's built-in login URL).
    pub advertised_host: Option<String>,
    pub tls: bool,
    pub enabled: bool,
    pub sort_order: i32,
}

/// A row of `game.game_server_endpoint_zone`: channel `channel` of zone `zone_id`, served by the
/// endpoint that holds it. The client's zone number of the channel is `zone_id + channel - 1`
/// (K113 Q2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointZone {
    /// The content zone (`content.zone_definition.zone_id`).
    pub zone_id: i32,
    /// The channel number, from 1.
    pub channel: u16,
}

/// A row of `game.game_server_zone_endpoint` with the channels it serves
/// (`game.game_server_endpoint_zone`, ordered by zone, then channel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneEndpointRow {
    pub endpoint_id: i32,
    pub listen_ip: IpAddr,
    /// The login API's `ZoneIP` (IPv4).
    pub advertised_ip: IpAddr,
    /// The ZonePort; the TCP port is `udp_port + tcp.port_offset`.
    pub udp_port: u16,
    pub max_connections: u32,
    pub enabled: bool,
    pub zones: Vec<EndpointZone>,
}

/// One server with all of its network rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameServerNetwork {
    pub server: GameServerRow,
    /// Ordered by service, sort order, port, id.
    pub listeners: Vec<ListenerRow>,
    /// Ordered by endpoint id.
    pub zone_endpoints: Vec<ZoneEndpointRow>,
}

/// A listener to insert (the id is generated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewListener {
    pub service: ListenerService,
    pub listen_ip: IpAddr,
    pub port: u16,
    pub advertised_host: Option<String>,
    pub tls: bool,
    pub enabled: bool,
    pub sort_order: i32,
}

/// A server with its rows, to insert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGameServer {
    pub server: GameServerRow,
    pub listeners: Vec<NewListener>,
    pub zone_endpoints: Vec<ZoneEndpointRow>,
}

/// A change of one server's rows, decided by the caller of [`PgGameServerRepo::change`] on the rows
/// it loaded under the server's lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameServerChange {
    /// The server's name.
    Name(String),
    /// The server's state.
    State(GameServerState),
    /// The server's LAN public address (`None` clears it).
    LanPublicIp(Option<IpAddr>),
    /// The listen address, port and advertised host of the listener with this id (its other
    /// columns are never written).
    Listener(ListenerRow),
    /// The listen address, advertised address and UDP port of the zone endpoint with this id (its
    /// other columns and channels are never written).
    ZoneEndpoint(ZoneEndpointRow),
}

/// The rows [`PgGameServerRepo::replace`] deleted before it wrote the new ones (all zero when the
/// server had no row), so the operator sees what a replace overwrote (G-Q-65).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplacedRows {
    /// `game.game_server` rows (0 or 1).
    pub servers: u64,
    /// `game.game_server_listener` rows.
    pub listeners: u64,
    /// `game.game_server_zone_endpoint` rows.
    pub zone_endpoints: u64,
    /// `game.game_server_endpoint_zone` rows (the channels).
    pub channels: u64,
}

/// What [`PgGameServerRepo::change`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeOutcome<E> {
    /// The server has no row; nothing written.
    NoServer,
    /// The caller refused the change; nothing written.
    Refused(E),
    /// The change is committed. `before` holds the rows as they were under the lock.
    Changed {
        before: GameServerNetwork,
        change: GameServerChange,
    },
}

struct RawServer {
    game_server_id: i32,
    name: String,
    shard_name: String,
    state: String,
    sort_order: i32,
    lan_public_ip: Option<String>,
    crafting_recipe_list: Option<i16>,
}

impl TryFrom<RawServer> for GameServerRow {
    type Error = DbError;

    fn try_from(raw: RawServer) -> Result<Self, DbError> {
        Ok(Self {
            id: raw.game_server_id,
            name: raw.name,
            shard_name: raw.shard_name,
            state: raw
                .state
                .parse()
                .map_err(|()| DbError::StoredValue("game_server.state"))?,
            sort_order: raw.sort_order,
            lan_public_ip: raw
                .lan_public_ip
                .as_deref()
                .map(|text| ip("game_server.lan_public_ip", text))
                .transpose()?,
            crafting_recipe_list: raw.crafting_recipe_list,
        })
    }
}

struct RawListener {
    listener_id: i64,
    service: String,
    listen_ip: String,
    port: i32,
    advertised_host: Option<String>,
    tls: bool,
    enabled: bool,
    sort_order: i32,
}

impl TryFrom<RawListener> for ListenerRow {
    type Error = DbError;

    fn try_from(raw: RawListener) -> Result<Self, DbError> {
        Ok(Self {
            id: raw.listener_id,
            service: raw
                .service
                .parse()
                .map_err(|()| DbError::StoredValue("game_server_listener.service"))?,
            listen_ip: ip("game_server_listener.listen_ip", &raw.listen_ip)?,
            port: u16::try_from(raw.port)
                .map_err(|_| DbError::StoredValue("game_server_listener.port"))?,
            advertised_host: raw.advertised_host,
            tls: raw.tls,
            enabled: raw.enabled,
            sort_order: raw.sort_order,
        })
    }
}

struct RawEndpoint {
    endpoint_id: i32,
    listen_ip: String,
    advertised_ip: String,
    udp_port: i32,
    max_connections: i32,
    enabled: bool,
    zone_ids: Vec<i32>,
    channels: Vec<i16>,
}

impl TryFrom<RawEndpoint> for ZoneEndpointRow {
    type Error = DbError;

    fn try_from(raw: RawEndpoint) -> Result<Self, DbError> {
        Ok(Self {
            endpoint_id: raw.endpoint_id,
            listen_ip: ip("game_server_zone_endpoint.listen_ip", &raw.listen_ip)?,
            advertised_ip: ip(
                "game_server_zone_endpoint.advertised_ip",
                &raw.advertised_ip,
            )?,
            udp_port: u16::try_from(raw.udp_port)
                .map_err(|_| DbError::StoredValue("game_server_zone_endpoint.udp_port"))?,
            max_connections: u32::try_from(raw.max_connections)
                .map_err(|_| DbError::StoredValue("game_server_zone_endpoint.max_connections"))?,
            enabled: raw.enabled,
            zones: raw
                .zone_ids
                .iter()
                .zip(&raw.channels)
                .map(|(&zone_id, &channel)| {
                    Ok(EndpointZone {
                        zone_id,
                        channel: u16::try_from(channel).map_err(|_| {
                            DbError::StoredValue("game_server_endpoint_zone.channel")
                        })?,
                    })
                })
                .collect::<Result<_, DbError>>()?,
        })
    }
}

/// An `inet` read with `host(...)`: the address without its mask.
fn ip(column: &'static str, text: &str) -> Result<IpAddr, DbError> {
    text.parse().map_err(|_| DbError::StoredValue(column))
}

/// A port or count as the `integer` of its column.
fn int(value: impl Into<i64>, column: &'static str) -> Result<i32, DbError> {
    i32::try_from(value.into()).map_err(|_| DbError::StoredValue(column))
}

/// The server list and its network rows in Postgres.
#[derive(Debug, Clone)]
pub struct PgGameServerRepo {
    pool: PgPool,
}

impl PgGameServerRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every server, ordered by sort order, then id.
    ///
    /// # Errors
    /// A failed query or a stored value outside its type.
    pub async fn servers(&self) -> Result<Vec<GameServerRow>, DbError> {
        let raws = sqlx::query_as!(
            RawServer,
            r#"SELECT game_server_id, name, shard_name, state, sort_order,
                      host(lan_public_ip) AS "lan_public_ip?", crafting_recipe_list
               FROM game.game_server
               ORDER BY sort_order, game_server_id"#
        )
        .fetch_all(&self.pool)
        .await?;
        raws.into_iter().map(GameServerRow::try_from).collect()
    }

    /// Server `id` with its listeners and zone endpoints, read in one snapshot; `None` without a
    /// row.
    ///
    /// # Errors
    /// A failed query or a stored value outside its type.
    pub async fn network(&self, id: i32) -> Result<Option<GameServerNetwork>, DbError> {
        let mut conn = self.pool.acquire().await?;
        let mut tx = conn.begin_with(BEGIN_SNAPSHOT).await?;
        let network = load_network(&mut tx, id).await?;
        tx.commit().await?;
        Ok(network)
    }

    /// Every server with its network rows, ordered like [`Self::servers`] (the admin view).
    ///
    /// # Errors
    /// A failed query or a stored value outside its type.
    pub async fn networks(&self) -> Result<Vec<GameServerNetwork>, DbError> {
        let mut conn = self.pool.acquire().await?;
        let mut tx = conn.begin_with(BEGIN_SNAPSHOT).await?;
        let ids = sqlx::query_scalar!(
            "SELECT game_server_id FROM game.game_server ORDER BY sort_order, game_server_id"
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut networks = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(network) = load_network(&mut tx, id).await? {
                networks.push(network);
            }
        }
        tx.commit().await?;
        Ok(networks)
    }

    /// Inserts `server` with all of its rows only when `game.game_server` has no row at all (the
    /// development seed). Never changes an existing row. `Ok(true)` when it inserted.
    ///
    /// # Errors
    /// A failed statement (a row the table checks refuse); nothing is inserted then.
    pub async fn insert_if_empty(&self, server: &NewGameServer) -> Result<bool, DbError> {
        let mut conn = self.pool.acquire().await?;
        let mut tx = conn.begin().await?;
        // runtime: lock statement (K81); two seeds at once must not both see an empty table
        sqlx::query("LOCK TABLE game.game_server IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await?;
        let exists =
            sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM game.game_server) AS "exists!""#)
                .fetch_one(&mut *tx)
                .await?;
        if exists {
            tx.rollback().await?;
            return Ok(false);
        }
        insert_server(&mut tx, server).await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Writes `server` with all of its rows, replacing every row of the same `game_server_id`
    /// (its listeners, zone endpoints and channels included) in one transaction under the
    /// server's row lock; other servers are not touched. For row files an operator (or a test
    /// setup on a scratch database) applies as a whole (`ro-import game-server-rows --replace`).
    ///
    /// Returns how many rows of each table it deleted.
    ///
    /// # Errors
    /// A failed statement (a row the table checks refuse); nothing is changed then.
    pub async fn replace(&self, server: &NewGameServer) -> Result<ReplacedRows, DbError> {
        let id = server.server.id;
        let mut conn = self.pool.acquire().await?;
        let mut tx = conn.begin().await?;
        sqlx::query_scalar!(
            "SELECT game_server_id FROM game.game_server WHERE game_server_id = $1 FOR UPDATE",
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        let channels = sqlx::query!(
            "DELETE FROM game.game_server_endpoint_zone WHERE game_server_id = $1",
            id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let zone_endpoints = sqlx::query!(
            "DELETE FROM game.game_server_zone_endpoint WHERE game_server_id = $1",
            id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let listeners = sqlx::query!(
            "DELETE FROM game.game_server_listener WHERE game_server_id = $1",
            id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        let servers = sqlx::query!("DELETE FROM game.game_server WHERE game_server_id = $1", id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        insert_server(&mut tx, server).await?;
        tx.commit().await?;
        Ok(ReplacedRows {
            servers,
            listeners,
            zone_endpoints,
            channels,
        })
    }

    /// The server a listener belongs to; `None` without such a listener.
    ///
    /// # Errors
    /// A failed query.
    pub async fn listener_server(&self, listener_id: i64) -> Result<Option<i32>, DbError> {
        let server = sqlx::query_scalar!(
            "SELECT game_server_id FROM game.game_server_listener WHERE listener_id = $1",
            listener_id
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(server)
    }

    /// Changes server `server_id` in one transaction: locks its `game.game_server` row
    /// (`FOR UPDATE`, so every change of one server waits for the one before), reloads its rows
    /// under the lock, passes them to `decide`, and writes the change `decide` returns, only the
    /// columns that differ from the locked rows. `decide` checks the change (the boot's rules)
    /// on these rows; its refusal writes nothing.
    ///
    /// # Errors
    /// A failed statement (nothing is written then), [`DbError::NoSuchRow`] when the change names
    /// a listener or zone endpoint the server does not have.
    pub async fn change<E, F>(&self, server_id: i32, decide: F) -> Result<ChangeOutcome<E>, DbError>
    where
        F: FnOnce(&GameServerNetwork) -> Result<GameServerChange, E> + Send,
        E: Send,
    {
        let mut conn = self.pool.acquire().await?;
        let mut tx = conn.begin().await?;
        let locked = sqlx::query_scalar!(
            "SELECT game_server_id FROM game.game_server WHERE game_server_id = $1 FOR UPDATE",
            server_id
        )
        .fetch_optional(&mut *tx)
        .await?;
        // Read committed: the load below sees every change committed before the lock was granted.
        let network = match locked {
            Some(_) => load_network(&mut tx, server_id).await?,
            None => None,
        };
        let Some(network) = network else {
            tx.rollback().await?;
            return Ok(ChangeOutcome::NoServer);
        };
        let change = match decide(&network) {
            Ok(change) => change,
            Err(refusal) => {
                tx.rollback().await?;
                return Ok(ChangeOutcome::Refused(refusal));
            }
        };
        write_change(&mut tx, &network, &change).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(ChangeOutcome::Changed {
            before: network,
            change,
        })
    }
}

/// Writes `change` against the locked rows `network`: only the columns that differ.
async fn write_change(
    conn: &mut PgConnection,
    network: &GameServerNetwork,
    change: &GameServerChange,
) -> Result<(), DbError> {
    let server_id = network.server.id;
    let done = match change {
        GameServerChange::Name(name) => {
            sqlx::query!(
                "UPDATE game.game_server SET name = $2, updated_at = now()
                 WHERE game_server_id = $1 AND name <> $2",
                server_id,
                name
            )
            .execute(&mut *conn)
            .await?;
            return Ok(());
        }
        GameServerChange::State(state) => {
            sqlx::query!(
                "UPDATE game.game_server SET state = $2, updated_at = now()
                 WHERE game_server_id = $1 AND state <> $2",
                server_id,
                state.as_str()
            )
            .execute(&mut *conn)
            .await?;
            return Ok(());
        }
        GameServerChange::LanPublicIp(lan_public_ip) => {
            sqlx::query!(
                "UPDATE game.game_server SET lan_public_ip = $2::text::inet, updated_at = now()
                 WHERE game_server_id = $1",
                server_id,
                lan_public_ip.map(|ip| ip.to_string())
            )
            .execute(&mut *conn)
            .await?;
            return Ok(());
        }
        GameServerChange::Listener(row) => {
            let old = network
                .listeners
                .iter()
                .find(|l| l.id == row.id)
                .ok_or(DbError::NoSuchRow("listener"))?;
            sqlx::query!(
                "UPDATE game.game_server_listener
                 SET listen_ip = CASE WHEN $3 THEN $4::text::inet ELSE listen_ip END,
                     port = CASE WHEN $5 THEN $6 ELSE port END,
                     advertised_host = CASE WHEN $7 THEN $8 ELSE advertised_host END,
                     updated_at = now()
                 WHERE listener_id = $1 AND game_server_id = $2",
                row.id,
                server_id,
                old.listen_ip != row.listen_ip,
                row.listen_ip.to_string(),
                old.port != row.port,
                i32::from(row.port),
                old.advertised_host != row.advertised_host,
                row.advertised_host.as_deref()
            )
            .execute(&mut *conn)
            .await?
        }
        GameServerChange::ZoneEndpoint(row) => {
            let old = network
                .zone_endpoints
                .iter()
                .find(|e| e.endpoint_id == row.endpoint_id)
                .ok_or(DbError::NoSuchRow("zone endpoint"))?;
            sqlx::query!(
                "UPDATE game.game_server_zone_endpoint
                 SET listen_ip = CASE WHEN $3 THEN $4::text::inet ELSE listen_ip END,
                     advertised_ip = CASE WHEN $5 THEN $6::text::inet ELSE advertised_ip END,
                     udp_port = CASE WHEN $7 THEN $8 ELSE udp_port END,
                     updated_at = now()
                 WHERE game_server_id = $1 AND endpoint_id = $2",
                server_id,
                row.endpoint_id,
                old.listen_ip != row.listen_ip,
                row.listen_ip.to_string(),
                old.advertised_ip != row.advertised_ip,
                row.advertised_ip.to_string(),
                old.udp_port != row.udp_port,
                i32::from(row.udp_port)
            )
            .execute(&mut *conn)
            .await?
        }
    };
    let what = match change {
        GameServerChange::ZoneEndpoint(_) => "zone endpoint",
        _ => "listener",
    };
    one_row(done.rows_affected(), what)
}

fn one_row(affected: u64, what: &'static str) -> Result<(), DbError> {
    if affected == 0 {
        Err(DbError::NoSuchRow(what))
    } else {
        Ok(())
    }
}

async fn load_network(
    conn: &mut PgConnection,
    id: i32,
) -> Result<Option<GameServerNetwork>, DbError> {
    let Some(raw) = sqlx::query_as!(
        RawServer,
        r#"SELECT game_server_id, name, shard_name, state, sort_order,
                  host(lan_public_ip) AS "lan_public_ip?", crafting_recipe_list
           FROM game.game_server WHERE game_server_id = $1"#,
        id
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let server = GameServerRow::try_from(raw)?;
    let listeners = sqlx::query_as!(
        RawListener,
        r#"SELECT listener_id, service, host(listen_ip) AS "listen_ip!", port, advertised_host,
                  tls, enabled, sort_order
           FROM game.game_server_listener
           WHERE game_server_id = $1
           ORDER BY service, sort_order, port, listener_id"#,
        id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(ListenerRow::try_from)
    .collect::<Result<Vec<_>, _>>()?;
    let zone_endpoints = sqlx::query_as!(
        RawEndpoint,
        r#"SELECT e.endpoint_id, host(e.listen_ip) AS "listen_ip!",
                  host(e.advertised_ip) AS "advertised_ip!", e.udp_port, e.max_connections,
                  e.enabled,
                  COALESCE(array_agg(z.zone_id ORDER BY z.zone_id, z.channel)
                           FILTER (WHERE z.zone_id IS NOT NULL), '{}') AS "zone_ids!",
                  COALESCE(array_agg(z.channel ORDER BY z.zone_id, z.channel)
                           FILTER (WHERE z.zone_id IS NOT NULL), '{}') AS "channels!"
           FROM game.game_server_zone_endpoint e
           LEFT JOIN game.game_server_endpoint_zone z
             ON z.game_server_id = e.game_server_id AND z.endpoint_id = e.endpoint_id
           WHERE e.game_server_id = $1
           GROUP BY e.game_server_id, e.endpoint_id
           ORDER BY e.endpoint_id"#,
        id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(ZoneEndpointRow::try_from)
    .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(GameServerNetwork {
        server,
        listeners,
        zone_endpoints,
    }))
}

async fn insert_server(conn: &mut PgConnection, new: &NewGameServer) -> Result<(), DbError> {
    let server = &new.server;
    sqlx::query!(
        "INSERT INTO game.game_server
             (game_server_id, name, shard_name, state, sort_order, lan_public_ip,
              crafting_recipe_list)
         VALUES ($1, $2, $3, $4, $5, $6::text::inet, $7)",
        server.id,
        server.name,
        server.shard_name,
        server.state.as_str(),
        server.sort_order,
        server.lan_public_ip.map(|ip| ip.to_string()),
        server.crafting_recipe_list
    )
    .execute(&mut *conn)
    .await?;
    for listener in &new.listeners {
        sqlx::query!(
            "INSERT INTO game.game_server_listener
                 (game_server_id, service, listen_ip, port, advertised_host, tls, enabled,
                  sort_order)
             VALUES ($1, $2, $3::text::inet, $4, $5, $6, $7, $8)",
            server.id,
            listener.service.as_str(),
            listener.listen_ip.to_string(),
            i32::from(listener.port),
            listener.advertised_host.as_deref(),
            listener.tls,
            listener.enabled,
            listener.sort_order
        )
        .execute(&mut *conn)
        .await?;
    }
    for endpoint in &new.zone_endpoints {
        sqlx::query!(
            "INSERT INTO game.game_server_zone_endpoint
                 (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port,
                  max_connections, enabled)
             VALUES ($1, $2, $3::text::inet, $4::text::inet, $5, $6, $7)",
            server.id,
            endpoint.endpoint_id,
            endpoint.listen_ip.to_string(),
            endpoint.advertised_ip.to_string(),
            i32::from(endpoint.udp_port),
            int(
                endpoint.max_connections,
                "game_server_zone_endpoint.max_connections"
            )?,
            endpoint.enabled
        )
        .execute(&mut *conn)
        .await?;
        for zone in &endpoint.zones {
            sqlx::query!(
                "INSERT INTO game.game_server_endpoint_zone
                     (game_server_id, endpoint_id, zone_id, channel)
                 VALUES ($1, $2, $3, $4)",
                server.id,
                endpoint.endpoint_id,
                zone.zone_id,
                i16::try_from(zone.channel)
                    .map_err(|_| DbError::StoredValue("game_server_endpoint_zone.channel"))?
            )
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}
