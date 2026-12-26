//! `GET|POST /characters`: the characters of the session's account on this server, each with its
//! character ticket (the `ticket` of `/select-character`): the 13 claims of the session token, then
//! the character's 6 (catalog `CharacterTicketClaims`, K123). Like the official ticket, it is issued
//! now: its `iat` is the time of the list and its `exp` that plus the session lifetime (the official
//! tickets were stamped 2 and 3 s after their session tokens). The `world_route` claim is the route
//! stored for the character's instance, drawn when there is none for its current zone.
//!
//! Phase 1 has no clans (`Clan` is `http.characters.no_clan`). `items` lists the character's worn
//! items (`itemNum`, `slotNumber`) in slot order (Phase 3 Task 22, G-P1-30; the official entries
//! carry 12 of them, prototype `logs/server_fullproxy2.log:175`). `ZoneName` is the zone's name with
//! the number of the
//! channel the login will pick when the list can tell: the character's stored channel (K127) while
//! it is open, else the first (official form; the channel rule is guessed,
//! docs/phase-2/guessed-values.md, Task 17 review N-4).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_content::Content;
use ro_db::CharacterRow;
use ro_protocol::facts;
use ro_protocol::http::{CharacterListEntry, CharactersResponse, Endpoint, EquippedItem, HttpBody};
use ro_util::ZoneId;

use super::{Authenticated, Peer, authenticate, peer_ip, request_body, success};
use crate::error::Refusal;
use crate::jwt::CharacterTicketClaims;
use crate::state::{Inner, LoginState};

/// Nation of an account that has no character yet (`Nation` 0; prototype
/// `server/components/character-creation.js:35-37`, guessed).
const NATION_NOT_CHOSEN: i32 = 0;

/// Channel number of the `ZoneName` suffix when the character's stored channel is not open (or it
/// has none). The official list writes the zone name and a channel number (`Lunaskar Kingdom 1`,
/// prototype `logs/server_fullproxy2.log:175`; `DeathValley 1`, `server_fullproxy3.log:175`).
const FIRST_CHANNEL: u16 = 1;

/// The channel of a character's `ZoneName` suffix: its stored channel (K127) while that channel is
/// open, else [`FIRST_CHANNEL`] (guessed: the channel the login will pick, Task 17 review N-4).
fn listed_channel(row: &CharacterRow, open: &[(ZoneId, u16)]) -> u16 {
    row.channel
        .filter(|channel| open.contains(&(ZoneId(row.zone_id), *channel)))
        .unwrap_or(FIRST_CHANNEL)
}

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    let server_id = match request_body(inner, Endpoint::Characters, body) {
        // GET carries no body: the list of this server.
        Ok(None) => inner.server_id,
        Ok(Some(HttpBody::CharactersRequest(request))) => {
            match request
                .server_id
                .as_i64()
                .and_then(|id| i32::try_from(id).ok())
            {
                Some(id) => id,
                None => return Refusal::BAD_REQUEST.into_response(),
            }
        }
        Ok(Some(_)) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let auth = match authenticate(inner, &headers, peer_ip(&peer)).await {
        Ok(auth) => auth,
        Err(refusal) => return refusal.into_response(),
    };
    if server_id != inner.server_id {
        tracing::info!(server_id, "character list of an unknown server refused");
        return Refusal::BAD_REQUEST.into_response();
    }
    match list(inner, &auth).await {
        Ok(response) => success(&response),
        Err(refusal) => refusal.into_response(),
    }
}

async fn list(inner: &Inner, auth: &Authenticated) -> Result<CharactersResponse, Refusal> {
    let rows = inner.characters.list(auth.account).await.map_err(|error| {
        tracing::error!(account_id = auth.account.0, %error, "character list failed");
        Refusal::SERVER_ERROR
    })?;
    let content = inner.content.snapshot();
    // World is asked only when a character was last seen on a channel other than the first.
    let open = if rows
        .iter()
        .any(|row| row.channel.is_some_and(|c| c != FIRST_CHANNEL))
    {
        inner.gateway.open_channels().await.map_err(|error| {
            tracing::error!(account_id = auth.account.0, %error, "open channels not known");
            Refusal::SERVER_ERROR
        })?
    } else {
        Vec::new()
    };
    let equipped = inner
        .characters
        .equipped_items(auth.account)
        .await
        .map_err(|error| {
            tracing::error!(account_id = auth.account.0, %error, "equipped items failed");
            Refusal::SERVER_ERROR
        })?;
    let mut characters = Vec::with_capacity(rows.len());
    for row in &rows {
        let route = world_route(inner, row).await?;
        let channel = listed_channel(row, &open);
        let mut listed = entry(inner, auth, &content, row, route, channel)?;
        listed.equipped_items = equipped
            .iter()
            .filter(|item| item.character == row.id)
            .map(|item| EquippedItem {
                item_num: item.item_id,
                slot_number: item.slot_number,
            })
            .collect();
        characters.push(listed);
    }
    // Every character has the account's nation (character_account_id_nation_fkey).
    let nation = rows.first().map_or(NATION_NOT_CHOSEN, |row| row.nation);
    tracing::debug!(
        account_id = auth.account.0,
        characters = characters.len(),
        "character list"
    );
    Ok(CharactersResponse {
        outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
        nation,
        characters,
    })
}

