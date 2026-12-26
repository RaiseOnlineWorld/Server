//! The admin API of the game-server rows (decision K116). It is reached like every admin route
//! (R-SEC-2, `ro_admin::check_request`): from loopback, or, when the admin listener is bound
//! outside loopback, from an `admin.allowed_cidrs` address with the admin token.
//!
//! - `GET /game-servers`: every server with its listeners and zone endpoints, as stored;
//! - `POST /cmd/game-server-name` `[server_id, name]`;
//! - `POST /cmd/game-server-state` `[server_id, "open" | "closed"]`;
//! - `POST /cmd/game-server-lan-public-ip` `[server_id, ip | "-"]` (`-` clears it; the pre-login
//!   ticket's `ip` claim for a peer inside the LAN, Task 42);
//! - `POST /cmd/game-server-listener` `[listener_id, key=value...]` with the keys `listen_ip`,
//!   `port` and `advertised_host` (`advertised_host=-` clears it: the catalog host again);
//! - `POST /cmd/game-server-zone-endpoint` `[server_id, endpoint_id, key=value...]` with the keys
//!   `listen_ip`, `advertised_ip` and `udp_port` (the TCP port follows: `udp_port +
//!   tcp.port_offset`).
//!
//! Listener, zone endpoint and LAN public address changes are allowed for the server this process
//! runs only: they are
//! checked with the boot's rules in this process's mode, which another server's process may not
//! share (change another server's rows from its own process, or with SQL). Name and state are
//! allowed for every server (no mode rule depends on them).
//!
//! Every change is one database transaction ([`PgGameServerRepo::change`]): the server's row is
//! locked, its rows are reloaded under the lock, the change is applied to them and checked with
//! the boot's rules ([`validate_network`]), and only the changed columns are written. Two changes
//! of one server therefore neither lose each other nor pass a check only their combination breaks.
//! Nothing is rebound: every answer says the change applies at the next start. Every change is
//! logged under `admin:` with the row before and after (the audit line; the rows hold no secret,
//! R-SEC-1). A command that runs into the admin timeout is aborted: its transaction rolls back
//! unless the commit had already been sent, so "timed out" means "check `GET /game-servers`".

use std::net::IpAddr;
use std::sync::Arc;

use ro_admin::{AdminError, CommandFuture, CommandRegistry, View};
use ro_db::{
    ChangeOutcome, DbError, GameServerChange, GameServerNetwork, GameServerState, ListenerRow,
    PgGameServerRepo, PgPool, ZoneEndpointRow,
};
use serde_json::{Value, json};
use tokio::runtime::Handle;

use crate::admin_commands::{AuditLine, CommandFailure};
use crate::config::Mode;
use crate::logging::subsystem;
use crate::network::validate_network;

/// Renames a server.
pub const NAME_COMMAND: &str = "game-server-name";
/// Opens or closes a server (`/servers` lists the open ones).
pub const STATE_COMMAND: &str = "game-server-state";
/// Sets or clears a server's LAN public address.
pub const LAN_PUBLIC_IP_COMMAND: &str = "game-server-lan-public-ip";
/// Changes a listener's listen address, port or advertised host.
pub const LISTENER_COMMAND: &str = "game-server-listener";
/// Changes a zone endpoint's listen address, advertised address or UDP port.
pub const ZONE_ENDPOINT_COMMAND: &str = "game-server-zone-endpoint";
/// When a change takes effect (every answer carries it under `applies`).
pub const APPLIES: &str = "at the next start";
/// The `advertised_host` value that clears it.
pub const CLEAR: &str = "-";
/// Longest server name (the table's check).
const MAX_NAME_CHARS: usize = 64;

/// A listener change of `game-server-listener`: `None` keeps the stored value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListenerEdit {
    pub listen_ip: Option<IpAddr>,
    pub port: Option<u16>,
    /// `Some(None)` clears the advertised host.
    pub advertised_host: Option<Option<String>>,
}

/// A zone endpoint change of `game-server-zone-endpoint`: `None` keeps the stored value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZoneEndpointEdit {
    pub listen_ip: Option<IpAddr>,
    pub advertised_ip: Option<IpAddr>,
    pub udp_port: Option<u16>,
}

