//! The zone TCP records of a buff (plan Phase 3 Task 28; `observation-offline.md` (`off3`) §5;
//! `official-session-mining.md` §5), as the official captures show them:
//!
//! - **s2c 0x23 `magic_type4_damage`** (catalog `tcp:0x23`): the buffed actor and its registry, the
//!   skill, `kind` = the row's `BuffType`, the `stun` byte (1 in 320 of 320 captured frames, none of
//!   them a stun: the byte's meaning is open and it is sent as captured, registered), `speed` = the
//!   row's `Speed`, `duration` = the **remaining** milliseconds (the full duration on a fresh cast,
//!   less for an actor entering view or a login). It goes to the buffed player and its observers.
//! - **The buff end, s2c 0x11 `bp_u8_u32_u8_update`** (catalog `tcp:0x11`): `slot_flag` 4, the skill
//!   and its `BuffType`, to the player whose buff ended (the record names no actor).
//! - **s2c 0x08/0x03 `party_member_status_update`** (catalog `tcp:0x08`): the player's own character
//!   id, `UserStatusSpeed` and `UserStatusCure`, in the frame of a speed buff's end, after its 0x11
//!   (85 of 85 `Sprint` ends of the official session; the frame `#5371` of the reference capture;
//!   F18). The other captured buff ends carry none.

use ro_content::MagicId;
use ro_net_tcp::Framing;
use ro_protocol::enums::{ReplicationType, UserStatus, UserStatusBehaviour};
use ro_protocol::tcp::{
    BpU8U32U8Update, MagicType4Damage, PartyMemberRemoveSkill, PartyMemberStatusUpdate,
};
use ro_protocol::{TcpMessage, constants, facts};

use super::{Buff, BuffType};
use crate::unit::ActorId;

/// The `slot_flag` of a buff end (`tcp.bp_update.slot_flag_buff_end`; every captured frame).
pub const SLOT_FLAG_BUFF_END: u8 = fact_u8(facts::TCP_BP_UPDATE_SLOT_FLAG_BUFF_END);
/// The `stun` byte of every captured 0x23 (`tcp.magic_type4.stun_captured`; registered guess).
pub const STUN_CAPTURED: bool = facts::TCP_MAGIC_TYPE4_STUN_CAPTURED != 0;

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// The skill number on the wire: the table's `magic_id`, never negative in the build.
fn skill_number(magic: MagicId) -> u32 {
    u32::try_from(magic.0).unwrap_or_default()
}

/// s2c 0x23 of `buff` on the actor `actor` (of `registry`) with `remaining_ms` left; `None` for a
/// buff type beyond the record's byte (no Rise row).
pub fn applied(
    actor: (ActorId, ReplicationType),
    buff: &Buff,
    remaining_ms: u64,
) -> Option<TcpMessage> {
    let kind = buff.kind.wire()?;
    // The remaining milliseconds of a Rise buff (at most 28 800 s) and its `Speed` (1 ..= 200) are
    // exact in f32 (below 2^24).
    let (duration, speed) = (remaining_ms as f32, buff.speed_percent as f32);
    Some(TcpMessage::MagicType4Damage(MagicType4Damage {
        actor_id: actor.0.get(),
        actor_realm: u8::from(actor.1),
        skill_id: buff.magic.0,
        magic_type4_kind: kind,
        stun: STUN_CAPTURED,
        speed,
        duration,
    }))
}

/// s2c 0x11, the end of the buff `magic` of `kind`; `None` for a kind beyond the byte.
pub fn ended(magic: MagicId, kind: BuffType) -> Option<TcpMessage> {
    Some(TcpMessage::BpU8U32U8Update(BpU8U32U8Update {
        slot_flag: SLOT_FLAG_BUFF_END,
        item_instance_id: skill_number(magic),
        kind: kind.wire()?,
    }))
}

/// s2c 0x08/0x03 of the player `character_id`: its speed status is cured (the end of a speed buff).
pub fn speed_cured(character_id: u32) -> TcpMessage {
    TcpMessage::PartyMemberStatusUpdate(PartyMemberStatusUpdate {
        character_id,
        user_status_type: UserStatus::UserStatusSpeed,
        user_status_behaviour: UserStatusBehaviour::UserStatusCure,
    })
}

/// s2c 0x08/0x04 of the party member `character_id`: the buff of the skill `magic` ended on it, and its icon
/// leaves the party list (`OnPartyPlayerRemoveSkill`, Phase 6 Task 7).
pub fn party_member_removed(character_id: u32, magic: MagicId) -> TcpMessage {
    TcpMessage::PartyMemberRemoveSkill(PartyMemberRemoveSkill {
        character_id,
        skill_num: skill_number(magic),
    })
}

/// Frame kind of s2c 0x23 (`TCP_FRAME_TYPE_MAGIC_TYPE4_DAMAGE`, observed: plain).
const FRAMING_APPLIED: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_MAGIC_TYPE4_DAMAGE);
/// Frame kind of s2c 0x11 (`TCP_FRAME_TYPE_BP_U8_U32_U8_UPDATE`, observed: cipher).
const FRAMING_ENDED: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_BP_U8_U32_U8_UPDATE);
/// Frame kind of s2c 0x08/0x03 (`TCP_FRAME_TYPE_PARTY_MEMBER_STATUS_UPDATE`, observed: plain).
const FRAMING_STATUS: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_STATUS_UPDATE);
/// Frame kind of s2c 0x08/0x04 (`TCP_FRAME_TYPE_PARTY_MEMBER_REMOVE_SKILL`, guessed: plain).
const FRAMING_REMOVED: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_REMOVE_SKILL);

/// The catalog frame kind (K94 P3) of a buff record; `None` for any other message.
pub fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::MagicType4Damage(_) => Some(FRAMING_APPLIED),
        TcpMessage::BpU8U32U8Update(_) => Some(FRAMING_ENDED),
        TcpMessage::PartyMemberStatusUpdate(_) => Some(FRAMING_STATUS),
        TcpMessage::PartyMemberRemoveSkill(_) => Some(FRAMING_REMOVED),
        _ => None,
    }
}
