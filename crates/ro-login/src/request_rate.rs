//! How many requests one client address may send to the login API (Phase 8 Task 4): a connection is kept
//! for many requests, and each ticket or session check costs a signature and may ask World or the
//! database. The web shop's requests are not counted here: its pages have the limit of the account
//! ([`crate::webshop::calls`]), and one page loads many pictures.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ro_util::Clock;
use ro_util::source_limit::SourceRate;

use crate::config::LoginLimits;
use crate::error::Refusal;
use crate::places::count_refused;

/// The window of the requests of one address. Ten seconds, guessed.
const WINDOW: Duration = Duration::from_secs(10);

/// The requests of every address (server memory only). The lock is never held across an `await`.
pub(crate) struct RequestRate {
    rate: Mutex<SourceRate>,
    clock: Arc<dyn Clock>,
}

impl RequestRate {
    pub(crate) fn new(limits: &LoginLimits, clock: Arc<dyn Clock>) -> Arc<Self> {
        let sources = limits.sources.clone();
        let rate = SourceRate::new(limits.requests, WINDOW, sources, clock.now());
        Arc::new(Self {
            rate: Mutex::new(rate),
            clock,
        })
    }

    fn admit(&self, peer: SocketAddr, now: Instant) -> bool {
        self.rate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .admit(peer.ip(), now)
    }
}

/// Middleware: over the limit the answer is the server's error (503) and the connection ends, before
/// the body is read.
pub(crate) async fn limit(
    State(requests): State<Arc<RequestRate>>,
    request: Request,
    next: Next,
) -> Response {
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
    if peer.is_none_or(|ConnectInfo(peer)| requests.admit(*peer, requests.clock.now())) {
        return next.run(request).await;
    }
    count_refused("login_requests");
    let mut response = Refusal::SERVER_ERROR.into_response();
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::{Extension, Router};
    use ro_util::ManualClock;
    use tower::ServiceExt as _;

    async fn status(app: &Router, peer: [u8; 4]) -> StatusCode {
        app.clone()
            .layer(Extension(ConnectInfo(SocketAddr::from((peer, 4_000)))))
            .oneshot(Request::new(Body::empty()))
            .await
            .unwrap()
            .status()
    }

    /// A hundred players behind one address log in within ten seconds, eight requests each; an address
    /// that goes on is refused until its window ends, and no other one is.
    #[tokio::test]
    async fn an_address_has_its_share_of_requests() {
        let clock = Arc::new(ManualClock::new(0));
        let limits = LoginLimits::default();
        let requests = RequestRate::new(&limits, Arc::clone(&clock) as Arc<dyn Clock>);
        let app = Router::new()
            .fallback(|| async { "served" })
            .layer(axum::middleware::from_fn_with_state(requests, limit));
        let (cafe, other) = ([203, 0, 113, 7], [203, 0, 113, 8]);
        for _ in 0..100 * 8 {
            assert_eq!(status(&app, cafe).await, StatusCode::OK);
        }
        for _ in 800..limits.requests {
            status(&app, cafe).await;
        }
        assert_eq!(status(&app, cafe).await, Refusal::SERVER_ERROR.status);
        assert_ne!(Refusal::SERVER_ERROR.status, StatusCode::OK, "vacuum guard");
        assert_eq!(status(&app, other).await, StatusCode::OK);
        clock.advance(WINDOW);
        assert_eq!(status(&app, cafe).await, StatusCode::OK);
    }
}