fn number<T: std::str::FromStr>(what: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{what} {text:?} is not a valid number"))
}

fn address(key: &str, text: &str) -> Result<IpAddr, String> {
    text.parse()
        .map_err(|_| format!("{key} {text:?} is not an IP address"))
}

/// Splits `key=value` arguments; each key once, only `keys`, at least one.
fn pairs<'a>(args: &'a [String], keys: &[&str]) -> Result<Vec<(&'a str, &'a str)>, String> {
    let mut found: Vec<(&str, &str)> = Vec::new();
    for arg in args {
        let Some((key, value)) = arg.split_once('=') else {
            return Err(format!(
                "{arg:?} is not key=value (keys: {})",
                keys.join(", ")
            ));
        };
        if !keys.contains(&key) {
            return Err(format!("unknown key {key:?} (keys: {})", keys.join(", ")));
        }
        if found.iter().any(|(k, _)| *k == key) {
            return Err(format!("key {key:?} is given twice"));
        }
        found.push((key, value));
    }
    if found.is_empty() {
        return Err(format!("nothing to change (keys: {})", keys.join(", ")));
    }
    Ok(found)
}

/// Parses the arguments of [`LISTENER_COMMAND`]: the listener id, then `key=value` pairs.
///
/// # Errors
/// A missing or malformed id, an unknown, repeated or malformed pair, or no pair.
pub fn parse_listener_args(args: &[String]) -> Result<(i64, ListenerEdit), String> {
    let usage = || {
        format!(
            "usage: {LISTENER_COMMAND} <listener_id> [listen_ip=<ip>] [port=<port>] [advertised_host=<host>|{CLEAR}]"
        )
    };
    let (id, rest) = args.split_first().ok_or_else(usage)?;
    let id = number("listener_id", id)?;
    let mut edit = ListenerEdit::default();
    for (key, value) in pairs(rest, &["listen_ip", "port", "advertised_host"])? {
        match key {
            "listen_ip" => edit.listen_ip = Some(address(key, value)?),
            "port" => edit.port = Some(number(key, value)?),
            _ => {
                edit.advertised_host = Some((value != CLEAR).then(|| value.to_owned()));
            }
        }
    }
    Ok((id, edit))
}

/// Parses the arguments of [`ZONE_ENDPOINT_COMMAND`]: server id, endpoint id, then `key=value`
/// pairs.
///
/// # Errors
/// Missing or malformed ids, an unknown, repeated or malformed pair, or no pair.
pub fn parse_zone_endpoint_args(args: &[String]) -> Result<(i32, i32, ZoneEndpointEdit), String> {
    let usage = || {
        format!(
            "usage: {ZONE_ENDPOINT_COMMAND} <server_id> <endpoint_id> [listen_ip=<ip>] [advertised_ip=<ip>] [udp_port=<port>]"
        )
    };
    let [server, endpoint, rest @ ..] = args else {
        return Err(usage());
    };
    let server = number("server_id", server)?;
    let endpoint = number("endpoint_id", endpoint)?;
    let mut edit = ZoneEndpointEdit::default();
    for (key, value) in pairs(rest, &["listen_ip", "advertised_ip", "udp_port"])? {
        match key {
            "listen_ip" => edit.listen_ip = Some(address(key, value)?),
            "advertised_ip" => edit.advertised_ip = Some(address(key, value)?),
            _ => edit.udp_port = Some(number(key, value)?),
        }
    }
    Ok((server, endpoint, edit))
}

/// Applies `edit` to `row`.
pub fn apply_listener_edit(row: &mut ListenerRow, edit: &ListenerEdit) {
    if let Some(ip) = edit.listen_ip {
        row.listen_ip = ip;
    }
    if let Some(port) = edit.port {
        row.port = port;
    }
    if let Some(host) = &edit.advertised_host {
        row.advertised_host.clone_from(host);
    }
}

/// Applies `edit` to `row`.
pub fn apply_zone_endpoint_edit(row: &mut ZoneEndpointRow, edit: &ZoneEndpointEdit) {
    if let Some(ip) = edit.listen_ip {
        row.listen_ip = ip;
    }
    if let Some(ip) = edit.advertised_ip {
        row.advertised_ip = ip;
    }
    if let Some(port) = edit.udp_port {
        row.udp_port = port;
    }
}

