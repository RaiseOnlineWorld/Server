//! `GET|POST /servers`: the open game servers, in their sort order (K116: the open rows of
//! `game.game_server`, read at boot).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, ServerListEntry, ServersResponse};

use super::{Peer, authenticate, peer_ip, request_body, success};
use crate::error::Refusal;
use crate::state::LoginState;

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    match request_body(inner, Endpoint::Servers, body) {
        Ok(None | Some(HttpBody::ServersRequest(_))) => {}
        Ok(Some(_)) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    }
    if let Err(refusal) = authenticate(inner, &headers, peer_ip(&peer)).await {
        return refusal.into_response();
    }
    let load_level = match i32::try_from(facts::HTTP_SERVERS_LOAD_LEVEL) {
        Ok(level) => level,
        Err(_) => return Refusal::SERVER_ERROR.into_response(),
    };
    success(&ServersResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        servers: inner
            .servers
            .iter()
            .map(|server| ServerListEntry {
                server_id: server.id,
                load_level,
                server_name: server.name.clone(),
            })
            .collect(),
    })
}
