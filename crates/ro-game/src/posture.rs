//! The posture of a unit (plan Phase 3 Task 29: sitting, its request and its carrier; R3-10).
//!
//! A player's stance is the client's `m_bResHpType` (`PlayerResHpType` at `+0xEF0`: 0 standing,
//! 1 sitting, 2 dead, 3 … 10 gathering; `docs/phase-3/blockers.md` R3-08, R3-10), held in
//! [`crate::player::Activity::posture`]. The unit keeps the two values every unit has
//! ([`Posture`]: Task 24's first attack gate reads it) and the movement mode the speed check judges
//! (K96, K98: sitting is 0). [`write`] is the one writer of the three, so they never disagree.
//!
//! **The request** ([`request`], R3-10). The client sits with c2s 0x18/0x02 (`sit_down_request`,
//! observed: the official sit of 2026-12-12, `official-session-mining.md` §7). The request is
//! validated apart from the server-side writer: a dead player is refused, and only the standing and
//! sitting values are the client's to set ([`Posture`] has no other); the dead and gathering values
//! of `PlayerResHpType` come from the server, so a gathering player's request is refused too. A sit
//! that takes place (judged again in apply: a standing, living player that is not gathering) is
//! echoed as s2c 0x18 with flag 2 to the player and its observers (the captured answer, 0.017 s
//! after the request; other players' sits reach observers the same way in the captures,
//! `observation-offline.md` §2); a sit apply drops and a second sit of a sitting player are not
//! echoed (fix round 1, m-1). An observer that sees the player later reads the stance from its
//! pawn's open and its s2c 0x03/0x05 entry (`res_hp_type`). No s2c 0x84/0x02 was sent for any sit or
//! death of the 16 official sessions, so none is written (row triage).
//!
//! **Standing up.** The client stands up with c2s 0x18/0x03 (`stand_up_request`,
//! `ChangeIdleType::SitUP`; Phase 4 Task 23, G-P3-129): the sit key, a skill or the forward key while
//! its own stance is not standing ([`stand_up_request`]). It ends the sitting and is echoed as s2c
//! 0x18 with flag 3, as every captured c2s 0x18 was with its own flag, also one of a standing
//! player. It ends a gathering stance too (an angler's: the client sends it whenever its stance is not
//! 0, `docs/phase-4/re-combat.md` RE-16); the angler then leaves its slot
//! (`instance::fishing`). The click-to-move of a player that does not stand calls the UDP RPC `HizliKalk` instead, whose
//! server Blueprint resets the stance and sends no flag ([`crate::death::revive::ReviveRpc`]). The
//! server itself stands a sitting player up when it moves (the move is judged at the standing speed,
//! [`standing`]), when a cast of it is accepted ([`stand_up_for_cast`]; guessed: no client body gates
//! a cast on the stance and HDKO's magic engine reads none, fix round 1 I-1), when it takes damage
//! (`HpChange` sets `m_bResHpType` from 1 back to 0, `fsd` §7.4 step 6), at a teleport (the official
//! town return; the teleport body `0x14576E7C0` resets the stance) and at its death; none of these
//! sends a flag. A move or a cast judges the stance as the tick's earlier requests leave it
//! ([`sits_this_tick`]), so a sit and a move of one tick end standing (fix round 1, m-2).
//!
//! **What the clients know.** The stance reaches the player's own client and its observers as the
//! pawn's replicated `m_bResHpType` ([`crate::player::replicated`]; observed: the own pawn's update
//! 18 ms after the sit's echo and at the town return). On a client the s2c 0x18 flags only play the
//! animation. The sit key works by that value (0 sits, 1 stands up), so a client whose stance lags
//! the server's sends the wrong request or none.

use ro_protocol::enums::{EWalkType, PlayerResHpType};
use ro_protocol::tcp::{SitDownRequest, StandUpRequest};

use crate::effect::Effect;
use crate::movement::{ON_FOOT, SpeedModifiers};
use crate::player::Player;
use crate::player::tcp_out::MOUNT_NONE;
use crate::unit::PlayerId;

