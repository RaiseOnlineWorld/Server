//! The nftables rules of a production machine, written from the game-server rows (Phase 8 Task 7):
//! the ports live in the database (K116), so a rule set kept by hand would forget the next channel.
//! `ro-server firewall` prints it; `scripts/ops/firewall.sh` installs it and compares it before every
//! deployment.
//!
//! What it does:
//! - inbound is closed; open are loopback, answers to our own connections, the ICMP a network needs,
//!   SSH (own line, own limit) and the sockets of [`crate::public_sockets`]. PostgreSQL and the admin
//!   API are never open: they listen on loopback and stand in no list here;
//! - a source that opens connections or sends datagrams far beyond what the players behind one address do
//!   ([`PerSource`], from the server's own limits) is dropped before it costs the server a task. The server's own limits are
//!   the finer ones; an attack larger than the line is the hosting provider's part (K228 (6));
//! - game UDP leaves no entry in the kernel's connection table: datagrams with forged sources would
//!   fill it and shut out everybody.
//!
//! It replaces one table of its own (`inet rizeonline`) in one step and touches no other.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ipnet::IpNet;

use crate::public_sockets::{PublicSocket, Transport};

/// What the server's own limits let one address do. The firewall is made from the same settings, so it
/// never cuts off somebody the server would serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerSource {
    /// `limits.players_per_address`: the players one address may stand for (Phase 8 Task 3).
    pub players: u32,
    /// `zone_endpoint_limits.udp_inbound.packets_per_s`: the datagrams of one UDP link in a second
    /// (Phase 8 Task 4).
    pub datagrams_per_player: u32,
}

/// TCP connections one player opens while coming in: zone 2, chat and auction 4, clan 2 at most
/// (`docs/phase-8/client-rates.md`), and the login's. `guessed`.
const TCP_PER_PLAYER: u32 = 10;

/// New SSH connections one source may open in a minute. `guessed`.
const SSH_PER_MINUTE: u32 = 10;

/// Sources each limit remembers at once: a flood of forged ones cannot grow the table further. A
/// full table lets packets pass to the server's own limits.
const SOURCES: u32 = 65_536;

/// What the rows do not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallOptions {
    /// The port SSH listens on.
    pub ssh_port: u16,
    /// The networks SSH is open to; empty: everybody (keys only, docs/tools/deployment.md).
    pub ssh_from: Vec<IpNet>,
}

/// Why no rules could be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FirewallError {
    /// A row with port 0 has no port to open.
    #[error("{0} listens on a port the system chooses (0): a firewall cannot name it")]
    NoPort(String),
    /// No socket is reachable from outside.
    #[error("every listener is on loopback: these rows are a development setup")]
    NothingPublic,
    /// A game socket uses the SSH port.
    #[error("{0} uses the SSH port {1}")]
    SshPort(String, u16),
}

/// The ports strangers reach over `transport`, ascending. Loopback sockets are left out.
fn ports(sockets: &[PublicSocket], transport: Transport) -> Result<BTreeSet<u16>, FirewallError> {
    let mut ports = BTreeSet::new();
    for socket in sockets
        .iter()
        .filter(|s| s.transport == transport && !s.addr.ip().to_canonical().is_loopback())
    {
        if socket.addr.port() == 0 {
            return Err(FirewallError::NoPort(socket.service.clone()));
        }
        ports.insert(socket.addr.port());
    }
    Ok(ports)
}

/// `a, b, c`.
fn list<T: ToString>(items: impl IntoIterator<Item = T>) -> String {
    let items: Vec<String> = items.into_iter().map(|item| item.to_string()).collect();
    items.join(", ")
}

/// The SSH lines: one per address family that is allowed, or one for everybody.
fn ssh_rules(options: &FirewallOptions) -> String {
    let port = options.ssh_port;
    let mut rules = String::new();
    let mut allow = |from: &str| {
        for (family, set) in [("ip", "ssh4"), ("ip6", "ssh6")] {
            if from.is_empty() || from.starts_with(&format!("{family} ")) {
                let _ = writeln!(
                    rules,
                    "        {from}tcp dport {port} ct state new update @{set} {{ {family} saddr limit rate over {SSH_PER_MINUTE}/minute burst {SSH_PER_MINUTE} packets }} counter drop"
                );
            }
        }
        let _ = writeln!(rules, "        {from}tcp dport {port} ct state new accept");
    };
    if options.ssh_from.is_empty() {
        allow("");
        return rules;
    }
    let v4: Vec<&IpNet> = options
        .ssh_from
        .iter()
        .filter(|net| matches!(net, IpNet::V4(_)))
        .collect();
    let v6: Vec<&IpNet> = options
        .ssh_from
        .iter()
        .filter(|net| matches!(net, IpNet::V6(_)))
        .collect();
    if !v4.is_empty() {
        allow(&format!("ip saddr {{ {} }} ", list(v4)));
    }
    if !v6.is_empty() {
        allow(&format!("ip6 saddr {{ {} }} ", list(v6)));
    }
    rules
}

