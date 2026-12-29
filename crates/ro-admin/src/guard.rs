//! Exposure validation and the per-request guard. Pure logic, no I/O, so the non-loopback cases
//! are unit-testable without a second machine.

use crate::AdminError;
use axum::http::{HeaderMap, StatusCode, header};
use ipnet::{IpNet, Ipv4Net};
use sha2::{Digest, Sha256};
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use subtle::ConstantTimeEq;

/// Admin API settings.
#[derive(Clone)]
pub struct AdminConfig {
    /// Address to listen on. Port 0 picks a free port (tests).
    pub bind: SocketAddr,
    /// Bearer token. `None`, empty and whitespace-only all mean "no token".
    pub token: Option<String>,
    /// Source ranges allowed to reach a non-loopback-exposed API.
    pub allowed_cidrs: Vec<IpNet>,
    /// A loopback peer needs no token (K397 (4)): only the explicit development setting
    /// `admin.loopback_without_token`, refused in production. Without it every peer bears the token,
    /// loopback ones too, and a configuration without a token does not start.
    pub loopback_without_token: bool,
}

impl AdminConfig {
    /// The token, or `None` when it is absent, empty or whitespace-only.
    fn effective_token(&self) -> Option<&str> {
        self.token.as_deref().filter(|t| !t.trim().is_empty())
    }
}

impl fmt::Debug for AdminConfig {
    // The token never appears in Debug output (R-SEC-1).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminConfig")
            .field("bind", &self.bind)
            .field("token", &self.effective_token().map(|_| "<redacted>"))
            .field("allowed_cidrs", &self.allowed_cidrs)
            .field("loopback_without_token", &self.loopback_without_token)
            .finish()
    }
}

/// Settings of the read-only metrics listener ([`crate::spawn_metrics`]).
#[derive(Clone)]
pub struct MetricsConfig {
    /// Address to listen on; loopback only. Port 0 picks a free port (tests).
    pub bind: SocketAddr,
    /// Its bearer token, asked of every peer; never the admin token.
    pub token: String,
}

impl fmt::Debug for MetricsConfig {
    // The token never appears in Debug output (R-SEC-1).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MetricsConfig")
            .field("bind", &self.bind)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl MetricsConfig {
    /// The guard's settings: loopback peers only, with the token.
    pub(crate) fn guarded(self) -> Result<AdminConfig, AdminError> {
        if !normalize_ip(self.bind.ip()).is_loopback() || self.token.trim().is_empty() {
            return Err(AdminError::UnsafeMetrics);
        }
        Ok(AdminConfig {
            bind: self.bind,
            token: Some(self.token),
            allowed_cidrs: Vec::new(),
            loopback_without_token: false,
        })
    }
}

/// The rule of the metrics listener: everything [`check_request`] asks, and the token of a loopback
/// peer too.
pub(crate) fn check_metrics_request(
    peer: IpAddr,
    headers: &HeaderMap,
    uri_authority: Option<&str>,
    cfg: &AdminConfig,
) -> Result<(), Denial> {
    check_request(peer, headers, uri_authority, cfg)?;
    if has_token(headers, cfg) {
        Ok(())
    } else {
        Err(Denial::Unauthorized)
    }
}

/// Whether the request bears the configured token (compared in constant time).
fn has_token(headers: &HeaderMap, cfg: &AdminConfig) -> bool {
    match (cfg.effective_token(), bearer_token(headers)) {
        (Some(expected), Some(given)) => tokens_equal(expected, given),
        _ => false,
    }
}

/// Rewrites an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`) to plain IPv4.
pub(crate) fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        IpAddr::V4(_) => ip,
    }
}

/// Rewrites a CIDR inside `::ffff:0:0/96` to the equivalent IPv4 CIDR.
fn normalize_cidr(net: IpNet) -> IpNet {
    if let IpNet::V6(v6) = net
        && let Some(v4) = v6.network().to_ipv4_mapped()
        && let Some(prefix) = v6.prefix_len().checked_sub(96)
        && let Ok(v4net) = Ipv4Net::new(v4, prefix)
    {
        return IpNet::V4(v4net);
    }
    net
}

