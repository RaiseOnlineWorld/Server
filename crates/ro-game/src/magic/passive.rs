//! The passives an event starts (Phase 4 Task 38c): skills without an effect type whose own type-4 row
//! the server puts on the player when its condition comes true: `Undying`, `Meditation` and `Avoidance`
//! at low HP (kind 176; observed: ten times +20 % defence for 10 s, `official-session-mining.md` §5),
//! `Assasination` at a lower one (177, not with a bow), `Invincible` (180), `Warlord's Instinct` (175) and
//! `Who is next` (177) after a kill. No client body starts them, so the conditions are guessed from the
//! texts. A row's `ReCastTime` is taken as the wait until the passive starts again (10.1 s of a 10 s
//! passive that "doesn't stack", 120 s of `Who is next`; guessed).

use ro_content::{Content, MagicDef, MagicId, MagicTable, MagicType4};

use super::active;
use super::cast::is_offensive;
use crate::buff::BuffType;
use crate::combat::stats::wields_bow;
use crate::player::Player;

/// "when your HP is 30% or below" (`Undying`, `Meditation`, `Avoidance`; no column holds it).
const LOW_HEALTH_PERCENT: i64 = 30;
/// "when HP is 20% or below" (`Assasination`).
const CRITICAL_HEALTH_PERCENT: i64 = 20;
/// The percent base.
const PERCENT: i64 = 100;

/// The passive of `owner`'s class whose own row is of `kind`, if the owner has learned it.
pub fn learned<'a>(
    owner: &Player,
    kind: BuffType,
    magic: &'a MagicTable,
) -> Option<(MagicId, &'a MagicType4)> {
    magic
        .defs()
        .filter(|def| def.base.first_effect_type == 0 && def.base.class == Some(owner.class))
        .filter_map(|def| Some((def, magic.type4_row_of(def.base.magic_id)?)))
        .find(|(def, row)| BuffType(row.buff_type) == kind && active::active(owner, def).is_ok())
        .map(|(def, row)| (def.base.magic_id, row))
}

/// What starts a passive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The player lost HP and holds `health` of `max_health`.
    HealthLost {
        /// Its HP now.
        health: i32,
        /// Its maximum.
        max_health: i32,
    },
    /// The player killed another unit.
    Kill,
}

/// Whether `event` starts the passive `def` whose row is `row`. Kind 177 stands on two passives of the
/// Bounty Hunter: `Who is next` is told apart by its enemy moral.
fn starts(def: &MagicDef, row: &MagicType4, event: Event) -> bool {
    let below = |percent: i64| {
        matches!(event, Event::HealthLost { health, max_health }
            if i64::from(health).saturating_mul(PERCENT)
                <= i64::from(max_health).saturating_mul(percent))
    };
    match BuffType(row.buff_type) {
        BuffType::UNDYING => below(LOW_HEALTH_PERCENT),
        BuffType::CRITICAL if is_offensive(def.base.target) => event == Event::Kill,
        BuffType::CRITICAL => below(CRITICAL_HEALTH_PERCENT),
        BuffType::IMMORTAL | BuffType::ATTACK_AFTER_KILL => event == Event::Kill,
        _ => false,
    }
}

/// What the engine does with the learned passive `def` whose row is `row`, in words: the event that puts
/// the row on the player ([`starts`]), or the critical chance a learned `Deadly Touch` (178) gives every
/// skill hit (`crate::magic::critical`); `None` for a passive neither reads. For the skill matrix
/// (`crate::audit`), which asks the engine instead of keeping a list.
pub fn trigger(def: &MagicDef, row: &MagicType4) -> Option<&'static str> {
    let low = Event::HealthLost {
        health: 1,
        max_health: i32::try_from(PERCENT).unwrap_or(i32::MAX),
    };
    if starts(def, row, Event::Kill) {
        Some("its row on the player after a kill")
    } else if starts(def, row, low) {
        Some("its row on the player at low HP")
    } else if BuffType(row.buff_type) == BuffType::CRITICAL_PASSIVE {
        Some("a chance of a critical skill hit while learned, not with a bow")
    } else {
        None
    }
}

/// The learned passives of `owner` that `event` starts, by number.
pub fn started<'a>(
    owner: &Player,
    event: Event,
    content: &'a Content,
) -> Vec<(&'a MagicDef, &'a MagicType4)> {
    let magic = &content.magic;
    magic
        .defs()
        .filter(|def| def.base.first_effect_type == 0 && def.base.class == Some(owner.class))
        .filter_map(|def| Some((def, magic.type4_row_of(def.base.magic_id)?)))
        .filter(|(def, row)| starts(def, row, event) && active::active(owner, def).is_ok())
        .filter(|(def, row)| {
            BuffType(row.buff_type) != BuffType::CRITICAL
                || is_offensive(def.base.target)
                || !wields_bow(owner, &content.items)
        })
        .collect()
}