/// The character's stored world route, or a fresh one stored for its instance.
async fn world_route(inner: &Inner, row: &CharacterRow) -> Result<String, Refusal> {
    let Some(fresh) = inner.fresh_world_route() else {
        tracing::error!("http.token.world_route_bytes is not a byte count");
        return Err(Refusal::SERVER_ERROR);
    };
    inner
        .characters
        .world_route(row.id, &fresh)
        .await
        .map_err(|error| {
            tracing::error!(character_id = row.id.0, %error, "world route not stored");
            Refusal::SERVER_ERROR
        })
}

/// A stored id as the wire's i32.
fn wire_id(what: &'static str, id: i64) -> Result<i32, Refusal> {
    i32::try_from(id).map_err(|_| {
        tracing::error!(what, id, "id out of the wire range");
        Refusal::SERVER_ERROR
    })
}

/// Upper-case hexadecimal of the morph sliders (catalog `MorfArray`).
fn morph_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02X}");
    }
    text
}

fn entry(
    inner: &Inner,
    auth: &Authenticated,
    content: &Content,
    row: &CharacterRow,
    world_route: String,
    channel: u16,
) -> Result<CharacterListEntry, Refusal> {
    let Some(zone) = content.zones.definition(ZoneId(row.zone_id)) else {
        tracing::error!(
            character_id = row.id.0,
            zone_id = row.zone_id,
            "character saved in a zone the content does not define"
        );
        return Err(Refusal::SERVER_ERROR);
    };
    let no_clan =
        i32::try_from(facts::HTTP_CHARACTERS_NO_CLAN).map_err(|_| Refusal::SERVER_ERROR)?;
    let character_id = wire_id("character", row.id.0)?;
    let s = auth.claims.clone();
    let iat = inner.now_s();
    let ttl = i64::try_from(inner.session_ttl_s).unwrap_or(i64::MAX);
    let ticket = CharacterTicketClaims {
        user_id: s.user_id,
        username: s.username,
        email: s.email,
        ip: s.ip,
        security: s.security,
        motherboard: s.motherboard,
        is_login: s.is_login,
        mobile_login: s.mobile_login,
        session_key: s.session_key,
        sub: s.sub,
        preferred_username: s.preferred_username,
        exp: iat.saturating_add(ttl),
        iat,
        clan_id: no_clan,
        character_id,
        level: row.level,
        zone_id: row.zone_id,
        server_id: inner.server_id,
        world_route,
    };
    let ticket = inner.keys.sign(&ticket).map_err(|error| {
        tracing::error!(%error, "character ticket could not be signed");
        Refusal::SERVER_ERROR
    })?;
    let a = &row.appearance;
    Ok(CharacterListEntry {
        character_id,
        user_id: wire_id("account", row.account.0)?,
        name: row.name.clone(),
        player_class: row.class,
        nation: row.nation,
        race: row.race,
        level: row.level,
        zone: row.zone_id,
        skin_color_index: i32::from(a.skin_color_index),
        eye_index: i32::from(a.eye_index),
        // 0..=i32::MAX on the wire (catalog range); a larger stored value is capped.
        loyalty: i32::try_from(row.loyalty.clamp(0, i64::from(i32::MAX))).unwrap_or(i32::MAX),
        hair_index: i32::from(a.hair_index),
        hair_rgb: a.hair_color,
        lip_outline_rgb: a.lip_edge_color,
        lip_center_rgb: a.lip_center_color,
        eye_shadow_rgb: a.eye_shadow_color,
        eye_lash_rgb: a.eyelash_color,
        morph_hex: morph_hex(&a.morph_array),
        head_tattoo_image_index: i32::from(a.head_tattoo_image_index),
        tattoo_rgb: a.tattoo_color,
        eye_rgb: a.eye_color,
        mask_scalar: i32::from(a.mask_scalar),
        fade_distance: i32::from(a.fade_distance),
        clan_id: no_clan,
        zone_name: format!("{} {channel}", zone.zone_name),
        // Filled by the caller from the account's worn items.
        equipped_items: Vec::new(),
        ticket,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morph_is_upper_case_hex() {
        assert_eq!(morph_hex(&[0x00, 0xAB, 0x7f]), "00AB7F");
    }
}
