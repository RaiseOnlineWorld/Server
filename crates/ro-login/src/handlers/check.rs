//! `GET /check`: the client's first request; it only checks for HTTP 200 (catalog `CheckResponse`).

use axum::response::Response;
use ro_protocol::http::CheckResponse;

use super::success;

pub(crate) async fn handle() -> Response {
    success(&CheckResponse {})
}
