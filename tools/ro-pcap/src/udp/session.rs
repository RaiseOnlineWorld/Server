//! Finding the zone sessions of a capture.
//!
//! A session is the UDP flow between one client address and one zone server address, seen on
//! one capture interface, whose first datagram is the client's stateless handshake
//! `InitialPacket` (`catalog/udp/packet.toml`: `HandshakePacket` with packet type
//! `EHandshakePacketType::InitialPacket`). Flows that started before the capture did are not
//! sessions: their handshake and join are missing. The InitialPacket must carry the handshake
//! versions and the network version of this client build, so that a datagram of another protocol
//! (DNS, QUIC) never passes for one.
//!
//! Only sessions with the official servers count: the server address must be a public IPv4
//! address (the 2026-12-06 captures also hold a session with a local test server on
//! 127.0.0.1). A capture taken on several interfaces can hold the same session twice; a second
//! flow with the same server address and client port that also starts with the handshake is a
//! copy and is dropped.
//!
//! A capture on several interfaces can also hold one connection in pieces: when the client's
//! route changes during a session, its datagrams go on over another interface, from another
//! client address. [`find_whole_sessions`] joins those pieces for the walker; the fixture
//! converters keep the single flow of [`find_sessions`].

use super::capture::Datagram;
use super::walk::{Parsed, parse};
use ro_protocol::Dir;
use ro_protocol::enums::EHandshakePacketType;
use ro_protocol::packet::{
    HANDSHAKE_CURRENT_VERSION, HANDSHAKE_MIN_VERSION, NETWORK_FEATURES, NETWORK_VERSION,
};
use std::collections::{BTreeMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};

/// One datagram of a session.
#[derive(Debug, Clone)]
pub(crate) struct SessionPacket {
    pub(crate) frame: u64,
    pub(crate) dir: Dir,
    /// Nanoseconds since the session's first datagram.
    pub(crate) t_ns: u128,
    pub(crate) bytes: Vec<u8>,
    pub(crate) truncated: bool,
}

/// One zone session of a capture.
#[derive(Debug, Clone)]
pub(crate) struct Session {
    /// Capture file name (no directory).
    pub(crate) file: String,
    /// Capture time of the first datagram, nanoseconds since the Unix epoch.
    pub(crate) start_ns: u128,
    /// The zone server's address.
    pub(crate) server: SocketAddrV4,
    /// The client's UDP port.
    pub(crate) client_port: u16,
    pub(crate) packets: Vec<SessionPacket>,
}

impl Session {
    pub(crate) fn source_ref(&self, frame: u64) -> String {
        format!("{}#{frame}", self.file)
    }
}

fn is_public(a: Ipv4Addr) -> bool {
    !(a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_multicast()
        || a.is_broadcast()
        || a.is_unspecified()
        || a.octets()[0] == 0)
}

/// The restart flag of `payload` when it is this client build's handshake `InitialPacket`:
/// packet type, the handshake versions the client sends, and the build's network version and
/// features (`catalog/udp/packet.toml`), so that no other protocol's datagram passes by chance.
/// The flag is set when the client begins the handshake again for a connection it already has
/// (the answer to the server's `RestartHandshake`), and clear when it begins a new connection.
fn initial_packet(payload: &[u8]) -> Option<bool> {
    match parse(payload, Dir::C2S) {
        Ok(Parsed::Handshake { packet, .. })
            if packet.packet_type == EHandshakePacketType::InitialPacket
                && packet.min_version == HANDSHAKE_MIN_VERSION
                && packet.cur_version == HANDSHAKE_CURRENT_VERSION
                && packet.network_version == Some(NETWORK_VERSION)
                && packet.network_features == Some(NETWORK_FEATURES) =>
        {
            Some(packet.restart_handshake)
        }
        _ => None,
    }
}

/// The two ends of a flow, the lower address first.
type Endpoints = (SocketAddrV4, SocketAddrV4);

/// The datagrams between two addresses on one capture interface.
struct Flow {
    /// The client's address when the flow's first datagram is the client's `InitialPacket`.
    client: Option<SocketAddrV4>,
    /// Whether that `InitialPacket` begins a new connection (its restart flag is clear).
    new_connection: bool,
    /// Index of the flow's first datagram.
    first: usize,
    /// Indices of its datagrams, in capture order.
    members: Vec<usize>,
}