/// A listener as the admin API shows it.
pub fn listener_json(row: &ListenerRow) -> Value {
    json!({
        "listener_id": row.id,
        "service": row.service.as_str(),
        "listen_ip": row.listen_ip.to_string(),
        "port": row.port,
        "advertised_host": row.advertised_host,
        "tls": row.tls,
        "enabled": row.enabled,
        "sort_order": row.sort_order,
    })
}

/// A zone endpoint as the admin API shows it, with its derived TCP port.
pub fn zone_endpoint_json(row: &ZoneEndpointRow) -> Value {
    let tcp_port = i64::from(row.udp_port).checked_add(ro_protocol::facts::TCP_PORT_OFFSET);
    json!({
        "endpoint_id": row.endpoint_id,
        "listen_ip": row.listen_ip.to_string(),
        "advertised_ip": row.advertised_ip.to_string(),
        "udp_port": row.udp_port,
        "tcp_port": tcp_port,
        "max_connections": row.max_connections,
        "enabled": row.enabled,
        "channels": row
            .zones
            .iter()
            .map(|z| json!({ "zone_id": z.zone_id, "channel": z.channel }))
            .collect::<Vec<_>>(),
    })
}

/// A server with its rows as `GET /game-servers` shows it.
pub fn network_json(network: &GameServerNetwork) -> Value {
    let server = &network.server;
    json!({
        "game_server_id": server.id,
        "name": server.name,
        "shard_name": server.shard_name,
        "state": server.state.as_str(),
        "sort_order": server.sort_order,
        "lan_public_ip": server.lan_public_ip.map(|ip| ip.to_string()),
        "crafting_recipe_list": server.crafting_recipe_list,
        "listeners": network.listeners.iter().map(listener_json).collect::<Vec<_>>(),
        "zone_endpoints": network.zone_endpoints.iter().map(zone_endpoint_json).collect::<Vec<_>>(),
    })
}

/// A database error as a command answer (no secret: the URL is never part of it).
fn db_error(error: &DbError) -> String {
    error.to_string()
}

fn refused(text: String) -> CommandFailure {
    CommandFailure::Refused(text)
}

/// A database error of a change: a commit nobody confirmed is no refusal (re-review N-6).
fn change_error(error: &DbError) -> CommandFailure {
    if matches!(error, DbError::CommitUnknown(_)) {
        CommandFailure::NotConfirmed(format!(
            "not confirmed: the change may stand; read GET /game-servers before you repeat the command ({error})"
        ))
    } else {
        refused(db_error(error))
    }
}

/// The audit line of a change, with the values; the line of the call itself is [`audited`]'s.
fn audit(command: &str, server_id: i32, before: &Value, after: &Value) {
    tracing::info!(
        target: subsystem::ADMIN,
        command,
        game_server_id = server_id,
        before = %before,
        after = %after,
        "game server data changed; applies {APPLIES}"
    );
}

/// What the commands share: the repository, this process's server and mode.
#[derive(Debug, Clone)]
struct Admin {
    repo: PgGameServerRepo,
    own_server: i32,
    mode: Mode,
}

/// The answer of a committed change, `Err` for a refusal or a missing server.
fn committed(
    server_id: i32,
    outcome: ChangeOutcome<String>,
) -> Result<(GameServerNetwork, GameServerChange), String> {
    match outcome {
        ChangeOutcome::Changed { before, change } => Ok((before, change)),
        ChangeOutcome::Refused(why) => Err(why),
        ChangeOutcome::NoServer => Err(format!("no game server {server_id}")),
    }
}

/// Refuses a listener or zone endpoint change of another server than this process's.
fn own_server_only(admin: &Admin, server_id: i32) -> Result<(), String> {
    if server_id == admin.own_server {
        Ok(())
    } else {
        Err(format!(
            "game server {server_id} is not the one this process runs (server_id {}): its rows are checked with its own process's rules; change them there or with SQL",
            admin.own_server
        ))
    }
}

