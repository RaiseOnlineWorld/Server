//! `POST /create-character`: a new character of the session's account on this server.
//!
//! The request is read leniently (R-PROTO-7: `serverId`, `nation` and `classid` as a number or a
//! decimal string, catalog `string_or_number`, guessed) into a [`CreateRequest`]; a value outside its
//! type (a race id above 255, an index outside `i16`, a `MorfArray` that is not 123 bytes of hex) is
//! refused like a value the content does not allow. The checks and the level-1 values are Task 20's
//! (`ro_content::creation`: name K97, combination, appearance K105, Kurian K45, start template K98
//! O-2 / K101); the name's uniqueness (K68), the account's nation and the free slot are the
//! repository's. Every refusal is the official envelope with our English text (user decision
//! 2026-12-09, `http.refusal.character_*`, guessed).

use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use ro_content::creation::{CreateRejection, CreateRequest, initial_character};
use ro_content::{CharacterClass, Nation, Race};
use ro_db::{Appearance, CreateCharacterError, MORPH_ARRAY_LEN};
use ro_protocol::facts;
use ro_protocol::http::{
    CreateCharacterRequest, CreateCharacterResponse, Endpoint, HttpBody, StringOrNumber,
};

use super::{Authenticated, Peer, authenticate, peer_ip, request_body, success};
use crate::error::Refusal;
use crate::state::{Inner, LoginState};

pub(crate) async fn handle(
    State(state): State<LoginState>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let inner = state.inner();
    let request = match request_body(inner, Endpoint::CreateCharacter, body) {
        Ok(Some(HttpBody::CreateCharacterRequest(request))) => request,
        Ok(_) => return Refusal::BAD_REQUEST.into_response(),
        Err(refusal) => return refusal.into_response(),
    };
    let auth = match authenticate(inner, &headers, peer_ip(&peer)).await {
        Ok(auth) => auth,
        Err(refusal) => return refusal.into_response(),
    };
    let server_id = request
        .server_id
        .as_i64()
        .and_then(|id| i32::try_from(id).ok());
    if server_id != Some(inner.server_id) {
        tracing::info!(
            account_id = auth.account.0,
            "character creation on an unknown server refused"
        );
        return Refusal::BAD_REQUEST.into_response();
    }
    match create(inner, &auth, &request).await {
        Ok(()) => success(&CreateCharacterResponse {
            outcome: facts::HTTP_OUTCOME_SUCCESS.to_owned(),
            message: facts::HTTP_CREATE_CHARACTER_MESSAGE.to_owned(),
        }),
        Err(refusal) => refusal.into_response(),
    }
}

async fn create(
    inner: &Inner,
    auth: &Authenticated,
    request: &CreateCharacterRequest,
) -> Result<(), Refusal> {
    let account_id = auth.account.0;
    let Some(choice) = creation_request(request) else {
        tracing::info!(
            account_id,
            "character creation refused: a value outside its type"
        );
        return Err(Refusal::CHARACTER_NOT_CREATABLE);
    };
    let content = inner.content.snapshot();
    let new = inner
        .with_rng(|rng| initial_character(auth.account, &choice, &content, rng))
        .map_err(|rejection| {
            tracing::info!(account_id, %rejection, "character creation refused");
            match rejection {
                CreateRejection::NameInvalid | CreateRejection::NameTooLong => {
                    Refusal::CHARACTER_NAME_INVALID
                }
                CreateRejection::ComboNotAllowed
                | CreateRejection::AppearanceOutOfRange { .. }
                | CreateRejection::ClassNotCreatable => Refusal::CHARACTER_NOT_CREATABLE,
            }
        })?;
    let row = inner
        .characters
        .create(&new)
        .await
        .map_err(|error| match error {
            CreateCharacterError::NameTaken => {
                tracing::info!(account_id, "character name taken");
                Refusal::CHARACTER_NAME_TAKEN
            }
            CreateCharacterError::SlotTaken => {
                tracing::info!(account_id, "character creation refused: no free slot");
                Refusal::CHARACTER_SLOTS_FULL
            }
            CreateCharacterError::NationMismatch => {
                tracing::info!(
                    account_id,
                    "character creation refused: the account has the other nation"
                );
                Refusal::CHARACTER_NATION_MISMATCH
            }
            CreateCharacterError::InvalidName => {
                tracing::info!(account_id, "character creation refused: name");
                Refusal::CHARACTER_NAME_INVALID
            }
            // The checks of Task 20 passed, so the content or a check disagrees with the table.
            CreateCharacterError::InvalidValue(field) => {
                tracing::error!(
                    account_id,
                    field,
                    "new character refused by the table checks"
                );
                Refusal::SERVER_ERROR
            }
            CreateCharacterError::AccountMissing => {
                tracing::warn!(account_id, "character creation for a missing account");
                Refusal::NOT_LOGGED_IN
            }
            CreateCharacterError::Db(error) => {
                tracing::error!(account_id, %error, "character creation failed");
                Refusal::SERVER_ERROR
            }
        })?;
    tracing::info!(
        account_id,
        character_id = row.id.0,
        name = %row.name,
        class = row.class,
        guessed = ?new.guessed_fields,
        "character created"
    );
    Ok(())
}

