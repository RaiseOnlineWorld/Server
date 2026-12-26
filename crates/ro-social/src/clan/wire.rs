//! The JSON of the clan socket. Key names are those of the recorded official sockets
//! (`catalog/socketio/events.toml`). A recorded key whose meaning is not known is left out (R-PROTO-1).

use ro_protocol::facts;
use ro_protocol::socketio::{
    CreateClan, HandshakeLoginCharacter, JoinClan, QuitClan, UpdateMember,
};
use serde_json::{Value, json};

use super::service::{ClanAct, ClanForm, ClanMemberView, ClanRole, ClanView};
use crate::actor::ClanCharacter;

/// The `character` object of `handshake_login`, the struct the catalog generates for it (G-P6-07; key
/// names and order as captured, prototype docs/auxiliary-sockets.md 6.2; `loyalty` is a decimal string
/// there).
pub(super) fn character(c: &ClanCharacter, clan: Option<&ClanView>) -> HandshakeLoginCharacter {
    HandshakeLoginCharacter {
        id: c.id,
        user_id: c.user_id,
        name: c.name.clone(),
        level: c.level,
        loyalty: c.loyalty.to_string(),
        loyalty_monthly: c.loyalty_monthly,
        clan_id: clan.map_or(c.clan_id, |clan| clan.id),
        nation: c.nation,
        class: c.class,
        race: c.race,
        awake_level: c.awake_level,
        // The state on the party board: none here, and a `party-message` follows when the character has
        // an entry (`companions::Seat::tell_state`).
        seek_open: facts::SOCKETIO_CLAN_HANDSHAKE_LOGIN_SEEK_OPEN,
        // Set by the handshake for the nation's king only (`guessed`, catalog key `is_king`).
        is_king: None,
    }
}

/// The `clan` object of `handshake_login` and of the message to a removed member.
///
/// Left out, their meaning is not known: `symbol_version`, `status`, `ranking`, `points`, `requirements`,
/// `member_slot`, `attack`, `shield`, `guild_boss`, `guild_status`, `guild_activity`, `dungeon_at`,
/// `updated_at`, `premium_type`, `premium_time`, `premium_end_at`, `premium_bonuses`; and those of the
/// buildings, which come with them: `is_premium`, `active_buffs`, `passives`, `features`. `total_price` is
/// read as the gold (`guessed`).
pub(super) fn clan(clan: &ClanView) -> Value {
    let leader = clan.members.iter().find(|m| m.role == ClanRole::Leader);
    json!({
        "id": clan.id,
        "name": clan.name,
        "nation": clan.nation,
        "flag": clan.flag,
        "symbol": clan.symbol.to_string(),
        "description": clan.description,
        "created_at": clan.created_at,
        "leader": leader.map(|m| m.character),
        "leader_name": leader.map(|m| m.name.as_str()),
        "parent_id": clan.parent.unwrap_or(0),
        "grade": clan.grade,
        "cape_skin_id": clan.cape.unwrap_or(0),
        "application_type": clan.application_type,
        "min_level": clan.minimum_level,
        "min_point": clan.minimum_points,
        "max_member": clan.base_member_limit,
        "imax_member": clan.member_limit,
        "total_member": clan.members.len(),
        "total_bp": clan.balances.battle_points.to_string(),
        "total_cash": clan.balances.cash.to_string(),
        "total_price": clan.balances.gold.to_string(),
        "total_action_point": clan.balances.action_points.to_string(),
    })
}

/// The rows of `get-members`. Left out: `id` (the number of a row we do not have), `loyalty` (the clans'
/// owner does not keep it), `is_free`, `attack` and `last_login_str` (their meaning is not known).
pub(super) fn members(clan: &ClanView) -> Vec<Value> {
    let row = |m: &ClanMemberView| {
        json!({
            "character_id": m.character,
            "name": m.name,
            "class": m.class,
            "level": m.level,
            "awakelevel": m.awake_level,
            "nation": clan.nation,
            "nclan_id": clan.id,
            "role": m.role.code(),
            "is_online": i32::from(m.is_online),
            "created_at": m.joined_at,
            "last_login": m.last_login,
            "donated_bp": m.donated.battle_points.to_string(),
            "donated_gold": m.donated.gold.to_string(),
            "donated_cash": m.donated.cash.to_string(),
            "donated_action_point": m.donated.action_points.to_string(),
        })
    };
    clan.members.iter().map(row).collect()
}

/// The form in `create-clan`; `None` when a number is none or out of its range.
pub(super) fn form(request: CreateClan) -> Option<ClanAct> {
    Some(ClanAct::Create(ClanForm {
        symbol: i32::try_from(request.symbol.as_i64()?).ok()?,
        application_type: i16::try_from(request.application_type.as_i64()?).ok()?,
        minimum_level: i32::try_from(request.minimum_level.as_i64()?).ok()?,
        minimum_points: request.minimum_points.as_i64()?,
        name: request.clan_name,
        description: request.description,
    }))
}