async fn change_name(admin: Admin, args: Vec<String>) -> Result<Value, CommandFailure> {
    let [id, name] = args.as_slice() else {
        return Err(refused(format!("usage: {NAME_COMMAND} <server_id> <name>")));
    };
    let id: i32 = number("server_id", id)?;
    let chars = name.chars().count();
    if !(1..=MAX_NAME_CHARS).contains(&chars) {
        return Err(refused(format!(
            "name has {chars} characters; 1 to {MAX_NAME_CHARS} are allowed"
        )));
    }
    let name = name.clone();
    let change = GameServerChange::Name(name.clone());
    let outcome = admin
        .repo
        .change(id, move |_| Ok::<_, String>(change))
        .await
        .map_err(|e| change_error(&e))?;
    let (before, _) = committed(id, outcome)?;
    audit(NAME_COMMAND, id, &json!(before.server.name), &json!(name));
    Ok(json!({ "game_server_id": id, "name": name, "applies": APPLIES }))
}

async fn change_state(admin: Admin, args: Vec<String>) -> Result<Value, CommandFailure> {
    let [id, state] = args.as_slice() else {
        return Err(refused(format!(
            "usage: {STATE_COMMAND} <server_id> open|closed"
        )));
    };
    let id: i32 = number("server_id", id)?;
    let state: GameServerState = state
        .parse()
        .map_err(|()| format!("state {state:?} is not \"open\" or \"closed\""))?;
    let outcome = admin
        .repo
        .change(id, move |_| Ok::<_, String>(GameServerChange::State(state)))
        .await
        .map_err(|e| change_error(&e))?;
    let (before, _) = committed(id, outcome)?;
    audit(
        STATE_COMMAND,
        id,
        &json!(before.server.state.as_str()),
        &json!(state.as_str()),
    );
    Ok(json!({ "game_server_id": id, "state": state.as_str(), "applies": APPLIES }))
}

async fn change_lan_public_ip(admin: Admin, args: Vec<String>) -> Result<Value, CommandFailure> {
    let [id, value] = args.as_slice() else {
        return Err(refused(format!(
            "usage: {LAN_PUBLIC_IP_COMMAND} <server_id> <ip>|{CLEAR}"
        )));
    };
    let id: i32 = number("server_id", id)?;
    own_server_only(&admin, id)?;
    let lan_public_ip = if value == CLEAR {
        None
    } else {
        Some(address("lan_public_ip", value)?)
    };
    let mode = admin.mode;
    let outcome = admin
        .repo
        .change(id, move |network| {
            let mut candidate = network.clone();
            candidate.server.lan_public_ip = lan_public_ip;
            validate_network(&candidate, mode).map_err(|e| e.to_string())?;
            Ok(GameServerChange::LanPublicIp(lan_public_ip))
        })
        .await
        .map_err(|e| change_error(&e))?;
    let (before, _) = committed(id, outcome)?;
    let shown = |ip: Option<std::net::IpAddr>| json!(ip.map(|ip| ip.to_string()));
    audit(
        LAN_PUBLIC_IP_COMMAND,
        id,
        &shown(before.server.lan_public_ip),
        &shown(lan_public_ip),
    );
    Ok(json!({
        "game_server_id": id,
        "lan_public_ip": shown(lan_public_ip),
        "applies": APPLIES,
    }))
}

async fn change_listener(admin: Admin, args: Vec<String>) -> Result<Value, CommandFailure> {
    let (id, edit) = parse_listener_args(&args)?;
    let server_id = admin
        .repo
        .listener_server(id)
        .await
        .map_err(|e| change_error(&e))?
        .ok_or_else(|| format!("no listener {id}"))?;
    own_server_only(&admin, server_id)?;
    let mode = admin.mode;
    let outcome = admin
        .repo
        .change(server_id, move |network| {
            let mut candidate = network.clone();
            let row = candidate
                .listeners
                .iter_mut()
                .find(|l| l.id == id)
                .ok_or_else(|| format!("no listener {id}"))?;
            apply_listener_edit(row, &edit);
            let row = row.clone();
            validate_network(&candidate, mode).map_err(|e| e.to_string())?;
            Ok(GameServerChange::Listener(row))
        })
        .await
        .map_err(|e| change_error(&e))?;
    let (before, change) = committed(server_id, outcome)?;
    let GameServerChange::Listener(after) = change else {
        return Err(refused(
            "the listener change came back as another change".to_owned(),
        ));
    };
    let old = before
        .listeners
        .iter()
        .find(|l| l.id == id)
        .map_or(Value::Null, listener_json);
    let after = listener_json(&after);
    audit(LISTENER_COMMAND, server_id, &old, &after);
    Ok(json!({
        "game_server_id": server_id,
        "listener": after,
        "applies": APPLIES,
    }))
}