/// The rule file.
///
/// # Errors
/// [`FirewallError`]: rows no public machine runs with.
pub fn ruleset(
    sockets: &[PublicSocket],
    options: &FirewallOptions,
    per_source: PerSource,
) -> Result<String, FirewallError> {
    let tcp = ports(sockets, Transport::Tcp)?;
    let udp = ports(sockets, Transport::Udp)?;
    if tcp.is_empty() || udp.is_empty() {
        return Err(FirewallError::NothingPublic);
    }
    if let Some(socket) = sockets
        .iter()
        .find(|s| s.transport == Transport::Tcp && s.addr.port() == options.ssh_port)
    {
        return Err(FirewallError::SshPort(
            socket.service.clone(),
            options.ssh_port,
        ));
    }
    let tcp_burst = per_source.players.saturating_mul(TCP_PER_PLAYER);
    // Everybody behind the address comes back within 20 seconds after a restart.
    let tcp_rate = tcp_burst.div_ceil(20);
    let udp_rate = per_source
        .players
        .saturating_mul(per_source.datagrams_per_player);
    let set = |name: &str, family: &str| {
        format!(
            "    set {name} {{ type {family}; size {SOURCES}; flags dynamic,timeout; timeout 2m; }}\n"
        )
    };
    let sets: String = ["ssh", "tcp_new", "udp_rate"]
        .iter()
        .map(|name| set(&format!("{name}4"), "ipv4_addr") + &set(&format!("{name}6"), "ipv6_addr"))
        .collect();
    // An IPv6 customer holds a whole /64, so that is one source.
    const V6: &str = "ip6 saddr & ffff:ffff:ffff:ffff::";
    Ok(format!(
        "\
# Written by `ro-server firewall` from the game-server rows; do not edit (scripts/ops/firewall.sh).
table inet rizeonline
delete table inet rizeonline
table inet rizeonline {{
    set game_tcp {{ type inet_service; elements = {{ {tcp} }}; }}
    set game_udp {{ type inet_service; elements = {{ {udp} }}; }}
{sets}
    chain untracked_in {{
        type filter hook prerouting priority raw; policy accept;
        iif != \"lo\" udp dport @game_udp notrack
    }}
    chain untracked_out {{
        type filter hook output priority raw; policy accept;
        oif != \"lo\" udp sport @game_udp notrack
    }}
    chain input {{
        type filter hook input priority filter; policy drop;
        iif \"lo\" accept
        udp dport @game_udp update @udp_rate4 {{ ip saddr limit rate over {udp_rate}/second burst {udp_rate} packets }} counter drop
        udp dport @game_udp update @udp_rate6 {{ {V6} limit rate over {udp_rate}/second burst {udp_rate} packets }} counter drop
        udp dport @game_udp accept
        ct state established,related accept
        ct state invalid drop
        icmp type {{ echo-request, destination-unreachable, time-exceeded, parameter-problem }} limit rate 50/second accept
        icmpv6 type {{ nd-neighbor-solicit, nd-neighbor-advert, nd-router-advert }} accept
        icmpv6 type {{ echo-request, destination-unreachable, packet-too-big, time-exceeded, parameter-problem }} limit rate 50/second accept
{ssh}        tcp dport @game_tcp ct state new update @tcp_new4 {{ ip saddr limit rate over {tcp_rate}/second burst {tcp_burst} packets }} counter drop
        tcp dport @game_tcp ct state new update @tcp_new6 {{ {V6} limit rate over {tcp_rate}/second burst {tcp_burst} packets }} counter drop
        tcp dport @game_tcp ct state new accept
        counter drop
    }}
}}
",
        tcp = list(&tcp),
        udp = list(&udp),
        ssh = ssh_rules(options),
    ))
}