/// A lenient id as a byte (`nation`, `classid`).
fn byte_id(id: &StringOrNumber) -> Option<u8> {
    id.as_i64().and_then(|id| u8::try_from(id).ok())
}

/// The request in its validated form; `None` for a value outside its type.
fn creation_request(r: &CreateCharacterRequest) -> Option<CreateRequest> {
    let nation = Nation::try_from(byte_id(&r.nation)?).ok()?;
    let character_class = CharacterClass::try_from(byte_id(&r.class_choice)?).ok()?;
    let race = Race::try_from(u8::try_from(r.race).ok()?).ok()?;
    let index = |value: i32| i16::try_from(value).ok();
    Some(CreateRequest {
        name: r.name.clone(),
        nation,
        race,
        character_class,
        appearance: Appearance {
            skin_color_index: index(r.skin_color_index)?,
            eye_index: index(r.eye_index)?,
            hair_index: index(r.hair_index)?,
            hair_color: r.hair_rgb,
            eye_color: r.eye_rgb,
            lip_edge_color: r.lip_outline_rgb,
            lip_center_color: r.lip_center_rgb,
            eye_shadow_color: r.eye_shadow_rgb,
            eyelash_color: r.eye_lash_rgb,
            head_tattoo_image_index: index(r.head_tattoo_image_index)?,
            tattoo_color: r.tattoo_rgb,
            mask_scalar: index(r.mask_scalar)?,
            fade_distance: index(r.fade_distance)?,
            morph_array: morph_bytes(&r.morph_hex)?,
        },
    })
}

/// The morph sliders of `MorfArray`: exactly [`MORPH_ARRAY_LEN`] bytes as hexadecimal, either case
/// (catalog `CreateCharacterRequest.morph_hex`: 246 characters in the recorded request).
fn morph_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() != MORPH_ARRAY_LEN.checked_mul(2)? {
        return None;
    }
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    pairs
        .iter()
        .map(|[high, low]| Some((nibble(*high)? << 4) | nibble(*low)?))
        .collect()
}

fn nibble(digit: u8) -> Option<u8> {
    char::from(digit)
        .to_digit(16)
        .and_then(|value| u8::try_from(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morph_hex_is_123_bytes_of_hex_in_either_case() {
        let upper = "0A".repeat(MORPH_ARRAY_LEN);
        assert_eq!(morph_bytes(&upper), Some(vec![0x0a; MORPH_ARRAY_LEN]));
        assert_eq!(
            morph_bytes(&"fF".repeat(MORPH_ARRAY_LEN)),
            Some(vec![0xff; MORPH_ARRAY_LEN])
        );
        for bad in [
            "00".repeat(MORPH_ARRAY_LEN - 1),
            "00".repeat(MORPH_ARRAY_LEN + 1),
            format!("+a{}", "00".repeat(MORPH_ARRAY_LEN - 1)),
            format!("ü{}", "0".repeat(MORPH_ARRAY_LEN * 2 - 2)),
            "g0".repeat(MORPH_ARRAY_LEN),
        ] {
            assert_eq!(morph_bytes(&bad), None, "{bad}");
        }
    }
}