/// The flows of a capture, per capture interface and pair of addresses.
fn flows(datagrams: &[Datagram]) -> BTreeMap<(u32, Endpoints), Flow> {
    let mut flows: BTreeMap<(u32, Endpoints), Flow> = BTreeMap::new();
    for (i, d) in datagrams.iter().enumerate() {
        let ends = if d.src < d.dst {
            (d.src, d.dst)
        } else {
            (d.dst, d.src)
        };
        let flow = flows.entry((d.interface, ends)).or_insert_with(|| {
            let restart = (!d.truncated).then(|| initial_packet(&d.payload)).flatten();
            Flow {
                client: restart.map(|_| d.src),
                new_connection: restart == Some(false),
                first: i,
                members: Vec::new(),
            }
        });
        flow.members.push(i);
    }
    flows
}

/// The flows that are sessions, in capture order, a copy on a second interface left out: the
/// index of the first datagram, the client, the server and the datagrams; and the number of
/// copies.
type SessionFlow = (usize, SocketAddrV4, SocketAddrV4, Vec<usize>);

fn session_flows(flows: &BTreeMap<(u32, Endpoints), Flow>) -> (Vec<SessionFlow>, usize) {
    let mut candidates: Vec<SessionFlow> = flows
        .iter()
        .filter_map(|((_, (a, b)), flow)| {
            let client = flow.client?;
            let server = if *a == client { *b } else { *a };
            is_public(*server.ip()).then(|| (flow.first, client, server, flow.members.clone()))
        })
        .collect();
    candidates.sort_by_key(|c| c.0);
    let mut seen: Vec<(SocketAddrV4, u16)> = Vec::new();
    let mut duplicates = 0usize;
    candidates.retain(|(_, client, server, _)| {
        if seen.contains(&(*server, client.port())) {
            duplicates += 1;
            return false;
        }
        seen.push((*server, client.port()));
        true
    });
    (candidates, duplicates)
}

/// The session of the datagrams `members` between `server` and a client port.
fn session_of(
    file: &str,
    datagrams: &[Datagram],
    first: usize,
    server: SocketAddrV4,
    client_port: u16,
    members: impl Iterator<Item = usize>,
) -> Session {
    let start_ns = datagrams.get(first).map_or(0, |d| d.ts_ns);
    let packets = members
        .filter_map(|i| datagrams.get(i))
        .map(|d| SessionPacket {
            frame: d.frame,
            dir: if d.dst == server { Dir::C2S } else { Dir::S2C },
            t_ns: d.ts_ns.saturating_sub(start_ns),
            bytes: d.payload.clone(),
            truncated: d.truncated,
        })
        .collect();
    Session {
        file: file.to_owned(),
        start_ns,
        server,
        client_port,
        packets,
    }
}

/// The sessions of one capture and the number of duplicate flows dropped.
pub(crate) fn find_sessions(file: &str, datagrams: &[Datagram]) -> (Vec<Session>, usize) {
    let (found, duplicates) = session_flows(&flows(datagrams));
    let sessions = found
        .into_iter()
        .map(|(first, client, server, members)| {
            session_of(
                file,
                datagrams,
                first,
                server,
                client.port(),
                members.into_iter(),
            )
        })
        .collect();
    (sessions, duplicates)
}

/// The sessions of a capture, each with every datagram of its connection.
#[derive(Debug)]
pub(crate) struct WholeSessions {
    /// The sessions, in capture order.
    pub(crate) sessions: Vec<Session>,
    /// Per session, the datagrams that are not of the flow its handshake started on.
    pub(crate) joined: Vec<usize>,
    /// Datagrams left out because a second capture interface held the same bytes again.
    pub(crate) copies: usize,
    /// Flows left out because they begin a later login on a session's client port: a handshake
    /// without the restart flag that is not the session's own first datagram. They are another
    /// connection, and no session of this walk.
    pub(crate) later_logins: usize,
}