/// True if the list, after IPv4-mapped normalization and aggregation, contains all of IPv4 or all
/// of IPv6. This also catches lists such as `0.0.0.0/1` + `128.0.0.0/1`.
fn covers_everything(cidrs: &[IpNet]) -> bool {
    let normalized: Vec<IpNet> = cidrs.iter().map(|n| normalize_cidr(*n)).collect();
    IpNet::aggregate(&normalized)
        .iter()
        .any(|n| n.prefix_len() == 0)
}

/// Decides, right after accept and before any HTTP is read, whether a peer may keep its
/// connection: loopback, or inside an allowed CIDR. The request guard still checks the token.
pub fn accept_allowed(peer: IpAddr, cfg: &AdminConfig) -> bool {
    let peer = normalize_ip(peer);
    peer.is_loopback()
        || cfg
            .allowed_cidrs
            .iter()
            .any(|n| normalize_cidr(*n).contains(&peer))
}

/// Refuses unsafe exposure (R-SEC-2): a `/0` CIDR is never accepted, a configuration without a token
/// needs the development setting [`AdminConfig::loopback_without_token`] (K397 (4)), and a bind outside
/// loopback (127.0.0.0/8, `::1`, and their IPv4-mapped forms) needs a non-blank token and at least one CIDR.
pub fn validate_exposure(cfg: &AdminConfig) -> Result<(), AdminError> {
    if covers_everything(&cfg.allowed_cidrs) {
        return Err(AdminError::UnsafeBind);
    }
    if cfg.effective_token().is_none() && !cfg.loopback_without_token {
        return Err(AdminError::NoToken);
    }
    if normalize_ip(cfg.bind.ip()).is_loopback() {
        return Ok(());
    }
    if cfg.effective_token().is_none() || cfg.allowed_cidrs.is_empty() {
        return Err(AdminError::UnsafeBind);
    }
    Ok(())
}

/// The startup warning of a bind outside loopback (P9-608): the API speaks plain HTTP, so its bearer token
/// travels in clear text. Production refuses such a bind at load; a development server is the operator's own,
/// inside a VPN or a private network. `None` on loopback.
pub fn plain_http_warning(cfg: &AdminConfig) -> Option<&'static str> {
    (!normalize_ip(cfg.bind.ip()).is_loopback()).then_some(
        "the admin API listens beyond loopback over plain HTTP: its token travels in clear text; use it only \
         inside a VPN or a private network (production refuses this bind)",
    )
}

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    /// 403: the request carries an `Origin` header, so it comes from a browser page.
    Forbidden,
    /// 401: a non-loopback peer that is outside every CIDR, or has a missing or wrong token. One
    /// status for all of these, so the answer does not say which part failed.
    Unauthorized,
}

impl Denial {
    /// HTTP status of the refusal.
    pub fn status(self) -> StatusCode {
        match self {
            Denial::Forbidden => StatusCode::FORBIDDEN,
            Denial::Unauthorized => StatusCode::UNAUTHORIZED,
        }
    }

    /// Fixed message for the JSON body.
    pub fn message(self) -> &'static str {
        match self {
            Denial::Forbidden => "forbidden",
            Denial::Unauthorized => "unauthorized",
        }
    }
}

/// Decides whether a request may proceed. `peer` is the socket peer address, never a header value.
///
/// 1. Any `Origin` header: [`Denial::Forbidden`] (browser pages must not drive the API, also on
///    loopback; the check includes the WebSocket handshake).
/// 2. Loopback peer: the request must name a local host (DNS rebinding protection): exactly one
///    `Host` header (HTTP/1.1) and/or the URI authority (HTTP/2), at least one of them present, each
///    an IP literal or `localhost`, any port; anything else is [`Denial::Forbidden`]. Then it bears
///    the token (constant time), or [`Denial::Unauthorized`], unless the development setting
///    [`AdminConfig::loopback_without_token`] is on (K397 (4)).
/// 3. Otherwise the peer must be inside an allowed CIDR **and** present the bearer token;
///    anything else is [`Denial::Unauthorized`]. Both checks always run, and the token is
///    compared in constant time.
pub fn check_request(
    peer: IpAddr,
    headers: &HeaderMap,
    uri_authority: Option<&str>,
    cfg: &AdminConfig,
) -> Result<(), Denial> {
    if headers.contains_key(header::ORIGIN) {
        return Err(Denial::Forbidden);
    }
    let peer = normalize_ip(peer);
    if peer.is_loopback() {
        if !local_host(headers, uri_authority) {
            return Err(Denial::Forbidden);
        }
        return if cfg.loopback_without_token || has_token(headers, cfg) {
            Ok(())
        } else {
            Err(Denial::Unauthorized)
        };
    }
    let in_cidr = cfg
        .allowed_cidrs
        .iter()
        .any(|n| normalize_cidr(*n).contains(&peer));
    let token_ok = has_token(headers, cfg);
    if in_cidr & token_ok {
        Ok(())
    } else {
        Err(Denial::Unauthorized)
    }
}

