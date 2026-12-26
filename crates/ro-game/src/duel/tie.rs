//! Who is tied to whom by a duel, and the one rule about it (module [`crate::duel`]).

use crate::event::side::may_help_in_event;
use crate::unit::{PlayerId, Unit, UnitRef};

/// Where the duel of a tied player is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuelPhase {
    /// The start was told, no hit counts yet.
    Countdown,
    /// The two fight.
    Fight,
    /// The duel is over; the two cannot harm each other for a moment.
    Truce,
}

/// The duel of a player, kept in its unit's combat state while it lasts. Written in apply only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuelTie {
    /// The other player.
    pub opponent: PlayerId,
    /// Where the duel is.
    pub phase: DuelPhase,
}

impl DuelTie {
    /// Whether the duel runs (a truce does not).
    fn runs(self) -> bool {
        self.phase != DuelPhase::Truce
    }
}

/// What the duels say about harm between two units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// Nothing: the rules of the zone and the nations hold.
    Unbound,
    /// They duel each other: enemies, whatever the zone says.
    Opponents,
    /// A duel keeps them apart: neither harms the other.
    Apart,
}

/// What `tie` says about the player `other`.
fn side(tie: Option<DuelTie>, other: PlayerId) -> Relation {
    match tie {
        None => Relation::Unbound,
        Some(tie) if tie.opponent == other => {
            if tie.phase == DuelPhase::Fight {
                Relation::Opponents
            } else {
                Relation::Apart
            }
        }
        // A third player: kept away while the duel runs, no concern of a truce.
        Some(tie) if tie.runs() => Relation::Apart,
        Some(_) => Relation::Unbound,
    }
}

/// The relation of the units `a` and `b`. Only two different players are ever bound: a monster fights a
/// duellist as anybody else.
pub fn relation(a: (UnitRef, &Unit), b: (UnitRef, &Unit)) -> Relation {
    let ((UnitRef::Player(ia), ua), (UnitRef::Player(ib), ub)) = (a, b) else {
        return Relation::Unbound;
    };
    if ia == ib {
        return Relation::Unbound;
    }
    match (side(ua.combat.duel, ib), side(ub.combat.duel, ia)) {
        (Relation::Unbound, Relation::Unbound) => Relation::Unbound,
        (Relation::Opponents, Relation::Opponents) => Relation::Opponents,
        // Anything one-sided keeps them apart.
        _ => Relation::Apart,
    }
}

/// Whether `a` may help `b` (a heal, a buff, a resurrection): not while either of two different players
/// duels, whoever the other one is. A truce forbids no help. In the room of an event nobody helps another
/// team or, where everybody fights everybody, anybody else.
pub fn may_help(a: (UnitRef, &Unit), b: (UnitRef, &Unit)) -> bool {
    let ((UnitRef::Player(ia), ua), (UnitRef::Player(ib), ub)) = (a, b) else {
        return true;
    };
    ia == ib
        || !(ua.combat.in_duel() || ub.combat.in_duel())
            && may_help_in_event(ua.combat.event_side, ub.combat.event_side)
}

impl crate::unit::CombatState {
    /// Whether the unit's duel runs, its countdown included.
    pub fn in_duel(&self) -> bool {
        self.duel.is_some_and(DuelTie::runs)
    }
}
