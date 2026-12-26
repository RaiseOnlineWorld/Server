//! `POST /pre-login`: answers with a login ticket the client sends back with `/login`. The `secret`
//! is compared when the operator set its text, and only counted ([`crate::pre_login_secret`]).
//!
//! The ticket has exactly the official ticket's header and claims (`username`, `ip`, `exp`, `iat`,
//! Task 42; [`PreLoginTicketClaims`]): the client may decode it, and a client on a second LAN
//! PC stopped after a ticket without `ip`. It is signed with the pre-login key of this process
//! (derived from the secret drawn at start, K123) and expires after [`PRE_LOGIN_TICKET_TTL_S`];
//! `/login` refuses any other ticket like the official server refuses an empty one
//! (`http.refusal.ticket_invalid`). The ticket is never logged (R-SEC-1).

use std::net::{IpAddr, SocketAddr};

use axum::Extension;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, State};
use axum::response::{IntoResponse, Response};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, PreLoginResponse};

use super::{request_body, success};
use crate::config::PRE_LOGIN_TICKET_TTL_S;
use crate::error::Refusal;
use crate::jwt::PreLoginTicketClaims;
use crate::state::LoginState;

pub(crate) async fn handle(
    State(state): State<LoginState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let request = match request_body(state.inner(), Endpoint::PreLogin, body) {
        Ok(Some(HttpBody::PreLoginRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let Some(Extension(ConnectInfo(peer))) = peer else {
        tracing::error!("pre-login request without the peer address");
        return Refusal::SERVER_ERROR.into_response();
    };
    let inner = state.inner();
    // A wrong one changes nothing for the client.
    let _counted = crate::pre_login_secret::check(
        inner.pre_login_salt.as_ref(),
        &request.user_name,
        &request.secret,
    );
    let iat = inner.now_s();
    let ttl = i64::try_from(PRE_LOGIN_TICKET_TTL_S).unwrap_or(i64::MAX);
    let claims = PreLoginTicketClaims {
        username: request.user_name,
        ip: ticket_address(peer, inner.lan_public_ip),
        exp: iat.saturating_add(ttl),
        iat,
    };
    match inner.keys.sign(&claims) {
        Ok(ticket) => {
            tracing::debug!("pre-login ticket issued");
            success(&PreLoginResponse {
                ticket,
                api_version: facts::HTTP_PRE_LOGIN_API_VERSION,
            })
        }
        Err(error) => {
            tracing::error!(%error, "pre-login ticket could not be signed");
            Refusal::SERVER_ERROR.into_response()
        }
    }
}

/// The `ip` claim of every token: the peer's address and port as the listener saw them (an IPv4 peer on a
/// dual-stack socket written as IPv4), the official shape `"a.b.c.d:port"`. A peer inside the LAN
/// (private, loopback or link-local) is written as `lan_public_ip` with the peer's port when that is
/// configured: the address the official server would have seen behind the LAN's NAT (guessed, Task
/// 42).
pub(crate) fn ticket_address(peer: SocketAddr, lan_public_ip: Option<IpAddr>) -> String {
    let ip = peer.ip().to_canonical();
    let ip = match lan_public_ip {
        Some(public) if is_lan(ip) => public.to_canonical(),
        _ => ip,
    };
    SocketAddr::new(ip, peer.port()).to_string()
}

/// Whether `ip` is an address inside a LAN: RFC 1918, loopback or link-local (IPv6: loopback, unique
/// local or link-local unicast).
fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// A documentation address (RFC 5737) standing for the LAN's public address.
    const LAN_PUBLIC: &str = "198.51.100.20";

    fn address(peer: &str, lan_public_ip: Option<&str>) -> String {
        ticket_address(
            peer.parse().unwrap(),
            lan_public_ip.map(|ip| ip.parse().unwrap()),
        )
    }

    #[test]
    fn a_lan_peer_is_written_as_the_lan_public_ip_with_its_port() {
        for peer in [
            "192.168.1.104:50123",
            "10.0.0.5:50123",
            "172.16.3.4:50123",
            "172.31.255.255:50123",
            "127.0.0.1:50123",
            "169.254.1.1:50123",
            "[::1]:50123",
            "[fe80::1]:50123",
            "[fd00::1]:50123",
            "[::ffff:192.168.1.5]:50123",
        ] {
            assert_eq!(
                address(peer, Some(LAN_PUBLIC)),
                "198.51.100.20:50123",
                "{peer}"
            );
        }
    }

    #[test]
    fn a_public_peer_is_written_as_itself() {
        for (peer, expected) in [
            ("203.0.113.7:54321", "203.0.113.7:54321"),
            ("172.32.0.1:7", "172.32.0.1:7"),
            ("[::ffff:203.0.113.7]:4000", "203.0.113.7:4000"),
            ("[2001:db8::1]:4000", "[2001:db8::1]:4000"),
        ] {
            assert_eq!(address(peer, Some(LAN_PUBLIC)), expected, "{peer}");
            assert_eq!(address(peer, None), expected, "{peer}");
        }
    }

    #[test]
    fn without_lan_public_ip_a_lan_peer_is_written_as_itself() {
        for (peer, expected) in [
            ("192.168.1.104:50123", "192.168.1.104:50123"),
            ("127.0.0.1:9", "127.0.0.1:9"),
            ("[::ffff:10.1.2.3]:8", "10.1.2.3:8"),
        ] {
            assert_eq!(address(peer, None), expected, "{peer}");
        }
    }
}
