//! The zone TCP records of a hit (plan Phase 3 Task 24; R-PROTO-6: each is written by the entity it
//! is about), as the official captures show them:
//!
//! - **s2c 0x15/0x02 `name_message_hp_2`** (G-P3-46, `blockers.md` R3-06): the signed HP change, the
//!   display name, the floating-text type 0, then the actor and its HP after. A record about the
//!   receiver's own character has scope 0 (the client resolves its own pawn and reads neither the
//!   registry nor the actor id; observed as 1 and the own id); a record about another actor has
//!   scope 1 and the inverted registry byte (0 a monster, 1 a player). On a kill the change is minus
//!   the HP the target had (`blockers.md` R3-08).
//! - **s2c 0x06 `player_attack_event`**: attack kind 1 (melee), the attacker, the target's registry
//!   and id, `is_random`, `is_unlock_value` 1.
//! - **s2c 0x18 `actor_state_flag_broadcast`**: the echo of a client's state flag with its actor id.

use ro_net_tcp::Framing;
use ro_protocol::enums::ReplicationType;
use ro_protocol::tcp::{ActorStateFlagBroadcast, NameMessageHp2, PlayerAttackEvent};
use ro_protocol::text::AnsiString;
use ro_protocol::{TcpMessage, constants, facts};

use super::hit_roll::HitBand;
use crate::unit::ActorId;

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

/// Scope of a record about the receiver's own character (`tcp.name_message.scope_self`).
pub const SCOPE_SELF: u8 = fact_u8(facts::TCP_NAME_MESSAGE_SCOPE_SELF);
/// Scope of a record about another actor (`tcp.name_message.scope_actor`).
pub const SCOPE_ACTOR: u8 = fact_u8(facts::TCP_NAME_MESSAGE_SCOPE_ACTOR);
/// Registry byte of a monster (`tcp.name_message.registry_monster`).
pub const REGISTRY_MONSTER: u8 = fact_u8(facts::TCP_NAME_MESSAGE_REGISTRY_MONSTER);
/// Registry byte of a player (`tcp.name_message.registry_player`).
pub const REGISTRY_PLAYER: u8 = fact_u8(facts::TCP_NAME_MESSAGE_REGISTRY_PLAYER);
/// Floating-text type of a plain hit (`tcp.name_message.float_text_normal`).
pub const FLOAT_TEXT_NORMAL: u8 = fact_u8(facts::TCP_NAME_MESSAGE_FLOAT_TEXT_NORMAL);
/// Attack kind of a melee attack event (`tcp.attack_event.kind_melee`).
pub const ATTACK_KIND_MELEE: u8 = fact_u8(facts::TCP_ATTACK_EVENT_KIND_MELEE);
/// `is_unlock_value` of a basic hit (`tcp.attack_event.unlock_value`, guessed).
pub const UNLOCK_VALUE: u8 = fact_u8(facts::TCP_ATTACK_EVENT_UNLOCK_VALUE);

/// Who an HP record is about, as the receiver sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HpSubject {
    /// The receiver's own character.
    Own(ActorId),
    /// A monster or NPC.
    Monster(ActorId),
    /// Another player.
    Player(ActorId),
}

/// The display name as the record's ANSI text: an ASCII name as it is, another one as its bytes
/// (the client widens each byte, `0x141418080`).
fn ansi(name: &str) -> AnsiString {
    AnsiString::from_ascii(name).unwrap_or_else(|| AnsiString::from_bytes(name.as_bytes().to_vec()))
}

/// s2c 0x15/0x02 about `subject` named `name`: the signed change `change` and the HP after `hp`.
pub fn hp_record(subject: HpSubject, name: &str, change: i32, hp: i32) -> TcpMessage {
    let (scope, registry, actor) = match subject {
        HpSubject::Own(actor) => (SCOPE_SELF, REGISTRY_PLAYER, actor),
        HpSubject::Monster(actor) => (SCOPE_ACTOR, REGISTRY_MONSTER, actor),
        HpSubject::Player(actor) => (SCOPE_ACTOR, REGISTRY_PLAYER, actor),
    };
    TcpMessage::NameMessageHp2(NameMessageHp2 {
        scope,
        attached_value: change,
        name: ansi(name),
        event_flag: FLOAT_TEXT_NORMAL,
        actor_registry: registry,
        actor_id: actor.get(),
        hp: u32::try_from(hp.max(0)).unwrap_or(0),
    })
}

/// Whether a landed hit's attack event carries `is_random` 1: a great success or a success of the
/// hit roll (registered guess: 5 of the 11 captured kills carry 1, `observation-offline.md` §1.3; no
/// extra draw).
pub fn is_random(band: HitBand) -> bool {
    matches!(band, HitBand::GreatSuccess | HitBand::Success)
}

/// s2c 0x06: `attacker` hit the target `target` of registry `target_registry`.
pub fn attack_event(
    attacker: ActorId,
    target: ActorId,
    target_registry: ReplicationType,
    band: HitBand,
) -> TcpMessage {
    TcpMessage::PlayerAttackEvent(PlayerAttackEvent {
        attack_kind: ATTACK_KIND_MELEE,
        attacker_actor_id: attacker.get(),
        target_registry,
        target_actor_id: target.get(),
        is_random: u8::from(is_random(band)),
        is_unlock_value: UNLOCK_VALUE,
    })
}

/// s2c 0x18: the state flag `flag` of the actor `actor`.
pub fn state_flag(actor: ActorId, flag: u8) -> TcpMessage {
    TcpMessage::ActorStateFlagBroadcast(ActorStateFlagBroadcast {
        state_flag: flag,
        actor_id: actor.get(),
    })
}

/// Frame kind of s2c 0x15/0x02 (`TCP_FRAME_TYPE_NAME_MESSAGE_HP_2`, observed: cipher).
const FRAMING_HP_RECORD: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_NAME_MESSAGE_HP_2);
/// Frame kind of s2c 0x06 (`TCP_FRAME_TYPE_PLAYER_ATTACK_EVENT`, guessed).
const FRAMING_ATTACK_EVENT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PLAYER_ATTACK_EVENT);
/// Frame kind of s2c 0x18 (`TCP_FRAME_TYPE_ACTOR_STATE_FLAG_BROADCAST`, observed).
const FRAMING_STATE_FLAG: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_STATE_FLAG_BROADCAST);

/// The catalog frame kind (K94 P3) of a combat record; `None` for any other message.
pub fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::NameMessageHp2(_) => Some(FRAMING_HP_RECORD),
        TcpMessage::PlayerAttackEvent(_) => Some(FRAMING_ATTACK_EVENT),
        TcpMessage::ActorStateFlagBroadcast(_) => Some(FRAMING_STATE_FLAG),
        _ => None,
    }
}
