//! `POST /select-character`: picks the character of a character ticket (the `token` of a
//! `/characters` entry) for the game and answers with the zone endpoint the client connects to.
//!
//! The request carries the session token in `Authorization` like every request after `/login`
//! (prototype `logs/server_fullproxy2.log:185`, header names only) and the ticket in its body. The
//! ticket must verify with this process's character-ticket key (K123); only two of its claims are
//! used: its session key, which must be the request's own live session, and its character id. The
//! account is the session's, never the ticket's; World checks that the session owns the character
//! and picks the channel (`WorldGateway::select`). One selection per account and
//! `SELECT_MIN_INTERVAL`.
//!
//! The answer is the official shape (catalog `SelectCharacterResponse`, verified): `ZoneName` is the
//! zone's name and the channel number (`Dorion 1`), `ZoneNamePacket` the package name of the zone's
//! default level (`L_Dorion`), `message` the official text around `ZoneName`.

use std::net::IpAddr;

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_content::Content;
use ro_protocol::facts;
use ro_protocol::http::{Endpoint, HttpBody, SelectCharacterResponse};
use ro_util::{AccountId, CharacterId};

use super::{Peer, authenticate, peer_ip, request_body, success};
use crate::error::Refusal;
use crate::gateway::{GatewayError, ZoneTicket};
use crate::jwt::CharacterTicketClaims;
use crate::state::{Inner, LoginState};

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    let request = match request_body(inner, Endpoint::SelectCharacter, body) {
        Ok(Some(HttpBody::SelectCharacterRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let auth = match authenticate(inner, &headers, peer_ip(&peer)).await {
        Ok(auth) => auth,
        Err(refusal) => return refusal.into_response(),
    };
    let account_id = auth.account.0;
    let ticket: CharacterTicketClaims = match inner.keys.verify(&request.ticket, inner.now_s()) {
        Ok(ticket) => ticket,
        Err(error) => {
            tracing::info!(account_id, %error, "selection refused: character ticket");
            return Refusal::NOT_LOGGED_IN.into_response();
        }
    };
    if ticket.session_key != auth.session.as_str() {
        tracing::info!(
            account_id,
            "selection refused: the ticket belongs to another session"
        );
        return Refusal::NOT_LOGGED_IN.into_response();
    }
    if !state.admit_select(auth.account) {
        tracing::info!(account_id, "selection refused: too soon after the last one");
        return Refusal::SELECT_TOO_SOON.into_response();
    }
    let character = CharacterId(i64::from(ticket.character_id));
    let zone = match inner
        .gateway
        .select(auth.account, &auth.session, character)
        .await
    {
        Ok(zone) => zone,
        Err(error) => return refused(inner, auth.account, character, &error).into_response(),
    };
    let content = inner.content.snapshot();
    match select_character_response(&content, character, &zone) {
        Ok(response) => {
            tracing::info!(
                account_id,
                character_id = character.0,
                zone_id = zone.zone.0,
                channel = zone.channel,
                "character selected"
            );
            success(&response)
        }
        Err(refusal) => refusal.into_response(),
    }
}

/// The refusal of a selection World did not admit.
fn refused(
    inner: &Inner,
    account: AccountId,
    character: CharacterId,
    error: &GatewayError,
) -> Refusal {
    let (account_id, character_id) = (account.0, character.0);
    match error {
        GatewayError::SessionRejected => {
            tracing::info!(account_id, %error, "selection refused");
            Refusal::NOT_LOGGED_IN
        }
        GatewayError::Punished => {
            tracing::info!(account_id, character_id, %error, "selection refused");
            Refusal::PUNISHED
        }
        // Only a forged ticket names a character of another account.
        GatewayError::CharacterNotOwned => {
            tracing::warn!(account_id, character_id, %error, "selection refused");
            Refusal::CHARACTER_NOT_FOUND
        }
        // No open channel serves the character's zone: it cannot enter.
        GatewayError::ZoneNotServed => {
            tracing::warn!(account_id, character_id, %error, "selection refused");
            Refusal::ZONE_UNAVAILABLE
        }
        GatewayError::ChannelsFull => {
            tracing::info!(account_id, character_id, %error, "selection refused");
            Refusal::ZONE_FULL
        }
        GatewayError::Unavailable => {
            if let Some(repeats) = inner.refusal_line("select_unavailable") {
                tracing::error!(
                    account_id,
                    character_id,
                    repeats,
                    "selection refused: world unavailable"
                );
            }
            Refusal::SERVER_ERROR
        }
    }
}

/// The answer for the channel World picked; a ticket the client cannot use (a zone the content
/// does not define, an IPv6 address, a port whose TCP port would overflow) is a server error.
///
/// # Errors
/// [`Refusal::SERVER_ERROR`] for such a ticket (logged).
pub fn select_character_response(
    content: &Content,
    character: CharacterId,
    zone: &ZoneTicket,
) -> Result<SelectCharacterResponse, Refusal> {
    let server_error = |what: &'static str| {
        tracing::error!(
            character_id = character.0,
            zone_id = zone.zone.0,
            what,
            "selected zone cannot be sent to the client"
        );
        Refusal::SERVER_ERROR
    };
    let definition = content
        .zones
        .definition(zone.zone)
        .ok_or_else(|| server_error("zone not in the content"))?;
    let level = content
        .zones
        .default_level(zone.zone)
        .and_then(|level| level.level_path.rsplit('/').next())
        .filter(|package| !package.is_empty())
        .ok_or_else(|| server_error("zone without a default level"))?;
    let IpAddr::V4(address) = zone.zone_ip else {
        return Err(server_error("zone endpoint is not IPv4"));
    };
    let tcp_port = i64::from(zone.zone_port).checked_add(facts::TCP_PORT_OFFSET);
    if zone.zone_port == 0 || tcp_port.is_none_or(|port| port > i64::from(u16::MAX)) {
        return Err(server_error("zone port out of range"));
    }
    let character_id =
        i32::try_from(character.0).map_err(|_| server_error("character id out of range"))?;
    let zone_name = format!("{} {}", definition.zone_name, zone.channel);
    Ok(SelectCharacterResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        character_id,
        message: format!(
            "{}{zone_name}{}",
            facts::HTTP_SELECT_CHARACTER_MESSAGE_PREFIX,
            facts::HTTP_SELECT_CHARACTER_MESSAGE_SUFFIX
        ),
        zone_number: zone.wire_zone.0,
        zone_name,
        zone_address: address.to_string(),
        zone_port: i32::from(zone.zone_port),
        zone_level: level.to_owned(),
    })
}