async fn change_zone_endpoint(admin: Admin, args: Vec<String>) -> Result<Value, CommandFailure> {
    let (server_id, endpoint_id, edit) = parse_zone_endpoint_args(&args)?;
    own_server_only(&admin, server_id)?;
    let mode = admin.mode;
    let outcome = admin
        .repo
        .change(server_id, move |network| {
            let mut candidate = network.clone();
            let row = candidate
                .zone_endpoints
                .iter_mut()
                .find(|e| e.endpoint_id == endpoint_id)
                .ok_or_else(|| {
                    format!("game server {server_id} has no zone endpoint {endpoint_id}")
                })?;
            apply_zone_endpoint_edit(row, &edit);
            let row = row.clone();
            validate_network(&candidate, mode).map_err(|e| e.to_string())?;
            Ok(GameServerChange::ZoneEndpoint(row))
        })
        .await
        .map_err(|e| change_error(&e))?;
    let (before, change) = committed(server_id, outcome)?;
    let GameServerChange::ZoneEndpoint(after) = change else {
        return Err(refused(
            "the zone endpoint change came back as another change".to_owned(),
        ));
    };
    let old = before
        .zone_endpoints
        .iter()
        .find(|e| e.endpoint_id == endpoint_id)
        .map_or(Value::Null, zone_endpoint_json);
    let after = zone_endpoint_json(&after);
    audit(ZONE_ENDPOINT_COMMAND, server_id, &old, &after);
    Ok(json!({
        "game_server_id": server_id,
        "zone_endpoint": after,
        "applies": APPLIES,
    }))
}

/// Aborts the task it holds when dropped: a command the admin API gave up on (its timeout drops
/// the future) does not go on and write later.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `work` on the server's runtime and waits for it from the admin runtime: the database pool
/// belongs to the server's runtime, so its connections are opened and driven there, never by the
/// admin thread (which stops before the pool closes and must not delay the game, R-ARCH-1). When
/// the admin API drops the returned future (its command timeout), the task is aborted.
fn on_server_runtime<F>(runtime: &Handle, work: F) -> CommandFuture
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let mut task = AbortOnDrop(runtime.spawn(work));
    Box::pin(async move {
        (&mut task.0)
            .await
            .map_err(|e| format!("the game-server command did not finish: {e}"))?
    })
}

