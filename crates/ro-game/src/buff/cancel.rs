//! The player's cancel of one of its buffs (plan Phase 3 Task 28; catalog `tcp:0x22`, Task 16;
//! `official-session-mining.md` §5): c2s 0x22 `[u32 skill]` names the skill of an active buff; the
//! official server answered each one within 0.02–0.03 s with s2c 0x13/0x02 and the buff end s2c 0x11
//! of the skill (4 cancels: `Strength of the Beast`, `Aarvad's Myth`, `Chosen`, `Shelter`).
//!
//! - Only the player's own buffs end this way, never a debuff (`guessed (HDKO)`, `ME:4669-4724`).
//! - A speed buff is not cancelled while a slow, a stun or a freeze runs (review I-1; guessed,
//!   registered): its removal would reset the client's speed slot and release its freeze, so the
//!   cancel would free the player from the slow or the stun.
//! - The client sends each cancel twice, about 4 frames apart (8 frames for 4 cancels): the second
//!   finds no buff and is answered by nothing; a request for a skill the player does not hold as a
//!   buff is no violation for the same reason (registered).

use ro_protocol::tcp::BuffCancelRequest;

use super::BuffEnd;
use crate::effect::Effect;
use crate::player::Player;
use crate::unit::{PlayerId, UnitRef};

/// The effects of c2s 0x22 of player `id` (compute, read-only): the end of the buff (not a debuff)
/// of the named skill, if the player holds one.
pub fn on_request(id: PlayerId, player: &Player, request: &BuffCancelRequest) -> Vec<Effect> {
    let Ok(skill) = i32::try_from(request.skill_id) else {
        return Vec::new();
    };
    let buffs = &player.unit.buffs;
    let held = buffs
        .iter()
        .find(|b| b.magic.0 == skill && !b.debuff)
        .copied();
    match held {
        Some(buff) if buff.kind.is_speed() && buffs.holds_speed_down() => {
            tracing::debug!(
                character_id = player.character.0,
                skill_id = request.skill_id,
                "cancel of a speed buff under a slow, a stun or a freeze: ignored"
            );
            Vec::new()
        }
        Some(buff) => vec![Effect::RemoveBuff {
            unit: UnitRef::Player(id),
            kind: buff.kind,
            magic: buff.magic,
            reason: BuffEnd::Cancelled,
        }],
        None => {
            tracing::debug!(
                character_id = player.character.0,
                skill_id = request.skill_id,
                "buff cancel of a skill the player holds no buff of (the client sends each twice)"
            );
            Vec::new()
        }
    }
}
