//! The records of the party (R-PROTO-6; `docs/phase-6/re-party.md`, R1 and R2). The party itself comes
//! to a client as calls on its own `MMOPlayerState_C`; who is in one as s2c 0x27/0x06 to everyone who
//! sees the player; the member frames' health and mana as s2c 0x08; the chat window's lines as s2c
//! 0x27/0x15.
//!
//! | what happened | to whom | record |
//! |---|---|---|
//! | a player is invited | the player | `ClinetStatePartyInvite` |
//! | an invite is declined | the inviter | line 1 |
//! | a player joins | the members; the player itself the whole roster | `ClinetSendInsertPartFrame` / `ClinetSendPartFrame` |
//! | a member leaves, is kicked, is lost | the members | `ClinetRemovePartFrame`, line 3, 2, 5 |
//! | the leader changes | the members | `ClinetSendPartFrame` (the only record that names the leader) |
//! | a level changes | the members | `ClinetSendPlayerLevel` |
//! | a name or class changes | the members | `ClinetRemovePartFrame`, then `ClinetSendInsertPartFrame` |
//! | the party is disbanded | the members | `ClinetRemovePartFrame` per member, line 6 |
//!
//! **Observed** (capture `full-proxy-20261206-190608`, frames 21937 to 22787: the player invites another,
//! who accepts): the roster of both members, the leader first, each with its replication id; s2c 0x27/0x06
//! of both; the other member's s2c 0x08/0x03 later. **No** chat line came with the invite or the join, so
//! none is sent for them, although the client has the types 0 and 4.
//!
//! `guessed`: the other lines, their text (the concerned player's name: the parameter is called `Name`
//! and the client has a template per type) and their two type bytes; the roster sent again on a new
//! leader.

use super::{PartyCause, PartyInvite, PartyMember, PartyTag, PartyView, PartyVitals};
use crate::player::Player;
use ro_net_tcp::Framing;
use ro_protocol::enums::{ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType};
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::MmoPartyFrame;
use ro_protocol::tcp::{
    PartyMemberHpUpdate, PartyMemberMpUpdate, PartyMembershipSet, WriteLogFromServer,
};
use ro_protocol::{FString, TcpMessage, constants};

/// `PlayerPartId` of a player in no party (the client tests `> -1`).
pub const NO_PARTY: i32 = -1;

/// `MMOPartyFrame.RepID` of a member the viewer does not see.
pub const NOT_SEEN: i64 = 0;

/// Frame kind of s2c 0x27/0x06 (observed: plain).
const FRAMING_MEMBERSHIP: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBERSHIP_SET);

/// Frame kind of s2c 0x27/0x30 (`guessed`: like 0x27/0x06).
const FRAMING_SEEKING: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_SEEKING_SET);

/// Frame kind of s2c 0x27/0x31 (`guessed`: like 0x27/0x06).
const FRAMING_TARGET: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_TARGET_SET);

/// The catalog frame kind (K94 P3) of the party records no other writer sends.
pub(crate) fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::PartyMembershipSet(_) => Some(FRAMING_MEMBERSHIP),
        TcpMessage::PartySeekingSet(_) => Some(FRAMING_SEEKING),
        TcpMessage::PartyTargetSet(_) => Some(FRAMING_TARGET),
        _ => None,
    }
}

/// A party call on the player's own PlayerState.
#[derive(Debug, Clone, PartialEq)]
pub enum PartyCall {
    /// The invite popup.
    Invite(ps::ClinetStatePartyInviteParams),
    /// The whole party.
    Roster(ps::ClinetSendPartFrameParams),
    /// One member more.
    Insert(Box<ps::ClinetSendInsertPartFrameParams>),
    /// One member less.
    Remove(ps::ClinetRemovePartFrameParams),
    /// A member's level and awakening level.
    Level(ps::ClinetSendPlayerLevelParams),
    /// The buffs running on a member, for its icons on the party list (Phase 6 Task 7).
    DepotAll(ps::ClientSyncAllPartySkillDepotParams),
    /// One buff more on a member's icons.
    Depot(ps::ClientSyncPartySkillDepotParams),
    /// The damage meter (Phase 6 Task 9, [`super::meter::sync`]).
    Meter(Box<ps::ClientSyncDpsMeterParams>),
}

/// `Client_SyncAllPartySkillDepot`: the skills of the buffs running on the member `player_id` (its character
/// id, RE batch 15).
pub fn depot_all(player_id: i32, skills: Vec<i32>) -> PartyCall {
    PartyCall::DepotAll(ps::ClientSyncAllPartySkillDepotParams {
        sync_player_id: Some(player_id),
        sync_skill_ids: Some(skills),
    })
}