/// [`on_server_runtime`] for a change, with the audit line every admin command has: done, refused,
/// not confirmed, or cut off when the admin API gives the command up.
fn audited<F>(command: &'static str, args: &[String], runtime: &Handle, work: F) -> CommandFuture
where
    F: Future<Output = Result<Value, CommandFailure>> + Send + 'static,
{
    let audit = AuditLine::new(command, args);
    let mut task = AbortOnDrop(runtime.spawn(work));
    Box::pin(async move {
        let outcome = (&mut task.0).await.unwrap_or_else(|e| {
            Err(CommandFailure::NotConfirmed(format!(
                "the game-server command did not finish: {e}; read GET /game-servers before you repeat it"
            )))
        });
        audit.settle(outcome)
    })
}

/// Registers `GET /game-servers` and the four commands. `own_server` and `mode` are this
/// process's `server_id` and mode: listener and zone endpoint changes are allowed for that server
/// only and must pass the rules this process boots with. Must be called on the server's runtime
/// (the one that owns `pool`); the handlers run their database work there.
///
/// # Errors
/// A name or view that is already registered; [`AdminError::Runtime`] outside a tokio runtime.
pub fn register_game_server_admin(
    registry: &mut CommandRegistry,
    pool: &PgPool,
    own_server: i32,
    mode: Mode,
) -> Result<(), AdminError> {
    let runtime =
        Handle::try_current().map_err(|e| AdminError::Runtime(std::io::Error::other(e)))?;
    let admin = Admin {
        repo: PgGameServerRepo::new(pool.clone()),
        own_server,
        mode,
    };
    let (view, view_rt) = (admin.repo.clone(), runtime.clone());
    registry.register_view(
        View::GameServers,
        Arc::new(move |_| {
            let repo = view.clone();
            on_server_runtime(&view_rt, async move {
                let networks = repo.networks().await.map_err(|e| db_error(&e))?;
                Ok(Value::Array(networks.iter().map(network_json).collect()))
            })
        }),
    )?;
    let (names, names_rt) = (admin.clone(), runtime.clone());
    registry.register(
        NAME_COMMAND,
        Arc::new(move |args| {
            audited(
                NAME_COMMAND,
                &args.clone(),
                &names_rt,
                change_name(names.clone(), args),
            )
        }),
    )?;
    let (states, states_rt) = (admin.clone(), runtime.clone());
    registry.register(
        STATE_COMMAND,
        Arc::new(move |args| {
            audited(
                STATE_COMMAND,
                &args.clone(),
                &states_rt,
                change_state(states.clone(), args),
            )
        }),
    )?;
    let (lan, lan_rt) = (admin.clone(), runtime.clone());
    registry.register(
        LAN_PUBLIC_IP_COMMAND,
        Arc::new(move |args| {
            audited(
                LAN_PUBLIC_IP_COMMAND,
                &args.clone(),
                &lan_rt,
                change_lan_public_ip(lan.clone(), args),
            )
        }),
    )?;
    let (listeners, listeners_rt) = (admin.clone(), runtime.clone());
    registry.register(
        LISTENER_COMMAND,
        Arc::new(move |args| {
            audited(
                LISTENER_COMMAND,
                &args.clone(),
                &listeners_rt,
                change_listener(listeners.clone(), args),
            )
        }),
    )?;
    registry.register(
        ZONE_ENDPOINT_COMMAND,
        Arc::new(move |args| {
            audited(
                ZONE_ENDPOINT_COMMAND,
                &args.clone(),
                &runtime,
                change_zone_endpoint(admin.clone(), args),
            )
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_lines::Lines;

    /// The game-server commands get the audit line of every admin command (area review M-3, re-review
    /// N-6): the ids they name and how the call ended; of the values only their length.
    #[tokio::test]
    async fn every_end_of_a_game_server_command_is_in_the_audit_log() {
        let runtime = Handle::current();
        let args = ["7", "2", "listen_ip=203.0.113.5"].map(str::to_owned);
        let call = |work: futures::future::BoxFuture<'static, Result<Value, CommandFailure>>| {
            audited(ZONE_ENDPOINT_COMMAND, &args, &runtime, work)
        };
        let lines = Lines::default();
        let guard = lines.install();
        assert!(call(Box::pin(async { Ok(Value::Null) })).await.is_ok());
        let told = call(Box::pin(async { Err(refused("no such row".to_owned())) })).await;
        assert_eq!(told, Err("no such row".to_owned()));
        let broken = sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into());
        let unknown = change_error(&DbError::commit(broken));
        let told = call(Box::pin(async { Err(unknown) })).await.unwrap_err();
        assert!(told.contains("not confirmed"), "{told}");
        // The task is lost: its change may have been written.
        let told = call(Box::pin(async { panic!("lost") })).await.unwrap_err();
        assert!(told.contains("did not finish"), "{told}");
        let never = call(Box::pin(std::future::pending()));
        let cut = tokio::time::timeout(std::time::Duration::ZERO, never).await;
        assert!(cut.is_err(), "vacuum guard: cut off");
        drop(guard);
        let written = lines.with(ZONE_ENDPOINT_COMMAND);
        let ends = [
            "GM command done",
            "GM command refused",
            "GM command not confirmed",
            "GM command not confirmed",
            "GM command cut off",
        ];
        assert_eq!(written.len(), ends.len(), "{written:#?}");
        for (line, end) in written.iter().zip(ends) {
            assert!(line.contains(end), "{line}");
            assert!(line.contains("numbers=7 2 "), "{line}");
            assert!(!line.contains("203.0.113.5"), "{line}");
        }
    }

    #[test]
    fn a_statement_that_failed_is_a_refusal() {
        let broken = sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into());
        let failure = change_error(&DbError::from(broken));
        assert!(matches!(failure, CommandFailure::Refused(_)), "{failure:?}");
    }
}