/// True if the request names a local host. See [`check_request`].
fn local_host(headers: &HeaderMap, uri_authority: Option<&str>) -> bool {
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = match (hosts.next(), hosts.next()) {
        (None, _) => None,
        (Some(one), None) => match one.to_str() {
            Ok(v) => Some(v),
            Err(_) => return false,
        },
        (Some(_), Some(_)) => return false,
    };
    if host.is_none() && uri_authority.is_none() {
        return false;
    }
    host.into_iter()
        .chain(uri_authority)
        .all(is_local_authority)
}

/// `host[:port]` where host is `localhost` (any case), an IPv4 literal or a bracketed IPv6 literal.
fn is_local_authority(authority: &str) -> bool {
    let (host_ok, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return false,
        };
        (inside.parse::<std::net::Ipv6Addr>().is_ok(), port)
    } else {
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (authority, None),
        };
        let ok =
            host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::Ipv4Addr>().is_ok();
        (ok, port)
    };
    let port_ok =
        port.is_none_or(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
    host_ok && port_ok
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some(token.trim())
}

/// Constant-time comparison. Both sides are hashed first so the length is not leaked either.
fn tokens_equal(expected: &str, given: &str) -> bool {
    let a = Sha256::digest(expected.as_bytes());
    let b = Sha256::digest(given.as_bytes());
    a.ct_eq(&b).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    /// A configuration; without a token it runs with the development setting, as before K397 (4).
    fn cfg(bind: &str, token: Option<&str>, cidrs: &[&str]) -> AdminConfig {
        AdminConfig {
            bind: bind.parse().unwrap(),
            token: token.map(str::to_owned),
            allowed_cidrs: cidrs.iter().map(|c| c.parse().unwrap()).collect(),
            loopback_without_token: token.is_none_or(|t| t.trim().is_empty()),
        }
    }

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_str(v).unwrap());
        }
        h
    }

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn public_bind_without_token_or_cidr_is_refused() {
        for (token, cidrs) in [
            (None, vec![]),
            (Some("t"), vec![]),
            (None, vec!["10.0.0.0/8"]),
            (Some(""), vec!["10.0.0.0/8"]),
            (Some("   "), vec!["10.0.0.0/8"]),
        ] {
            let c = cfg("0.0.0.0:9130", token, &cidrs);
            assert!(
                matches!(validate_exposure(&c), Err(AdminError::UnsafeBind)),
                "{c:?}"
            );
        }
        assert!(validate_exposure(&cfg("0.0.0.0:9130", Some("t"), &["10.0.0.0/8"])).is_ok());
    }

    #[test]
    fn loopback_binds_need_nothing() {
        for bind in [
            "127.0.0.1:1",
            "127.9.9.9:1",
            "[::1]:1",
            "[::ffff:127.0.0.1]:1",
        ] {
            assert!(validate_exposure(&cfg(bind, None, &[])).is_ok(), "{bind}");
        }
    }

    #[test]
    fn mapped_non_loopback_bind_counts_as_public() {
        let c = cfg("[::ffff:10.0.0.5]:1", None, &[]);
        assert!(matches!(validate_exposure(&c), Err(AdminError::UnsafeBind)));
        let c = cfg("[::]:1", None, &[]);
        assert!(matches!(validate_exposure(&c), Err(AdminError::UnsafeBind)));
    }

    #[test]
    fn match_all_cidrs_are_unsafe() {
        for cidr in ["0.0.0.0/0", "::/0", "::ffff:0.0.0.0/96"] {
            for bind in ["127.0.0.1:1", "0.0.0.0:1"] {
                let c = cfg(bind, Some("t"), &[cidr]);
                assert!(
                    matches!(validate_exposure(&c), Err(AdminError::UnsafeBind)),
                    "{bind} {cidr}"
                );
            }
        }
        // A narrow CIDR is fine.
        assert!(validate_exposure(&cfg("0.0.0.0:1", Some("t"), &["10.0.0.0/8"])).is_ok());
    }

    #[test]
    fn cidr_lists_that_together_cover_everything_are_unsafe() {
        let lists: [&[&str]; 8] = [
            &["0.0.0.0/1", "128.0.0.0/1"],
            &["::/1", "8000::/1"],
            &["0.0.0.0/2", "64.0.0.0/2", "128.0.0.0/2", "192.0.0.0/2"],
            &["::/2", "4000::/2", "8000::/2", "c000::/2"],
            // Via the IPv4-mapped range.
            &["::ffff:0.0.0.0/97", "::ffff:128.0.0.0/97"],
            &["0.0.0.0/1", "::ffff:128.0.0.0/97"],
            // Mixed: IPv4 halves plus unrelated narrow networks.
            &["10.0.0.0/8", "0.0.0.0/1", "2001:db8::/32", "128.0.0.0/1"],
            // Overlapping pieces that still add up to everything.
            &["0.0.0.0/1", "0.0.0.0/3", "128.0.0.0/1"],
        ];
        for list in lists {
            for bind in ["127.0.0.1:1", "0.0.0.0:1"] {
                let c = cfg(bind, Some("t"), list);
                assert!(
                    matches!(validate_exposure(&c), Err(AdminError::UnsafeBind)),
                    "{bind} {list:?}"
                );
            }
        }
    }

    #[test]
    fn legitimate_cidr_lists_still_pass() {
        let lists: [&[&str]; 5] = [
            &["10.0.0.0/8"],
            &["10.0.0.0/8", "192.168.0.0/16", "fd00::/8"],
            &["0.0.0.0/1"],
            &["0.0.0.0/2", "64.0.0.0/2", "128.0.0.0/2"],
            &["::/1", "2001:db8::/32"],
        ];
        for list in lists {
            let c = cfg("0.0.0.0:1", Some("t"), list);
            assert!(validate_exposure(&c).is_ok(), "{list:?}");
        }
    }

    #[test]
    fn accept_filter_decision() {
        let c = cfg("0.0.0.0:1", Some("t"), &["10.0.0.0/8"]);
        for (peer, expected) in [
            ("127.0.0.1", true),
            ("::1", true),
            ("::ffff:127.0.0.1", true),
            ("10.1.2.3", true),
            ("::ffff:10.1.2.3", true),
            ("11.1.2.3", false),
            ("203.0.113.9", false),
            ("2001:db8::1", false),
        ] {
            assert_eq!(accept_allowed(ip(peer), &c), expected, "{peer}");
        }
        let none = cfg("127.0.0.1:1", None, &[]);
        assert!(!accept_allowed(ip("10.1.2.3"), &none));
    }

    #[test]
    fn debug_never_shows_the_token() {
        let c = cfg("127.0.0.1:1", Some("super-secret-value"), &[]);
        let text = format!("{c:?}");
        assert!(!text.contains("super-secret-value"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
    }

    #[test]
    fn origin_header_is_refused_even_from_loopback() {
        let c = cfg("127.0.0.1:1", None, &[]);
        let h = headers(&[("origin", "http://evil.example"), ("host", "127.0.0.1:1")]);
        assert_eq!(
            check_request(ip("127.0.0.1"), &h, None, &c),
            Err(Denial::Forbidden)
        );
        assert_eq!(
            check_request(ip("::1"), &h, None, &c),
            Err(Denial::Forbidden)
        );
        assert_eq!(
            check_request(
                ip("127.0.0.1"),
                &headers(&[("host", "127.0.0.1:1")]),
                None,
                &c
            ),
            Ok(())
        );
    }

    fn loopback_check(host_headers: &[&str], authority: Option<&str>) -> Result<(), Denial> {
        let c = cfg("127.0.0.1:1", None, &[]);
        let mut h = HeaderMap::new();
        for v in host_headers {
            h.append("host", HeaderValue::from_str(v).unwrap());
        }
        check_request(ip("127.0.0.1"), &h, authority, &c)
    }

    #[test]
    fn loopback_accepts_only_ip_literal_or_localhost_hosts() {
        for ok in [
            "127.0.0.1:9130",
            "127.0.0.1",
            "localhost:9130",
            "LOCALHOST",
            "[::1]:9130",
            "[::1]",
            "10.1.2.3:80",
        ] {
            assert_eq!(loopback_check(&[ok], None), Ok(()), "{ok}");
        }
        for bad in [
            "evil.example:9130",
            "evil.example",
            "localhost.evil.example",
            "127.0.0.1.evil.example",
            "127.0.0.1.evil.example:9130",
            "",
            "localhost:",
            "localhost:abc",
            "::1",
            "localhost.",
            "user@localhost",
        ] {
            assert_eq!(
                loopback_check(&[bad], None),
                Err(Denial::Forbidden),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn loopback_refuses_missing_or_repeated_host() {
        assert_eq!(loopback_check(&[], None), Err(Denial::Forbidden));
        assert_eq!(
            loopback_check(&["localhost", "localhost"], None),
            Err(Denial::Forbidden)
        );
        assert_eq!(
            loopback_check(&["localhost", "evil.example"], None),
            Err(Denial::Forbidden)
        );
    }

    #[test]
    fn http2_authority_is_checked_like_host() {
        assert_eq!(loopback_check(&[], Some("localhost:9130")), Ok(()));
        assert_eq!(
            loopback_check(&[], Some("evil.example")),
            Err(Denial::Forbidden)
        );
        // Both present: both must be acceptable.
        assert_eq!(
            loopback_check(&["localhost"], Some("evil.example")),
            Err(Denial::Forbidden)
        );
    }

    #[test]
    fn websocket_upgrade_needs_a_local_host_too() {
        let c = cfg("127.0.0.1:1", None, &[]);
        let ws = |host: &str| {
            headers(&[
                ("host", host),
                ("upgrade", "websocket"),
                ("connection", "Upgrade"),
                ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
                ("sec-websocket-version", "13"),
            ])
        };
        assert_eq!(
            check_request(ip("127.0.0.1"), &ws("127.0.0.1:9130"), None, &c),
            Ok(())
        );
        assert_eq!(
            check_request(ip("127.0.0.1"), &ws("evil.example:9130"), None, &c),
            Err(Denial::Forbidden)
        );
    }

    #[test]
    fn non_loopback_peers_may_use_a_host_name() {
        let c = cfg("0.0.0.0:1", Some("tok"), &["10.0.0.0/8"]);
        let h = headers(&[
            ("host", "admin.example.org"),
            ("authorization", "Bearer tok"),
        ]);
        assert_eq!(check_request(ip("10.1.2.3"), &h, None, &c), Ok(()));
    }

    /// K397 (4), P9-607: with a token set, a loopback peer bears it too, mapped forms included; only the
    /// development setting lets it in without.
    #[test]
    fn loopback_peers_bear_the_token_unless_the_development_setting_is_on() {
        let mut c = cfg("0.0.0.0:1", Some("t"), &["10.0.0.0/8"]);
        let bare = headers(&[("host", "localhost")]);
        let borne = headers(&[("host", "localhost"), ("authorization", "Bearer t")]);
        let wrong = headers(&[("host", "localhost"), ("authorization", "Bearer x")]);
        for p in ["127.0.0.1", "127.5.5.5", "::1", "::ffff:127.0.0.1"] {
            assert_eq!(
                check_request(ip(p), &bare, None, &c),
                Err(Denial::Unauthorized),
                "{p}"
            );
            assert_eq!(
                check_request(ip(p), &wrong, None, &c),
                Err(Denial::Unauthorized),
                "{p}"
            );
            assert_eq!(
                check_request(ip(p), &borne, None, &c),
                Ok(()),
                "vacuum guard: {p}"
            );
        }
        c.loopback_without_token = true;
        assert_eq!(check_request(ip("127.0.0.1"), &bare, None, &c), Ok(()));
        // A foreign host stays refused, token or not.
        let foreign = headers(&[("host", "evil.example"), ("authorization", "Bearer t")]);
        assert_eq!(
            check_request(ip("127.0.0.1"), &foreign, None, &c),
            Err(Denial::Forbidden)
        );
    }

    /// K397 (4): a configuration without a token starts only with the development setting.
    #[test]
    fn no_token_starts_only_with_the_development_setting() {
        let mut c = cfg("127.0.0.1:1", None, &[]);
        assert!(
            validate_exposure(&c).is_ok(),
            "vacuum guard: the setting is on"
        );
        c.loopback_without_token = false;
        assert!(matches!(validate_exposure(&c), Err(AdminError::NoToken)));
        assert!(validate_exposure(&cfg("127.0.0.1:1", Some("t"), &[])).is_ok());
    }

    /// P9-608: a bind beyond loopback is warned of at start; loopback is not.
    #[test]
    fn a_bind_beyond_loopback_is_warned_of() {
        assert!(plain_http_warning(&cfg("0.0.0.0:1", Some("t"), &["10.0.0.0/8"])).is_some());
        assert!(
            plain_http_warning(&cfg("[::ffff:10.0.0.5]:1", Some("t"), &["10.0.0.0/8"])).is_some()
        );
        assert_eq!(plain_http_warning(&cfg("127.0.0.1:1", None, &[])), None);
    }

    #[test]
    fn non_loopback_needs_cidr_and_token() {
        let c = cfg("0.0.0.0:1", Some("tok"), &["10.0.0.0/8"]);
        let good = headers(&[("authorization", "Bearer tok")]);
        let wrong = headers(&[("authorization", "Bearer nope")]);
        let basic = headers(&[("authorization", "Basic tok")]);
        let none = HeaderMap::new();

        assert_eq!(check_request(ip("10.1.2.3"), &good, None, &c), Ok(()));
        assert_eq!(
            check_request(
                ip("10.1.2.3"),
                &headers(&[("authorization", "bearer tok")]),
                None,
                &c
            ),
            Ok(())
        );
        // Right token, wrong network.
        assert_eq!(
            check_request(ip("192.168.1.1"), &good, None, &c),
            Err(Denial::Unauthorized)
        );
        // Right network, wrong, missing or malformed token.
        for h in [&wrong, &none, &basic] {
            assert_eq!(
                check_request(ip("10.1.2.3"), h, None, &c),
                Err(Denial::Unauthorized)
            );
        }
        // Both wrong gives the same answer as either one wrong.
        assert_eq!(
            check_request(ip("192.168.1.1"), &wrong, None, &c),
            Err(Denial::Unauthorized)
        );
    }

    #[test]
    fn mapped_peer_is_checked_against_ipv4_cidr_and_mapped_cidr() {
        let good = headers(&[("authorization", "Bearer tok")]);
        let v4 = cfg("0.0.0.0:1", Some("tok"), &["10.0.0.0/8"]);
        assert_eq!(
            check_request(ip("::ffff:10.1.2.3"), &good, None, &v4),
            Ok(())
        );
        assert_eq!(
            check_request(ip("::ffff:11.1.2.3"), &good, None, &v4),
            Err(Denial::Unauthorized)
        );
        let mapped = cfg("0.0.0.0:1", Some("tok"), &["::ffff:10.0.0.0/104"]);
        assert_eq!(check_request(ip("10.1.2.3"), &good, None, &mapped), Ok(()));
        assert_eq!(
            check_request(ip("11.1.2.3"), &good, None, &mapped),
            Err(Denial::Unauthorized)
        );
    }

    #[test]
    fn blank_configured_token_never_authenticates() {
        for t in [None, Some(""), Some("  ")] {
            let c = cfg("0.0.0.0:1", t, &["10.0.0.0/8"]);
            for auth in ["Bearer ", "Bearer", "Bearer  "] {
                let h = headers(&[("authorization", auth)]);
                assert_eq!(
                    check_request(ip("10.1.2.3"), &h, None, &c),
                    Err(Denial::Unauthorized),
                    "{t:?} {auth:?}"
                );
            }
        }
    }
}