/// `join-clan`: an application, an answer to one, or an accepted invitation; `None` for none of them.
pub(super) fn join(request: &JoinClan) -> Option<ClanAct> {
    if let Some(hash) = &request.hash {
        return Some(ClanAct::AcceptInvite(hash.parse().ok()?));
    }
    if let Some(who) = &request.request_id {
        let accept = match request.kind.as_deref()? {
            "accept" => true,
            "decline" => false,
            _ => return None,
        };
        let character = who.as_i64()?;
        return Some(ClanAct::AnswerApplication { character, accept });
    }
    Some(ClanAct::Join(request.clan_id.as_ref()?.as_i64()?))
}

/// `quit-clan`: without a kind the sender leaves; `None` for a kind that is not known.
pub(super) fn quit(request: &QuitClan) -> Option<ClanAct> {
    match request.kind.as_deref() {
        None => Some(ClanAct::Leave),
        Some("kick") => Some(ClanAct::Kick(request.character_id.as_ref()?.as_i64()?)),
        Some(_) => None,
    }
}

/// The change in `update-member`; `None` for a number that is no rank.
pub(super) fn new_role(request: &UpdateMember) -> Option<ClanAct> {
    Some(ClanAct::SetRole {
        character: request.character_id.as_i64()?,
        role: ClanRole::from_code(request.role.as_i64()?)?,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod tests {
    use super::*;

    /// G-P6-07: the generated struct writes the 12 captured keys in the captured order, with the
    /// captured types (`loyalty` a decimal string), and the clan's id wins over the directory's.
    #[test]
    fn the_handshake_character_writes_the_captured_keys_in_order() {
        let character = ClanCharacter {
            id: 41,
            user_id: 77,
            name: "Tester".to_owned(),
            level: 12,
            loyalty: 9_000_000_000,
            loyalty_monthly: 6,
            clan_id: -1,
            nation: 1,
            class: 101,
            race: 2,
            awake_level: 3,
        };
        let text = serde_json::to_string(&super::character(&character, None)).unwrap();
        assert_eq!(
            text,
            r#"{"id":41,"user_id":77,"name":"Tester","level":12,"loyalty":"9000000000","loyaltymonthly":6,"nclan_id":-1,"nation":1,"class":101,"race":2,"awakelevel":3,"seek_open":0}"#
        );
        // The whole handshake carries the object as it is.
        let message =
            ro_protocol::socketio::HandshakeLogin::new(super::character(&character, None), None);
        let value = serde_json::to_value(&message).unwrap();
        assert_eq!(value["character"]["loyalty"], "9000000000");
        assert_eq!(
            value["character"].as_object().map(serde_json::Map::len),
            Some(12)
        );
        assert_eq!(value["clan"], Value::Null);
    }

    #[test]
    fn a_form_with_a_number_that_does_not_fit_is_none() {
        let request = |level: &str| -> CreateClan {
            serde_json::from_value(json!({
                "name": "Bears", "symbol": 3, "description": "we", "application_type": "1",
                "min_point": 5, "min_level": level,
            }))
            .unwrap()
        };
        let Some(ClanAct::Create(filled)) = form(request("10")) else {
            panic!("a whole form");
        };
        assert_eq!((filled.minimum_level, filled.minimum_points), (10, 5));
        assert_eq!((filled.symbol, filled.application_type), (3, 1));
        for level in ["", "ten", "2147483648"] {
            assert_eq!(form(request(level)), None, "{level:?}");
        }
    }

    #[test]
    fn a_join_is_one_of_three_things() {
        let read = |payload| join(&serde_json::from_value(payload).unwrap());
        assert_eq!(read(json!({"id": "12"})), Some(ClanAct::Join(12)));
        assert_eq!(read(json!({"hash": "7"})), Some(ClanAct::AcceptInvite(7)));
        assert_eq!(read(json!({"hash": "ab7"})), None);
        for (kind, accept) in [("accept", true), ("decline", false)] {
            let answer = ClanAct::AnswerApplication {
                character: 9,
                accept,
            };
            let payload = json!({"request_id": "9", "type": kind});
            assert_eq!(read(payload), Some(answer));
        }
        assert_eq!(read(json!({"request_id": "9", "type": "maybe"})), None);
        assert_eq!(read(json!({"request_id": "9"})), None);
        assert_eq!(read(json!({})), None);
    }

    #[test]
    fn only_the_three_ranks_are_ranks() {
        let request = |role: i64| -> UpdateMember {
            serde_json::from_value(json!({"character_id": "7", "role": role})).unwrap()
        };
        for (code, role) in [
            (50, ClanRole::Leader),
            (5, ClanRole::Assistant),
            (0, ClanRole::Member),
        ] {
            let expected = ClanAct::SetRole { character: 7, role };
            assert_eq!(new_role(&request(code)), Some(expected));
        }
        assert_eq!(new_role(&request(1)), None);
        assert_eq!(new_role(&request(-50)), None);
    }

    /// A kick without a member is no way to leave.
    #[test]
    fn a_kick_names_a_member() {
        let read = |payload| quit(&serde_json::from_value(payload).unwrap());
        assert_eq!(read(json!({})), Some(ClanAct::Leave));
        assert_eq!(
            read(json!({"type": "kick", "character_id": 9})),
            Some(ClanAct::Kick(9))
        );
        assert_eq!(read(json!({"type": "kick"})), None);
        assert_eq!(read(json!({"type": "leave"})), None);
    }
}
