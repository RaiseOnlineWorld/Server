//! The client address behind a trusted reverse proxy (P9-618). Off by default: every limit counts the
//! address that opened the connection. Behind a proxy on the same machine that is loopback, which no
//! limit counts, and the GM networks see only the proxy. With [`TrustedProxy`] set, a request whose
//! connection comes from one of its addresses counts the address that proxy wrote into its header
//! instead, so the limits per address (reset requests, new accounts, wrong-password waits, the panel's
//! request rate) and the GM networks see the visitors again.
//!
//! Only the last entry of the one configured header is read: a proxy appends the address it saw to
//! what the client sent, so every entry before it may be the client's own invention. A request from any
//! other address keeps its connection's address, whatever headers it sends. A header that is missing
//! or names no address keeps the proxy's address (logged at `debug`: a client can cause it at will).

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use serde::Deserialize;

/// The header a trusted proxy writes the client's address into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForwardedHeader {
    /// RFC 7239 `Forwarded: for=...`.
    Forwarded,
    /// `X-Forwarded-For: client, proxy1, ...` (nginx, Caddy, HAProxy).
    XForwardedFor,
}

impl ForwardedHeader {
    fn name(self) -> &'static str {
        match self {
            Self::Forwarded => "forwarded",
            Self::XForwardedFor => "x-forwarded-for",
        }
    }
}

/// The reverse proxy whose header names the client (`[panel.trusted_proxy]`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedProxy {
    /// The addresses the proxy connects from.
    pub addresses: Vec<IpAddr>,
    /// The header it writes.
    pub header: ForwardedHeader,
}

impl TrustedProxy {
    /// Whether `peer` is the proxy.
    fn is_proxy(&self, peer: IpAddr) -> bool {
        let peer = peer.to_canonical();
        self.addresses
            .iter()
            .any(|address| address.to_canonical() == peer)
    }

    /// The client of a request from `peer` with `headers`: the address the proxy wrote when `peer` is
    /// the proxy and the header names one, else `peer` itself. The port stays the connection's.
    pub fn client(&self, peer: SocketAddr, headers: &HeaderMap) -> SocketAddr {
        if !self.is_proxy(peer.ip()) {
            return peer;
        }
        // The last line of the header, its last entry: what the proxy appended.
        let last = headers
            .get_all(self.header.name())
            .iter()
            .next_back()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next());
        let named = last.and_then(|entry| match self.header {
            ForwardedHeader::Forwarded => forwarded_for(entry),
            ForwardedHeader::XForwardedFor => address(entry),
        });
        match named {
            Some(client) => SocketAddr::new(client, peer.port()),
            None => {
                tracing::debug!(
                    header = self.header.name(),
                    "trusted proxy request without a client address"
                );
                peer
            }
        }
    }
}

/// The address of one `Forwarded` element (`for=203.0.113.60;proto=https`): its `for` parameter.
fn forwarded_for(element: &str) -> Option<IpAddr> {
    element.split(';').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        if name.trim().eq_ignore_ascii_case("for") {
            address(value.trim().trim_matches('"'))
        } else {
            None
        }
    })
}

/// An address as a proxy writes it: `203.0.113.60`, `2001:db8::1`, `203.0.113.60:4711` or
/// `[2001:db8::1]:4711`. `unknown` and obfuscated names (`_hidden`) are none.
fn address(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    if let Ok(address) = text.parse::<IpAddr>() {
        return Some(address);
    }
    if let Ok(socket) = text.parse::<SocketAddr>() {
        return Some(socket.ip());
    }
    // `[2001:db8::1]` without a port.
    text.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(|inner| inner.parse::<std::net::Ipv6Addr>().ok())
        .map(IpAddr::V6)
}

