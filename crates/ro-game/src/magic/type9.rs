//! Effect type 9: stealth and detection (plan Phase 3 Task 31; `magst` §3.9; K138, K141).
//!
//! **No client body** (K141, F14): the client holds no apply arithmetic for type 9. What it does
//! hold (`docs/phase-3/task-31-magic-types-6-18.md`, peer pass 509d264f) is a state byte (`+0xEDC`,
//! `m_bInvisibilityType`) that the server's relay sets (`OnInitializeStealth`) and that the client
//! clears itself on damage and on its blink (`RemoveStealth` `0x1457AC6F0`, called from `HpChange`
//! `0x1457A61B0` and `BlinkStart` `0x14577BF80`).
//!
//! **The state number decides what breaks it** (taken from HDKO, `Unit.h:1031-1048`, `ME:3194-3217`,
//! `ME:4742-4744`; Rise's descriptions say the same, `tables/magic_type_9.md` §2): 1 invisible until
//! moving (`Vanish`), 2 invisible until attacking (`Camouflage`), 4 the party sees invisible enemies
//! (`Sharp Eye`, a detection), 5 the party is invisible (`Invisible Curtain`). A move breaks state 1
//! (and 5, by its description "Anyone who uses skill or moves become visible", guessed); an attack,
//! or a cast of type 1, 2, 3 or 7, breaks 1 and 2; any cast breaks 5 (its description); a buff, a
//! cure or a teleport breaks neither 1 nor 2. Damage taken breaks every state: the client drops its
//! own stealth on the HP-change path (peer pass), so the server follows it (guessed which HP change:
//! a damage of another unit). KO's states 3 and 7 to 13 have no Rise row.
//!
//! **Who is stealthed:** the caster, but for a skill of the whole party (state 5, `Invisible Curtain`,
//! Phase 6 Task 7b): every member near the caster ([`super::types`], [`super::party`]); `Leeching Strike` (type 1 then type 9, moral enemy)
//! hides its caster after the strike ("goes into stealth mode"). A detection (state 4) lets its
//! holder target stealthed units within its radius (25 m, measured between the two units' centres).
//!
//! **On the wire** (Phase 4 Task 23, `instance/stealth.rs`): every start and end is told with s2c
//! 0x09 `state_tag` 7 and the replicated `m_bInvisibilityType` (observed for state 2, guessed for 1
//! and 5: the number is the row's `state_change`), and to the player's own skill panel with s2c
//! 0x10. Monsters and every hostile targeting skip a stealthed unit until it is detected.

use std::time::{Duration, Instant};

use ro_content::{MagicDef, MagicId, MagicType9};

use crate::effect::Effect;
use crate::unit::UnitRef;

/// `state_change` 1: invisible until moving (`Vanish`).
pub const STATE_UNTIL_MOVING: i32 = 1;
/// `state_change` 2: invisible until attacking (`Camouflage`, `Stealth Potion`, `Leeching Strike`).
pub const STATE_UNTIL_ATTACKING: i32 = 2;
/// `state_change` 4: the party sees invisible enemies (`Sharp Eye`).
pub const STATE_DETECTION: i32 = 4;
/// `state_change` 5: the party is invisible (`Invisible Curtain`).
pub const STATE_PARTY: i32 = 5;

/// The effect types whose cast breaks states 1 and 2 (`ME:4742-4744`): weapon skills, arrows, HP
/// and MP, taunt and sleep.
const BREAKING_TYPES: [u8; 4] = [1, 2, 3, 7];

/// What a stealth state is (`state_change` of a type-9 row); its number is the one the clients are
/// told ([`StealthState::wire`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum StealthState {
    /// 1: until the unit moves.
    UntilMoving = 1,
    /// 2: until the unit attacks.
    UntilAttacking = 2,
    /// 5: the party's curtain, until the unit moves or casts.
    Curtain = 5,
}

impl StealthState {
    /// The state of `state_change`; `None` for a detection or a number without a Rise row.
    pub fn of(state_change: i32) -> Option<Self> {
        match state_change {
            STATE_UNTIL_MOVING => Some(Self::UntilMoving),
            STATE_UNTIL_ATTACKING => Some(Self::UntilAttacking),
            STATE_PARTY => Some(Self::Curtain),
            _ => None,
        }
    }

    /// The value of `m_bInvisibilityType` and of the s2c 0x09 that tells it: the row's
    /// `state_change` (observed: 2 for `Camouflage`).
    pub const fn wire(self) -> u8 {
        self as u8
    }

