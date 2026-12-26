//! Every socket of the game that strangers can reach, from the game-server rows ([`Network`], K116):
//! one list for the firewall rules ([`crate::firewall`]) and for the check before the opening
//! ([`crate::maintenance`]), so neither can forget one. The admin API is not in it (R-SEC-2).

use std::io;
use std::net::SocketAddr;

use ro_game::zone::EndpointError;

use crate::network::Network;

/// The transport of a socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// TCP.
    Tcp,
    /// UDP.
    Udp,
}

impl Transport {
    /// The transport as written in messages and firewall rules.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

/// One socket the game opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicSocket {
    /// TCP or UDP.
    pub transport: Transport,
    /// The address it listens on.
    pub addr: SocketAddr,
    /// What it serves, for messages.
    pub service: String,
}

/// The sockets of `network`: the login API, the account web panel, the side services and both sockets of every zone endpoint.
///
/// # Errors
/// A zone endpoint whose TCP port does not exist (`validate_network` refuses such rows earlier).
pub fn public_sockets(network: &Network) -> Result<Vec<PublicSocket>, EndpointError> {
    let mut sockets = Vec::new();
    let mut tcp = |addr: SocketAddr, service: &str| {
        sockets.push(PublicSocket {
            transport: Transport::Tcp,
            addr,
            service: service.to_owned(),
        });
    };
    tcp(network.login_bind, "login API");
    if let Some(addr) = network.login_dev_bind {
        tcp(addr, "login API (dev)");
    }
    if let Some((addr, _)) = network.panel {
        tcp(addr, "account panel");
    }
    let social = &network.social;
    for (addrs, service) in [
        (&social.chat_auction, "chat and auction"),
        (&social.clan, "clan"),
        (&social.subevent, "subevent"),
        (&social.game_events, "game events"),
    ] {
        for addr in addrs {
            tcp(*addr, service);
        }
    }
    for endpoint in &network.zone_endpoints {
        let service = format!("zone endpoint {}", endpoint.endpoint.0);
        tcp(endpoint.tcp_bind_addr()?, &service);
    }
    for endpoint in &network.zone_endpoints {
        sockets.push(PublicSocket {
            transport: Transport::Udp,
            addr: endpoint.udp_bind_addr(),
            service: format!("zone endpoint {}", endpoint.endpoint.0),
        });
    }
    Ok(sockets)
}

/// Whether the server could open `socket` now. The TCP socket is bound and never listens, so nobody
/// can connect to it meanwhile.
///
/// # Errors
/// The operating system's error, for example a port another process holds.
pub fn check_free(socket: &PublicSocket) -> io::Result<()> {
    match socket.transport {
        Transport::Udp => std::net::UdpSocket::bind(socket.addr).map(drop),
        Transport::Tcp => {
            let tcp = if socket.addr.is_ipv4() {
                tokio::net::TcpSocket::new_v4()?
            } else {
                tokio::net::TcpSocket::new_v6()?
            };
            // As a listener is bound on Unix: connections of the server before that are still winding
            // down do not hold the port, a socket that listens does.
            #[cfg(unix)]
            tcp.set_reuseaddr(true)?;
            tcp.bind(socket.addr)
        }
    }
}
