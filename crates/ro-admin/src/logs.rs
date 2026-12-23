//! `GET /logs/tail?n=`: the last log lines of the server's in-memory ring (K95, R-LOG-5).
//!
//! Loopback peers only: the route answers 403 to every other peer, even one inside the CIDR
//! allow-list with a valid token, because log lines are operational detail that is not meant to
//! leave the machine. `n` defaults to [`DEFAULT_TAIL_LINES`] and is capped at
//! [`MAX_TAIL_LINES`]; a non-numeric `n` is a 400.

use std::net::IpAddr;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;

use crate::guard::normalize_ip;

/// Lines returned when the request names no `n` (the HDKO admin API's default).
pub const DEFAULT_TAIL_LINES: usize = 200;
/// Most lines one request returns (the HDKO admin API's cap).
pub const MAX_TAIL_LINES: usize = 5000;

/// Source of the recent log lines. The server's log ring implements it; the admin crate does
/// not depend on the logging setup.
pub trait LogTail: Send + Sync {
    /// The last `n` log lines, oldest first; fewer when fewer are kept.
    fn tail(&self, n: usize) -> Vec<String>;
}

/// Query string of `GET /logs/tail`.
#[derive(Debug, Deserialize)]
pub(crate) struct TailQuery {
    n: Option<usize>,
}

/// Builds the answer of `GET /logs/tail`:
/// `{"enabled":true,"count":<k>,"lines":[...]}`, or `{"enabled":false,"count":0,"lines":[]}`
/// when the server runs without a ring.
pub(crate) fn tail_response(
    peer: IpAddr,
    query: &TailQuery,
    source: Option<&dyn LogTail>,
) -> Response {
    if !normalize_ip(peer).is_loopback() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "/logs/tail is served to loopback peers only" })),
        )
            .into_response();
    }
    let Some(source) = source else {
        return Json(json!({ "enabled": false, "count": 0, "lines": [] })).into_response();
    };
    let n = query.n.unwrap_or(DEFAULT_TAIL_LINES).min(MAX_TAIL_LINES);
    let mut lines = source.tail(n);
    // A source that returns more than asked must not widen the cap.
    let excess = lines.len().saturating_sub(n);
    lines.drain(..excess);
    Json(json!({ "enabled": true, "count": lines.len(), "lines": lines })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Returns `n` numbered lines and records every `n` it was asked for.
    struct Recording(Mutex<Vec<usize>>);

    impl LogTail for Recording {
        fn tail(&self, n: usize) -> Vec<String> {
            self.0.lock().unwrap().push(n);
            (0..n.saturating_add(3)).map(|i| i.to_string()).collect()
        }
    }

    fn loopback() -> IpAddr {
        "127.0.0.1".parse().unwrap()
    }

    #[test]
    fn n_defaults_and_is_capped() {
        let source = Recording(Mutex::new(Vec::new()));
        for n in [
            None,
            Some(0),
            Some(7),
            Some(MAX_TAIL_LINES + 1),
            Some(usize::MAX),
        ] {
            let r = tail_response(loopback(), &TailQuery { n }, Some(&source));
            assert_eq!(r.status(), StatusCode::OK);
        }
        assert_eq!(
            *source.0.lock().unwrap(),
            [DEFAULT_TAIL_LINES, 0, 7, MAX_TAIL_LINES, MAX_TAIL_LINES]
        );
    }

    #[test]
    fn mapped_loopback_is_loopback_and_other_peers_are_refused() {
        let source = Recording(Mutex::new(Vec::new()));
        let q = TailQuery { n: Some(1) };
        let mapped: IpAddr = "::ffff:127.0.0.1".parse().unwrap();
        assert_eq!(
            tail_response(mapped, &q, Some(&source)).status(),
            StatusCode::OK
        );
        for peer in ["203.0.113.9", "10.0.0.1", "::ffff:10.0.0.1", "2001:db8::1"] {
            let r = tail_response(peer.parse().unwrap(), &q, Some(&source));
            assert_eq!(r.status(), StatusCode::FORBIDDEN, "{peer}");
        }
        assert_eq!(
            source.0.lock().unwrap().len(),
            1,
            "refused peers read nothing"
        );
    }
}