/// `Client_SyncPartySkillDepot`: the buff of `skill` on the member `player_id` is shown (`removed` false) or
/// gone (true; RE batch 15).
pub fn depot(player_id: i32, skill: i32, removed: bool) -> PartyCall {
    PartyCall::Depot(ps::ClientSyncPartySkillDepotParams {
        sync_player_id: Some(player_id),
        sync_skill_id: Some(skill),
        sync_is_removed: removed,
    })
}

/// The popup of `invite`. The integer the client calls `UserId` is the party id: it is kept as
/// `InvitePartID` (`0x14551A010`) and comes back with the answer.
pub fn invite(invite: &PartyInvite) -> PartyCall {
    PartyCall::Invite(ps::ClinetStatePartyInviteParams {
        leader_name: Some(FString::new(&invite.leader_name)),
        user_id: Some(invite.party.0),
    })
}

/// `ClinetPartyInviteUI(Name)` of `invite`: the name of the player that invites (`guessed`, from the
/// parameter's name). **Nothing sends it:** the popup of an invite is [`invite`]'s `ClinetStatePartyInvite`,
/// and when the official server sends this record is not known (R17, `docs/phase-5/re-peer-answers.md`).
pub fn invite_ui(invite: &PartyInvite) -> social::ClinetPartyInviteUiParams {
    social::ClinetPartyInviteUiParams {
        name: Some(FString::new(&invite.leader_name)),
    }
}

/// The frame of `member`; `rep_id` is the replication id of its pawn for the viewer ([`NOT_SEEN`]
/// where the viewer does not see it).
pub fn frame(member: &PartyMember, rep_id: i64) -> MmoPartyFrame {
    MmoPartyFrame {
        player_name: FString::new(&member.name),
        player_id: member.player_id,
        player_class: i32::from(member.class),
        player_level: i32::from(member.level),
        max_hp: member.vitals.max_hp,
        hp: member.vitals.hp,
        max_mp: member.vitals.max_mp,
        mp: member.vitals.mp,
        rep_id,
        need_equip_repair: member.vitals.needs_equipment_repair,
        need_weapon_repair: member.vitals.needs_weapon_repair,
        player_awake_level: i32::from(member.awake_level),
    }
}

/// The whole party for one viewer; `rep_id` as in [`frame`].
pub fn roster(view: &PartyView, rep_id: impl Fn(&PartyMember) -> i64) -> PartyCall {
    PartyCall::Roster(ps::ClinetSendPartFrameParams {
        party_id: Some(view.id.0),
        // The leader is always a member; 0 is not sent and names nobody.
        leader_id: view.member(view.leader).map(|leader| leader.player_id),
        party_frame: Some(
            view.members
                .iter()
                .map(|member| frame(member, rep_id(member)))
                .collect(),
        ),
    })
}

/// `member` joins the frames of the party `view`.
pub fn insert(view: &PartyView, member: &PartyMember, rep_id: i64) -> PartyCall {
    PartyCall::Insert(Box::new(ps::ClinetSendInsertPartFrameParams {
        party_id: Some(view.id.0),
        party_frame: Some(frame(member, rep_id)),
    }))
}

/// `member` leaves the frames.
pub fn remove(member: &PartyMember) -> PartyCall {
    PartyCall::Remove(ps::ClinetRemovePartFrameParams {
        id: Some(member.player_id),
    })
}

/// The new level and awakening level of `member`.
pub fn level(member: &PartyMember) -> PartyCall {
    PartyCall::Level(ps::ClinetSendPlayerLevelParams {
        id: Some(member.player_id),
        new_player_lvel: Some(member.level),
        new_player_awake_lvel: Some(member.awake_level),
    })
}

