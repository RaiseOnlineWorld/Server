//! The gates of the castle (K390 (3), CW-DOOR; official rules of PN 10.0.0 item 19): the four doors placed in
//! `L_CastleDefenceWar` are attackable pawns whose open state is the replicated `DoorStatus`.
//!
//! | When | The gates |
//! |---|---|
//! | the war begins (its preparation) | closed (the four placed doors read false at the war's start) |
//! | the crystal falls | the destroyed gates come back, and every gate is closed for the new holder (`guessed`: the closing) |
//! | the holder's clan toggles one | it opens or closes ([`may_toggle`]) |
//!
//! The holder's toggle is the lever's F (P11-100, RE 2e2d35b8d): the controller sends the generic world-object trigger
//! `MMOPlayerController_C.ServerRecvObjeTrigger(TriggerActor = the door)`, the same path as Dragon's Lair's gate; the
//! door's own `ObjecTringerServer` is a BlueprintImplementableEvent, not a replicated function (RE b39e08be5). The
//! instance takes the press when the trigger names a gate of the castle (`instance/event/castle_lever.rs`), checks the
//! user ([`within_reach`], alive and not leaving) and then [`may_toggle`] through
//! `ro_game::instance::Instance::toggle_castle_gate`. Every other trigger stays refused.

use glam::Vec3;
use ro_protocol::enums::EObjectErrorMessageType;
use ro_util::{ClanId, ZoneId};

use super::war::CastleWarView;

/// Why a gate is not toggled. Nothing changed then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GateRefusal {
    /// No war runs on this level.
    #[error("no castle war runs here")]
    NoWar,
    /// The player's clan does not hold the castle (or it has none).
    #[error("only the clan that holds the castle opens and closes its gates")]
    NotTheHolder,
    /// The unit is no gate of the castle.
    #[error("no gate of the castle")]
    NoGate,
    /// The gate is destroyed; it comes back when the crystal falls.
    #[error("the gate is destroyed")]
    Destroyed,
}

/// How far from its door the lever is pressed, cm (`guessed`: the lever's `DoorLever_Box` stands at its door, whose
/// `PawnBoundSize` is 1,000; the box's extent is not read, and the door's body stands for the lever, which the trigger
/// does not name).
pub const LEVER_REACH_CM: f32 = 2_000.0;

/// Why a press of a castle lever is refused (P11-100). Nothing changed then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LeverRefusal {
    /// The gate's own rule.
    #[error(transparent)]
    Gate(#[from] GateRefusal),
    /// The player stands farther than [`LEVER_REACH_CM`] from the door.
    #[error("too far from the lever")]
    TooFar,
    /// The player is dead, leaving or moving to another zone.
    #[error("busy or dead")]
    BusyOrDead,
}

impl LeverRefusal {
    /// `Client_ObjectEventLogMessage.errType` (`guessed`: no official refusal of a lever is recorded): the distance
    /// error, the busy-or-dead error, else "object destroyed" as every refused world object.
    pub const fn code(self) -> EObjectErrorMessageType {
        match self {
            Self::TooFar => EObjectErrorMessageType::PossesDistanceError,
            Self::BusyOrDead => EObjectErrorMessageType::BusyOrDead,
            Self::Gate(_) => EObjectErrorMessageType::ObjectHasBeenDestoreyed,
        }
    }
}

/// Whether a player at `user` may press the lever of the door at `door` ([`LEVER_REACH_CM`]).
pub fn within_reach(user: Vec3, door: Vec3) -> bool {
    user.distance_squared(door) <= LEVER_REACH_CM * LEVER_REACH_CM
}

/// Whether a player of `clan` in an instance of zone `here` on level `level_path` may open or close a gate of the war
/// `view`: the war runs there and its status names the clan as the holder (the clan that last destroyed the crystal,
/// else the owner).
///
/// # Errors
/// [`GateRefusal::NoWar`] or [`GateRefusal::NotTheHolder`].
pub fn may_toggle(
    view: Option<&CastleWarView>,
    (here, level_path): (ZoneId, &str),
    clan: Option<ClanId>,
) -> Result<(), GateRefusal> {
    let view = view
        .filter(|view| view.runs_on(here, level_path))
        .ok_or(GateRefusal::NoWar)?;
    match (clan, view.status.holder) {
        (Some(clan), Some(holder)) if clan == holder => Ok(()),
        _ => Err(GateRefusal::NotTheHolder),
    }
}

#[cfg(test)]
mod tests {
    use ro_protocol::enums::ECastleDefenseWarStatement;

    use super::*;
    use crate::event::castle_war::war::WarStatus;

    const CASTLE: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";

    fn view(statement: ECastleDefenseWarStatement, holder: Option<i32>) -> CastleWarView {
        CastleWarView {
            status: WarStatus {
                statement,
                next_change: None,
                holder: holder.map(ClanId),
            },
            owner_clan_name: String::new(),
            zone: Some(ZoneId(5000)),
            level_path: Some(CASTLE.to_owned()),
            holder_alliance: None,
        }
    }

    /// PN 10.0.0 item 19: only the holder of a running war on its level toggles the gates.
    #[test]
    fn only_the_holder_of_a_running_war_toggles_a_gate() {
        let here = (ZoneId(5000), CASTLE);
        let running = view(ECastleDefenseWarStatement::Running, Some(7));
        assert_eq!(may_toggle(Some(&running), here, Some(ClanId(7))), Ok(()));
        assert_eq!(
            may_toggle(Some(&running), here, Some(ClanId(8))),
            Err(GateRefusal::NotTheHolder)
        );
        assert_eq!(
            may_toggle(Some(&running), here, None),
            Err(GateRefusal::NotTheHolder)
        );
        let free = view(ECastleDefenseWarStatement::Running, None);
        assert_eq!(
            may_toggle(Some(&free), here, Some(ClanId(7))),
            Err(GateRefusal::NotTheHolder),
            "nobody holds it"
        );
        let over = view(ECastleDefenseWarStatement::Finished, Some(7));
        assert_eq!(
            may_toggle(Some(&over), here, Some(ClanId(7))),
            Err(GateRefusal::NoWar)
        );
        assert_eq!(
            may_toggle(
                Some(&running),
                (ZoneId(5000), "/Game/Maps/Narungard/L_Narungard"),
                Some(ClanId(7))
            ),
            Err(GateRefusal::NoWar),
            "Narungard's channels"
        );
        assert_eq!(
            may_toggle(None, here, Some(ClanId(7))),
            Err(GateRefusal::NoWar)
        );
    }

    /// P11-100: the lever is pressed within its reach of the door, and not beyond.
    #[test]
    fn a_lever_is_pressed_within_its_reach() {
        let door = Vec3::new(100.0, 200.0, 0.0);
        assert!(within_reach(door, door));
        assert!(within_reach(door + Vec3::X * LEVER_REACH_CM, door));
        assert!(!within_reach(door + Vec3::X * (LEVER_REACH_CM + 1.0), door));
    }

    /// Each refusal of a lever has its answer.
    #[test]
    fn each_lever_refusal_has_its_answer() {
        assert_eq!(
            LeverRefusal::TooFar.code(),
            EObjectErrorMessageType::PossesDistanceError
        );
        assert_eq!(
            LeverRefusal::BusyOrDead.code(),
            EObjectErrorMessageType::BusyOrDead
        );
        assert_eq!(
            LeverRefusal::Gate(GateRefusal::NotTheHolder).code(),
            EObjectErrorMessageType::ObjectHasBeenDestoreyed
        );
    }
}