/// Middleware: replaces the request's `ConnectInfo` with the client the trusted proxy names. It runs
/// before every limit that reads the address.
pub(crate) async fn client_address(
    State(proxy): State<Arc<TrustedProxy>>,
    mut request: Request,
    next: Next,
) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| *peer);
    if let Some(peer) = peer {
        let client = proxy.client(peer, request.headers());
        request.extensions_mut().insert(ConnectInfo(client));
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::HeaderValue;
    use axum::routing::get;
    use tower::ServiceExt as _;

    use super::*;

    const PROXY: &str = "127.0.0.1:50000";

    fn proxy(header: ForwardedHeader) -> TrustedProxy {
        TrustedProxy {
            addresses: vec!["127.0.0.1".parse().unwrap()],
            header,
        }
    }

    fn headers(name: &'static str, lines: &[&str]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for line in lines {
            map.append(name, HeaderValue::from_str(line).unwrap());
        }
        map
    }

    fn client_of(trusted: &TrustedProxy, peer: &str, map: &HeaderMap) -> IpAddr {
        trusted.client(peer.parse().unwrap(), map).ip()
    }

    #[test]
    fn the_last_entry_the_proxy_wrote_names_the_client() {
        let xff = proxy(ForwardedHeader::XForwardedFor);
        let fwd = proxy(ForwardedHeader::Forwarded);
        for (trusted, name, lines, client) in [
            (&xff, "x-forwarded-for", &["203.0.113.7"][..], "203.0.113.7"),
            // What the client sent comes first; the proxy appends the address it saw.
            (
                &xff,
                "x-forwarded-for",
                &["203.0.113.101, 203.0.113.7"][..],
                "203.0.113.7",
            ),
            (
                &xff,
                "x-forwarded-for",
                &["203.0.113.101", "203.0.113.8"][..],
                "203.0.113.8",
            ),
            (&xff, "x-forwarded-for", &["2001:db8::1"][..], "2001:db8::1"),
            (
                &xff,
                "x-forwarded-for",
                &["203.0.113.7:4711"][..],
                "203.0.113.7",
            ),
            (&fwd, "forwarded", &["for=203.0.113.7"][..], "203.0.113.7"),
            (
                &fwd,
                "forwarded",
                &["for=203.0.113.101, for=203.0.113.7;proto=https"][..],
                "203.0.113.7",
            ),
            (
                &fwd,
                "forwarded",
                &["proto=https;For=\"[2001:db8::1]:4711\""][..],
                "2001:db8::1",
            ),
            (
                &fwd,
                "forwarded",
                &["for=\"[2001:db8::2]\""][..],
                "2001:db8::2",
            ),
        ] {
            let map = headers(name, lines);
            let expected: IpAddr = client.parse().unwrap();
            assert_eq!(client_of(trusted, PROXY, &map), expected, "{lines:?}");
        }
    }

    #[test]
    fn nobody_but_the_proxy_names_an_address() {
        let xff = proxy(ForwardedHeader::XForwardedFor);
        let map = headers("x-forwarded-for", &["203.0.113.7"]);
        assert_eq!(
            client_of(&xff, PROXY, &map),
            "203.0.113.7".parse::<IpAddr>().unwrap(),
            "vacuum guard: the proxy does"
        );
        // Any other address keeps its own, whatever it sends.
        let stranger = "203.0.113.109:40000";
        assert_eq!(
            client_of(&xff, stranger, &map),
            "203.0.113.109".parse::<IpAddr>().unwrap()
        );
        // The proxy as an IPv4-mapped IPv6 address is the proxy.
        assert_eq!(
            client_of(&xff, "[::ffff:127.0.0.1]:50000", &map),
            "203.0.113.7".parse::<IpAddr>().unwrap()
        );
        // The other header is not read.
        let fwd = proxy(ForwardedHeader::Forwarded);
        assert_eq!(
            client_of(&fwd, PROXY, &map),
            "127.0.0.1".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn a_header_without_an_address_keeps_the_proxys() {
        let own: IpAddr = "127.0.0.1".parse().unwrap();
        for (header, line) in [
            (ForwardedHeader::XForwardedFor, "unknown"),
            (ForwardedHeader::XForwardedFor, "203.0.113.7, "),
            (ForwardedHeader::XForwardedFor, "not an address"),
            (ForwardedHeader::Forwarded, "for=_hidden"),
            (ForwardedHeader::Forwarded, "for=unknown"),
            (ForwardedHeader::Forwarded, "proto=https"),
            (ForwardedHeader::Forwarded, "203.0.113.7"),
        ] {
            let trusted = proxy(header);
            let map = headers(header.name(), &[line]);
            assert_eq!(client_of(&trusted, PROXY, &map), own, "{line}");
        }
        let trusted = proxy(ForwardedHeader::XForwardedFor);
        assert_eq!(client_of(&trusted, PROXY, &HeaderMap::new()), own);
    }

    #[tokio::test]
    async fn the_middleware_hands_the_client_to_the_handlers() {
        let trusted = Arc::new(proxy(ForwardedHeader::XForwardedFor));
        let app =
            Router::new()
                .route(
                    "/",
                    get(|ConnectInfo(peer): ConnectInfo<SocketAddr>| async move {
                        peer.ip().to_string()
                    }),
                )
                .layer(axum::middleware::from_fn_with_state(
                    trusted,
                    client_address,
                ));
        for (peer, line, seen) in [
            (PROXY, "203.0.113.101, 203.0.113.7", "203.0.113.7"),
            ("203.0.113.109:40000", "203.0.113.7", "203.0.113.109"),
        ] {
            let peer: SocketAddr = peer.parse().unwrap();
            let request = Request::builder()
                .uri("/")
                .header("x-forwarded-for", line)
                .body(Body::empty())
                .unwrap();
            let response = app
                .clone()
                .layer(axum::Extension(ConnectInfo(peer)))
                .oneshot(request)
                .await
                .unwrap();
            let body = axum::body::to_bytes(response.into_body(), 64)
                .await
                .unwrap();
            assert_eq!(body, seen, "{peer}");
        }
    }
}