/// The sessions of [`find_sessions`], each with the datagrams of its connection that travelled
/// another way: a capture taken on several interfaces holds a connection in pieces when the
/// client's route changes during the session (the client then answers the server's
/// `RestartHandshake` from its new address and the connection goes on, Phase 3 Task 15a). Every
/// flow between the session's server and the client's port, on any interface and from any client
/// address, belongs to the session; the datagrams are taken in capture order, and one whose bytes
/// the session already holds in the same direction (the same datagram seen on a second interface)
/// is left out.
///
/// One kind of flow is not joined: a flow that begins with a handshake for a new connection (no
/// restart flag) which is not the session's own first datagram seen again. That is a later login
/// that reuses the client port, not a piece of this session; it is counted in `later_logins`.
/// A later login from the same address on the same interface is the same flow as the session
/// and cannot be told apart here (as in [`find_sessions`]).
pub(crate) fn find_whole_sessions(file: &str, datagrams: &[Datagram]) -> WholeSessions {
    let all = flows(datagrams);
    let (found, _) = session_flows(&all);
    let mut whole = WholeSessions {
        sessions: Vec::new(),
        joined: Vec::new(),
        copies: 0,
        later_logins: 0,
    };
    for (first, client, server, members) in found {
        let own = members.len();
        let own_first = datagrams.get(first).map(|d| d.payload.as_slice());
        let mut indices = members;
        for ((_, (a, b)), flow) in &all {
            let other = if *a == server {
                b
            } else if *b == server {
                a
            } else {
                continue;
            };
            if other.port() != client.port() || flow.first == first {
                continue;
            }
            let begins_with = datagrams.get(flow.first).map(|d| d.payload.as_slice());
            if flow.new_connection && begins_with != own_first {
                whole.later_logins = whole.later_logins.saturating_add(1);
                continue;
            }
            indices.extend(&flow.members);
        }
        indices.sort_unstable();
        let mut held: HashSet<(bool, &[u8])> = HashSet::new();
        let before = indices.len();
        indices.retain(|i| {
            datagrams
                .get(*i)
                .is_some_and(|d| held.insert((d.dst == server, d.payload.as_slice())))
        });
        whole.copies = whole
            .copies
            .saturating_add(before.saturating_sub(indices.len()));
        whole.joined.push(indices.len().saturating_sub(own));
        whole.sessions.push(session_of(
            file,
            datagrams,
            first,
            server,
            client.port(),
            indices.into_iter(),
        ));
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_net_ue::packet::write_handshake_datagram;
    use ro_protocol::packet::{HandshakePacket, StatelessHeader};

    /// The client's `InitialPacket` of this build.
    fn initial() -> Vec<u8> {
        initial_with(false, 0x5a)
    }

    /// An `InitialPacket` with the restart flag and the padding byte given.
    fn initial_with(restart_handshake: bool, padding: u8) -> Vec<u8> {
        let header = StatelessHeader {
            session_id: 0,
            client_id: 0,
            is_handshake: true,
        };
        let packet = HandshakePacket {
            restart_handshake,
            min_version: HANDSHAKE_MIN_VERSION,
            cur_version: HANDSHAKE_CURRENT_VERSION,
            packet_type: EHandshakePacketType::InitialPacket,
            sent_count: 0,
            network_version: Some(NETWORK_VERSION),
            network_features: Some(NETWORK_FEATURES),
            secret_id: Some(0),
            timestamp: Some(0.0),
            cookie: Some([0; 20]),
            orig_cookie: None,
            random_padding: vec![padding; 12],
        };
        write_handshake_datagram(&header, &packet).unwrap()
    }

    fn at(text: &str) -> SocketAddrV4 {
        text.parse().unwrap()
    }

    fn datagram(frame: u64, interface: u32, src: &str, dst: &str, payload: &[u8]) -> Datagram {
        Datagram {
            frame,
            interface,
            ts_ns: u128::from(frame) * 1_000,
            src: at(src),
            dst: at(dst),
            payload: payload.to_vec(),
            truncated: false,
        }
    }

    const SERVER: &str = "203.0.113.7:7000";
    /// The client on the first interface, and on the second one after its route changed.
    const FIRST: &str = "192.168.1.5:50000";
    const SECOND: &str = "10.0.0.9:50000";

    fn frames(session: &Session) -> Vec<(u64, Dir)> {
        session.packets.iter().map(|p| (p.frame, p.dir)).collect()
    }

    #[test]
    fn a_connection_that_changes_its_interface_is_one_whole_session() {
        let datagrams = [
            datagram(1, 0, FIRST, SERVER, &initial()),
            datagram(2, 0, SERVER, FIRST, &[0x10, 0x01]),
            // The route changes: the same connection on another interface, from another address.
            datagram(3, 1, SECOND, SERVER, &[0x20, 0x01]),
            datagram(4, 1, SERVER, SECOND, &[0x30, 0x01]),
            // A datagram the capture holds again on the second interface: the same bytes, the
            // same direction.
            datagram(5, 1, SERVER, SECOND, &[0x10, 0x01]),
            // The same bytes in the other direction are another datagram.
            datagram(6, 1, SECOND, SERVER, &[0x10, 0x01]),
            datagram(7, 0, SERVER, FIRST, &[0x40, 0x01]),
            // Another client port is another connection, and no session: it has no handshake.
            datagram(8, 1, "10.0.0.9:50001", SERVER, &[0x50, 0x01]),
        ];
        let (single, duplicates) = find_sessions("x.pcapng", &datagrams);
        assert_eq!(duplicates, 0);
        assert_eq!(single.len(), 1);
        assert_eq!(
            frames(&single[0]),
            [(1, Dir::C2S), (2, Dir::S2C), (7, Dir::S2C)]
        );

        let whole = find_whole_sessions("x.pcapng", &datagrams);
        assert_eq!(whole.sessions.len(), 1);
        assert_eq!(
            frames(&whole.sessions[0]),
            [
                (1, Dir::C2S),
                (2, Dir::S2C),
                (3, Dir::C2S),
                (4, Dir::S2C),
                (6, Dir::C2S),
                (7, Dir::S2C)
            ]
        );
        assert_eq!((whole.joined.as_slice(), whole.copies), ([3].as_slice(), 1));
        let session = &whole.sessions[0];
        assert_eq!((session.server, session.client_port), (at(SERVER), 50_000));
        assert_eq!(
            session.packets[2].t_ns, 2_000,
            "time since the first datagram"
        );
    }

    #[test]
    fn a_later_login_on_the_same_port_is_not_joined_into_the_first_session() {
        const THIRD: &str = "172.16.0.3:50000";
        let datagrams = [
            datagram(1, 0, FIRST, SERVER, &initial()),
            datagram(2, 0, SERVER, FIRST, &[0x10, 0x01]),
            // The route changes: the client restarts the handshake of the same connection from
            // its new address (the restart flag is set).
            datagram(3, 1, SECOND, SERVER, &initial_with(true, 0x11)),
            datagram(4, 1, SERVER, SECOND, &[0x30, 0x01]),
            // A new login that reuses the client port: a handshake without the restart flag that
            // is not the first session's own. Another connection.
            datagram(5, 2, THIRD, SERVER, &initial_with(false, 0x22)),
            datagram(6, 2, SERVER, THIRD, &[0x60, 0x01]),
        ];
        let whole = find_whole_sessions("x.pcapng", &datagrams);
        assert_eq!(whole.sessions.len(), 1);
        assert_eq!(
            frames(&whole.sessions[0]),
            [(1, Dir::C2S), (2, Dir::S2C), (3, Dir::C2S), (4, Dir::S2C)]
        );
        assert_eq!(whole.joined, [2]);
        assert_eq!((whole.later_logins, whole.copies), (1, 0));
    }

    #[test]
    fn a_session_captured_twice_is_one_session_with_every_datagram_once() {
        let mut datagrams = Vec::new();
        for (frame, interface) in [(1, 0), (2, 1)] {
            datagrams.push(datagram(frame, interface, FIRST, SERVER, &initial()));
        }
        for (frame, interface) in [(3, 0), (4, 1)] {
            datagrams.push(datagram(frame, interface, SERVER, FIRST, &[0x10, 0x01]));
        }
        let (single, duplicates) = find_sessions("x.pcapng", &datagrams);
        assert_eq!((single.len(), duplicates), (1, 1));
        let whole = find_whole_sessions("x.pcapng", &datagrams);
        assert_eq!(whole.sessions.len(), 1);
        assert_eq!(frames(&whole.sessions[0]), frames(&single[0]));
        assert_eq!((whole.joined.as_slice(), whole.copies), ([0].as_slice(), 2));
        assert_eq!(whole.later_logins, 0, "the same handshake again is a copy");
        // No session without a handshake, and none with a local server.
        let headless = [datagram(1, 0, SERVER, FIRST, &[0x10, 0x01])];
        assert!(
            find_whole_sessions("x.pcapng", &headless)
                .sessions
                .is_empty()
        );
        let local = [datagram(1, 0, FIRST, "127.0.0.1:7000", &initial())];
        assert!(find_whole_sessions("x.pcapng", &local).sessions.is_empty());
    }
}
