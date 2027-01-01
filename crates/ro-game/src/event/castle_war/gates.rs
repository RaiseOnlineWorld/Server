//! The gates of the castle (K390 (3), CW-DOOR; official rules of PN 10.0.0 item 19): the four doors placed in
//! `L_CastleDefenceWar` are attackable pawns whose open state is the replicated `DoorStatus`.
//!
//! | When | The gates |
//! |---|---|
//! | the war begins (its preparation) | closed (the four placed doors read false at the war's start) |
//! | the crystal falls | the destroyed gates come back, and every gate is closed for the new holder (`guessed`: the closing) |
//! | the holder's clan toggles one | it opens or closes ([`may_toggle`]) |
//!
//! The holder's toggle has no known request yet: neither the door nor its lever carries an RPC (RE G5E-Q1), and the
//! door's `ObjecTringerServer` (from EventActionInterface_C) is a BlueprintImplementableEvent, not a replicated function
//! (FunctionFlags 0x0C020000, RE b39e08be5), so its transport is native and unknown. [`may_toggle`] is the seam the
//! request will call (`ro_game::instance::Instance::toggle_castle_gate`).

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
}