/// Whether a unit stands or sits: the two stances a client may set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Posture {
    /// Standing: every unit enters standing.
    #[default]
    Standing,
    /// Sitting (`PlayerResHpType::PlayerUserSitdown`).
    Sitting,
}

impl Posture {
    /// The posture of a stance: sitting only for `PlayerUserSitdown`.
    pub fn of(value: PlayerResHpType) -> Self {
        if value == PlayerResHpType::PlayerUserSitdown {
            Self::Sitting
        } else {
            Self::Standing
        }
    }

    /// The stance of the posture.
    pub fn res_hp_type(self) -> PlayerResHpType {
        match self {
            Self::Standing => PlayerResHpType::PlayerUserStanding,
            Self::Sitting => PlayerResHpType::PlayerUserSitdown,
        }
    }
}

/// Why a posture request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostureRefusal {
    /// The player is dead.
    Dead,
    /// The player gathers: its stance is the server's (`PlayerResHpType` 3 … 10).
    Gathering,
    /// The player rides: the client closes its sit path while mounted (`isCloseOturma`,
    /// `docs/phase-4/re-combat.md` Q-SIT).
    Mounted,
}

impl PostureRefusal {
    /// The detail of the request's violation.
    pub fn detail(self) -> &'static str {
        match self {
            Self::Dead => "posture request of a dead player",
            Self::Gathering => "posture request of a gathering player",
            Self::Mounted => "sit request of a mounted player",
        }
    }
}

/// The flag the s2c 0x18 echo of a sit carries: the sub-opcode the client sent.
pub const SIT_FLAG: u8 = SitDownRequest::SUB_OPCODE;

/// The flag the s2c 0x18 echo of a stand-up carries: the sub-opcode the client sent.
pub const STAND_FLAG: u8 = StandUpRequest::SUB_OPCODE;

/// Whether `player` may sit down now.
///
/// # Errors
/// [`PostureRefusal`] for a dead, gathering or mounted player.
pub fn check(player: &Player) -> Result<(), PostureRefusal> {
    if player.is_dead() {
        return Err(PostureRefusal::Dead);
    }
    if is_gathering(player.activity.posture) {
        return Err(PostureRefusal::Gathering);
    }
    if player.activity.mount_item != MOUNT_NONE {
        return Err(PostureRefusal::Mounted);
    }
    Ok(())
}

/// The posture request `wanted` of player `id` (compute phase, module documentation): the change
/// ([`Effect::SetPosture`]), judged again in apply, whose apply echoes a sit that takes place (a
/// client's stand-up is [`stand_up_request`]).
///
/// # Errors
/// [`PostureRefusal`] for a dead, gathering or mounted player.
pub fn request(
    player: &Player,
    id: PlayerId,
    wanted: Posture,
) -> Result<Vec<Effect>, PostureRefusal> {
    check(player)?;
    Ok(vec![Effect::SetPosture {
        player: id,
        posture: wanted,
    }])
}

/// The stand-up request (c2s 0x18/0x03) of player `id` after the tick's `earlier` effects (compute
/// phase, module documentation): it ends a sitting or a gathering stance and is echoed; of a player
/// that stands it is the echo alone.
pub fn stand_up_request(player: &Player, id: PlayerId, earlier: &[Effect]) -> Vec<Effect> {
    let mut effects = Vec::with_capacity(2);
    if can_stand_up(player, id, earlier) {
        effects.push(Effect::SetPosture {
            player: id,
            posture: Posture::Standing,
        });
    }
    effects.push(Effect::EchoStateFlag {
        player: id,
        flag: STAND_FLAG,
    });
    effects
}

/// Whether a stand-up of player `id` changes its stance: it sits after the tick's `earlier` effects, or
/// it gathers.
fn can_stand_up(player: &Player, id: PlayerId, earlier: &[Effect]) -> bool {
    sits_this_tick(player, id, earlier) || is_gathering(player.activity.posture)
}

