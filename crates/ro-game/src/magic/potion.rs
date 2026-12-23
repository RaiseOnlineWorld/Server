//! The consumable locks (the E2E-A fix round, 2026-12-15; K164, K166, K168, K170;
//! `docs/phase-3/official-session-mining.md` "Potion refusals re-examined").
//!
//! **The buckets come from the skill table's fields** (K166, K168, K170; no cooldown group column
//! exists in MAGIC or the item table):
//!
//! | Field | Value | Bucket |
//! |---|---|---|
//! | `MAGIC.Skill` (`skill_page_id`) | 0 | a consumable, not a class skill |
//! | `MAGIC.Type1` (`first_effect_type`) | 3 | its first effect is a `MAGIC_TYPE3` row |
//! | `MAGIC_TYPE3.DirectType` | 111, 112 | instant HP / MP: potions and fish foods, the normal lock |
//! | | 114 | rejuvenation (HP and MP), the rejuvenation lock |
//! | | 1, 2 | HP / MP over time |
//! | `MAGIC_TYPE3.TimeDamage`, `Duration` | above 0 | a heal over time |
//!
//! **The potion locks** ([`lock_of`]): a consumable of a potion direct type is in the lock of its
//! family: 111 (health) and 112 (mana) share the normal lock, 114 (the rejuvenation potions) has
//! its own (K164's split, written in [`super::type3::potion_family`]: no table maps a direct type
//! to a family). Every consumable of a family shares the lock, potions and foods alike: the fish
//! foods of direct types 111 and 112 (Flounder 112, Pigfish, Seabass and Mullet 111) are in the
//! normal lock, as the fan-site note says (`docs/research/riserehberi/riserehberi.sql:19460`: a
//! Flounder and a Great mana potion cannot be used together). A class skill (`Skill` other than 0)
//! is in no lock, whatever its direct type.
//!
//! - **The lock runs for the used row's own `ReCastTime`** (K164, K168): a landed potion stamps its
//!   own id with it ([`stamped`]), and while a stamp of a potion of its family runs, a potion is
//!   refused ([`on_cooldown`]): a health potion holds the family for 2.0 s, a fish for 2.5 s, a
//!   rejuvenation potion its family for 60 s. **Observed** for the health and mana potions: of the
//!   81 captured potion requests, the 10 refused lie 0.66-2.01 s after the last accepted one and
//!   the 71 accepted at least 2.15 s after it (their rows' `ReCastTime` is 2.0 s).
//! - The stamp is exact, without `CooldownGracePercent`: the official window lies between 2.01 and
//!   2.15 s, which a stamp of 1.8 s would undercut. The comparison is exact on the server's clock;
//!   against the client's send times it moves by the arrival jitter (about ±0.03 s) and by the wait
//!   for the 30 Hz tick on each side (0-33 ms), about ±0.06 s in all (registered).
//!
//! **One heal over time** (K168, K170; [`is_consumable_heal_over_time`]): a consumable whose type-3
//! row restores over time (in the build: Catfish, Pinfish, the four HP Recovery potions, the
//! Superior Rejuvenation Potion; Squid, Red Snapper and the four MP Recovery potions are not built,
//! G-P3-84) is refused while one already runs on its target ([`heal_over_time_active`]). Gate 8b
//! and the apply-time judge read the same predicate. An instant potion and a class skill's heal over
//! time are outside the rule (riserehberi:19461; K170). Every such row of the build is a self cast.
//!
//! A refusal of either is normal play (the client gates only the same magic id, re-mine finding 5):
//! s2c 0x20 `failed_type` 0, nothing consumed, no violation. Every other skill keeps only its own
//! stamp (potions were accepted 0.05 s after a `Superior Impact` and during an open `Therapy` cast,
//! finding 4). The cooldowns are reset by a zone or channel change (K168: the unit's combat state
//! starts empty at each entry).

use std::time::{Duration, Instant};

use ro_content::{MagicDef, MagicEffect, MagicTable, MagicType3};

use super::state::{Cooldowns, OverTimeKind, OverTimeSlot};
use super::type3;

/// The percent base.
const PERCENT: u32 = 100;
/// `MAGIC.Skill` of a consumable (no class skill page).
const CONSUMABLE_SKILL_PAGE: i32 = 0;
/// `MAGIC.Type1` of a `MAGIC_TYPE3` first effect.
const TYPE_VITAL: u8 = 3;

/// The family of a potion's direct type, its lock (K164, K168).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PotionFamily {
    /// The health and mana rows (`direct_type` 111, 112): potions and foods.
    Normal,
    /// The rejuvenation potions (`direct_type` 114).
    Rejuvenation,
}

/// The type-3 first row of a consumable (`Skill` 0, `Type1` 3; module documentation): `None` for a
/// class skill or another first effect.
fn consumable_row(def: &MagicDef) -> Option<&MagicType3> {
    if def.base.skill_page_id != CONSUMABLE_SKILL_PAGE || def.base.first_effect_type != TYPE_VITAL {
        return None;
    }
    match &def.first {
        Some(MagicEffect::Vital(row)) => Some(row),
        _ => None,
    }
}

/// The lock of `def`, the family of its first row's direct type: `None` for a skill that is no
/// consumable of a potion direct type.
pub fn lock_of(def: &MagicDef) -> Option<PotionFamily> {
    consumable_row(def).and_then(type3::potion_family)
}

/// Whether `def` is on cooldown at `now` for a unit with `cooldowns` (gate 9, the apply-time
/// judge): its own stamp runs, or `def` is a potion and a stamp of a potion of its family runs.
pub fn on_cooldown(
    cooldowns: &Cooldowns,
    def: &MagicDef,
    magic: &MagicTable,
    now: Instant,
) -> bool {
    if cooldowns.until(def.base.magic_id, now).is_some() {
        return true;
    }
    let Some(lock) = lock_of(def) else {
        return false;
    };
    cooldowns.any_running(now, |id| magic.get(id).and_then(lock_of) == Some(lock))
}

/// The cooldown a landing of `def` stamps for its `ReCastTime` `cooldown`: a potion's exactly, any
/// other skill's less `grace_percent` (`CooldownGracePercent`, so that the server is never
/// stricter than the client; `guessed (HDKO)`).
pub fn stamped(def: &MagicDef, cooldown: Duration, grace_percent: u32) -> Duration {
    if lock_of(def).is_some() {
        return cooldown;
    }
    let kept = PERCENT.saturating_sub(grace_percent);
    // `kept` is at most 100: a product that overflows keeps the whole cooldown (final review A I-3).
    crate::deadline::scaled(cooldown, kept).unwrap_or(cooldown)
}

/// Whether `def` is a consumable's heal over time (K168, K170): a consumable (`Skill` 0, `Type1` 3)
/// whose type-3 row restores over time ([`type3::restores_over_time`]). Gate 8b and the apply-time
/// judge both read it.
pub fn is_consumable_heal_over_time(def: &MagicDef) -> bool {
    consumable_row(def).is_some_and(type3::restores_over_time)
}

/// Whether `slots` (a unit's over-time slots) hold a running consumable heal over time (K168).
pub fn heal_over_time_active(slots: &[OverTimeSlot], magic: &MagicTable) -> bool {
    slots.iter().any(|slot| {
        slot.kind != OverTimeKind::Damage
            && magic
                .get(slot.magic)
                .is_some_and(is_consumable_heal_over_time)
    })
}