    /// Whether a move ends it (module documentation).
    pub fn breaks_on_move(self) -> bool {
        matches!(self, Self::UntilMoving | Self::Curtain)
    }

    /// Whether a cast of `def` ends it: any cast ends the curtain; a cast with an effect of type 1,
    /// 2, 3 or 7 ends the other two.
    pub fn breaks_on_cast(self, def: &MagicDef) -> bool {
        match self {
            Self::Curtain => true,
            Self::UntilMoving | Self::UntilAttacking => breaks_stealth(def),
        }
    }
}

/// Whether `def` names an effect of type 1, 2, 3 or 7: its cast ends states 1 and 2.
pub fn breaks_stealth(def: &MagicDef) -> bool {
    [def.base.first_effect_type, def.base.second_effect_type]
        .iter()
        .any(|t| BREAKING_TYPES.contains(t))
}

/// Whether a type-9 row is built: the four Rise states.
pub fn is_built(row: &MagicType9) -> bool {
    row.state_change == STATE_DETECTION || StealthState::of(row.state_change).is_some()
}

/// A unit's stealth (in [`crate::unit::CombatState`]); changed in apply only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stealth {
    /// The skill.
    pub magic: MagicId,
    /// What breaks it.
    pub state: StealthState,
    /// When it ends.
    pub until: Instant,
}

/// A unit's detection of stealthed units (state 4); changed in apply only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detection {
    /// The skill.
    pub magic: MagicId,
    /// How far its holder sees a stealthed unit, cm.
    pub radius_cm: u32,
    /// When it ends.
    pub until: Instant,
}

/// Centimetres per metre.
const CM_PER_M: u32 = 100;

/// The radius of a detection: `Radius` 25 of `Sharp Eye` read as metres (official patch note 3.1.2:
/// 25 m; a later guide says 30 m); a row without a positive one sees nothing.
fn detection_radius_cm(row: &MagicType9) -> u32 {
    u32::try_from(row.radius.0).map_or(0, |metres| metres.saturating_mul(CM_PER_M))
}

/// Why a stealth ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StealthEnd {
    /// Its time ran out.
    Expired,
    /// The unit moved (state 1, 5).
    Moved,
    /// The unit attacked (a basic swing).
    Attacked,
    /// The unit cast a skill that breaks it.
    Cast,
    /// The unit took damage.
    Damaged,
    /// The unit died.
    Death,
    /// A new stealth replaced it.
    Replaced,
    /// The job its skill belongs to was changed (Phase 4 Task 34, `guessed`).
    JobChanged,
}

impl StealthEnd {
    /// The log value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Moved => "moved",
            Self::Attacked => "attacked",
            Self::Cast => "cast",
            Self::Damaged => "damaged",
            Self::Death => "death",
            Self::Replaced => "replaced",
            Self::JobChanged => "job_changed",
        }
    }
}

/// The effects of a type-9 row of skill `magic` cast by `caster` at `now` (module documentation):
/// a stealth or a detection on the caster.
pub fn effects(caster: UnitRef, magic: MagicId, row: &MagicType9, now: Instant) -> Vec<Effect> {
    let until =
        crate::deadline::lock_until(now, Duration::from_secs(u64::from(row.duration_seconds)));
    if row.state_change == STATE_DETECTION {
        return vec![Effect::Detect {
            unit: caster,
            detection: Detection {
                magic,
                radius_cm: detection_radius_cm(row),
                until,
            },
        }];
    }
    match StealthState::of(row.state_change) {
        Some(state) => vec![Effect::Stealth {
            unit: caster,
            stealth: Stealth {
                magic,
                state,
                until,
            },
        }],
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_number_decides_what_breaks_it() {
        let moving = StealthState::of(STATE_UNTIL_MOVING).expect("state 1");
        let attacking = StealthState::of(STATE_UNTIL_ATTACKING).expect("state 2");
        let curtain = StealthState::of(STATE_PARTY).expect("state 5");
        assert!(moving.breaks_on_move());
        assert!(!attacking.breaks_on_move());
        assert!(curtain.breaks_on_move());
        assert_eq!(StealthState::of(STATE_DETECTION), None);
        // The number the clients are told is the row's own.
        for (state, number) in [
            (moving, STATE_UNTIL_MOVING),
            (attacking, STATE_UNTIL_ATTACKING),
            (curtain, STATE_PARTY),
        ] {
            assert_eq!(i32::from(state.wire()), number);
        }
        assert_eq!(StealthState::of(3), None, "KO's state 3 has no Rise row");
    }
}