/// Whether player `id` sits as the requests of this tick computed before leave it (compute phase):
/// the last [`Effect::SetPosture`] of the player among `earlier`, else its stance now. A scan of the
/// tick's effects per call, as `last_owner_timestamp` of the movement does per state.
pub fn sits_this_tick(player: &Player, id: PlayerId, earlier: &[Effect]) -> bool {
    earlier
        .iter()
        .rev()
        .find_map(|effect| match effect {
            Effect::SetPosture {
                player: who,
                posture,
            } if *who == id => Some(*posture == Posture::Sitting),
            _ => None,
        })
        .unwrap_or(player.unit.posture == Posture::Sitting)
}

/// The stand-up that the accepted cast of a sitting or gathering player brings first (compute phase; module
/// documentation): `cast` is what the magic engine proposed for the request, accepted when it opens
/// a cast bar or lands; `earlier` the effects of the tick's earlier requests. Guessed (registered):
/// a cast refused in compute leaves the player sitting, but a landing the apply-time cost judge then
/// refuses (a same-tick cooldown, MP, item or buff gate) has already stood it up (no gain, no
/// record).
pub fn stand_up_for_cast(
    player: &Player,
    id: PlayerId,
    earlier: &[Effect],
    cast: &[Effect],
) -> Option<Effect> {
    let accepted = cast
        .iter()
        .any(|e| matches!(e, Effect::OpenCast { .. } | Effect::CastLanding(_)));
    (accepted && can_stand_up(player, id, earlier)).then_some(Effect::SetPosture {
        player: id,
        posture: Posture::Standing,
    })
}

/// Writes the stance `value` of `player` (apply phase only): `m_bResHpType`, the unit's posture and
/// the movement mode the speed check judges (sitting: `EWalkType::SitDown`, speed 0, K98;
/// leaving it: the mode of a unit on foot, [`ON_FOOT`]).
pub fn write(player: &mut Player, value: PlayerResHpType) {
    player.activity.posture = value;
    player.unit.posture = Posture::of(value);
    let walk = &mut player.unit.speed.walk_type;
    if value == PlayerResHpType::PlayerUserSitdown {
        *walk = EWalkType::SitDown;
    } else if *walk == EWalkType::SitDown {
        *walk = ON_FOOT;
    }
}

/// Stands `player` up if it sits or gathers (apply phase only; `HizliKalk`'s server Blueprint and the
/// teleport body set the stance to 0 whatever it was). Whether its stance changed. The dead stay down. The
/// instance's callers go through `Instance::stand_up`, which also runs the recalc a gathering stance needs.
pub fn stand_up(player: &mut Player) -> bool {
    let stance = player.activity.posture;
    if stance != PlayerResHpType::PlayerUserSitdown && !is_gathering(stance) {
        return false;
    }
    write(player, PlayerResHpType::PlayerUserStanding);
    true
}

/// The speed modifiers of `speed` once the unit stands up: the mode of a unit on foot instead of
/// sitting. A move of a sitting player is judged with these (it stands up first).
pub fn standing(speed: SpeedModifiers) -> SpeedModifiers {
    let mut standing = speed;
    if standing.walk_type == EWalkType::SitDown {
        standing.walk_type = ON_FOOT;
    }
    standing
}

/// Whether `value` is a gathering stance (mining to farming, 3 … 10).
pub fn is_gathering(value: PlayerResHpType) -> bool {
    matches!(
        value,
        PlayerResHpType::PlayerUserIsMining
            | PlayerResHpType::PlayerUserIsWood
            | PlayerResHpType::PlayerUserIsFish
            | PlayerResHpType::PlayerUserIsFarm1
            | PlayerResHpType::PlayerUserIsFarm2
            | PlayerResHpType::PlayerUserIsFarm3
            | PlayerResHpType::PlayerUserIsFarm4
            | PlayerResHpType::PlayerUserIsFarm5
    )
}