/// What a viewer that has the frames of `old` is sent to have those of `new`, after the change `cause`
/// of `who`.
pub fn changes(
    old: &PartyView,
    new: &PartyView,
    cause: PartyCause,
    who: ro_util::CharacterId,
    rep_id: impl Fn(&PartyMember) -> i64,
) -> Vec<PartyCall> {
    if old.leader != new.leader {
        // The roster holds the change itself as well; a member that left is taken out first, as the
        // client is not known to clear its frames on a roster.
        return old
            .members
            .iter()
            .filter(|member| !new.holds(member.character))
            .map(remove)
            .chain([roster(new, rep_id)])
            .collect();
    }
    let (before, after) = (old.member(who), new.member(who));
    match (cause, before, after) {
        (PartyCause::Joined, None, Some(member)) => vec![insert(new, member, rep_id(member))],
        (PartyCause::Left | PartyCause::Kicked | PartyCause::Lost, Some(member), None) => {
            vec![remove(member)]
        }
        (PartyCause::Refreshed, Some(before), Some(after)) => {
            if (before.name.as_str(), before.class) != (after.name.as_str(), after.class) {
                vec![remove(before), insert(new, after, rep_id(after))]
            } else if (before.level, before.awake_level) != (after.level, after.awake_level) {
                vec![level(after)]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

/// The chat window's line for `cause`: only a departure has one (module documentation).
pub fn cause_line(cause: PartyCause) -> Option<EPlayerStateMessageType> {
    match cause {
        PartyCause::Left => Some(EPlayerStateMessageType::PartyLeft),
        PartyCause::Kicked => Some(EPlayerStateMessageType::PartyKick),
        PartyCause::Lost => Some(EPlayerStateMessageType::PartyDisconet),
        PartyCause::Joined | PartyCause::Promoted | PartyCause::Refreshed | PartyCause::Moved => {
            None
        }
    }
}

/// s2c 0x27/0x15 with a party line about the player `name`.
pub fn line(kind: EPlayerStateMessageType, name: &str) -> TcpMessage {
    log(kind, name, ENativeSystemMessageType::Party)
}

/// s2c 0x27/0x15 with the text of a refusal.
pub fn refusal_line(text: &str) -> TcpMessage {
    log(
        EPlayerStateMessageType::ErrorMsg,
        text,
        ENativeSystemMessageType::Error,
    )
}

fn log(kind: EPlayerStateMessageType, text: &str, system: ENativeSystemMessageType) -> TcpMessage {
    TcpMessage::WriteLogFromServer(WriteLogFromServer {
        message_type: kind,
        log_text: text.into(),
        system_message_type: u8::from(system),
        reset_pvp: false,
        log_window_type_group: u8::from(ELogWindowTypeGroup::System),
    })
}

/// s2c 0x08/0x00 of a member of another instance, or of one here for the other members.
pub fn health(player_id: i32, vitals: &PartyVitals) -> TcpMessage {
    TcpMessage::PartyMemberHpUpdate(PartyMemberHpUpdate {
        character_id: amount(player_id),
        max_hp: amount(vitals.max_hp),
        hp: amount(vitals.hp),
    })
}

/// s2c 0x08/0x01 of a member, with its repair warnings.
pub fn mana(player_id: i32, vitals: &PartyVitals) -> TcpMessage {
    TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
        character_id: amount(player_id),
        max_mp: amount(vitals.max_mp),
        mp: amount(vitals.mp),
        need_equip_repair: u8::from(vitals.needs_equipment_repair),
        need_weapon_repair: u8::from(vitals.needs_weapon_repair),
    })
}

/// The records that turn a frame showing `old` into one showing `new`.
pub fn vitals_changes(player_id: i32, old: &PartyVitals, new: &PartyVitals) -> Vec<TcpMessage> {
    let mut out = Vec::new();
    if (old.max_hp, old.hp) != (new.max_hp, new.hp) {
        out.push(health(player_id, new));
    }
    let mana_side = |v: &PartyVitals| {
        (
            v.max_mp,
            v.mp,
            v.needs_equipment_repair,
            v.needs_weapon_repair,
        )
    };
    if mana_side(old) != mana_side(new) {
        out.push(mana(player_id, new));
    }
    out
}

/// An `int32` of the client that is never negative, as the record's `u32`.
fn amount(value: i32) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

impl Player {
    /// s2c 0x27/0x06: the player's party and whether it leads it, for every client that knows its actor.
    pub fn party_membership(&self) -> PartyMembershipSet {
        PartyMembershipSet {
            actor_id: self.actor_id.get(),
            party_id: self.party.map_or(NO_PARTY, |tag| tag.id.0),
            is_party_leader: self.leads_party(),
        }
    }

    /// Whether the player leads a party.
    pub fn leads_party(&self) -> bool {
        self.party.is_some_and(|tag| tag.leader)
    }

    /// The tag of `self` in `view`, `None` where it is no member.
    pub(crate) fn tag_in(&self, view: &PartyView) -> Option<PartyTag> {
        view.holds(self.character).then_some(PartyTag {
            id: view.id,
            leader: view.leader == self.character,
        })
    }
}
