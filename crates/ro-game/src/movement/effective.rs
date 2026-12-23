//! The effective movement speed of a unit (K96): the base of its movement mode and every active
//! speed modifier, never a fixed base speed.
//!
//! The model follows the client (docs/phase-1/character-values.md §5b, peer BP bytecode):
//!
//! - The pawn's movement component has two speed fields: `MaxWalkSpeed` (450 cm/s, observed) and
//!   `MaxPlayerWalkSpeed` (150 cm/s, observed). The movement mode (`EWalkType`) picks the field
//!   (catalog facts `pawn.movement.run_base` / `.walk_base`, guessed K98 O-5); sitting is 0 (guessed,
//!   K98 O-5).
//! - A mount writes its `content.mount.speed` into `MaxWalkSpeed`: a base swap (verified), unit cm/s
//!   guessed (K98 O-4).
//! - The client keeps ONE speed factor (`SpeedPercend`, the movement component's `+0x101c`), which
//!   the Blueprint sets from the MAGIC_TYPE4 speed entries ([`crate::buff::speed::fold`]: the latest
//!   applied speed entry's `Speed / 100`, reset to 1.0 by a removal). The speed is base × slot
//!   (verified by a live read, G-P3-14).
//! - The freeze is a separate single slot (`SetFrezePlayer`: flag, causing skill, end; Task 28,
//!   [`crate::buff::Frozen`]): while it holds, the unit does not move (factor 0).
//!
//! So `effective = base(mode, mount-swapped) × slot`, or 0 while frozen. Every system that changes speed feeds the
//! unit's [`SpeedModifiers`] through a [`SpeedModifierSource`]; a source the server cannot compute
//! yet is reported in [`UnwiredSources`] and makes the speed unjudgeable (the check then never
//! rejects, K96). Unwired sources are gap-list items (Task 39).

use ro_content::MountTable;
use ro_protocol::enums::EWalkType;
use ro_protocol::facts;
use ro_util::ItemId;

/// Movement component field name of the catalog facts `pawn.movement.*_base`.
const FIELD_MAX_PLAYER_WALK_SPEED: &str = "MaxPlayerWalkSpeed";
/// `MAGIC_TYPE4.Speed` (and `content.magic_type_4.movement_speed_percent`): 100 = unchanged.
const SPEED_PERCENT_NEUTRAL: f32 = 100.0;

/// A source of speed modifiers (K96). The wired ones are listed by [`SpeedModifiers::sources`];
/// the others are known from the client data but not computed by the server yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SpeedSource {
    /// The mount: `content.mount.speed` replaces `MaxWalkSpeed` (K94 P7). Wired in Phase 1.
    Mount = 0,
    /// The MAGIC_TYPE4 speed slot `SpeedPercend` (skill buffs and debuffs, freeze/root). Wired as a
    /// slot in Phase 1; the skill system feeds it in Phase 3.
    SpeedSlot = 1,
    /// MAGIC_TYPE6 transform speed (`content.magic_type_6.movement_speed`). Not wired (Phase 3).
    Transform = 2,
    /// `SetFrezePlayer` root outside MAGIC_TYPE4. Never active: the stun event is its only caller in
    /// the client (G-P3-17, Phase 4 Task 23).
    Freeze = 3,
    /// Item set `IncMountSpeed` (`content.item_set.increase_mount_speed`, the recalc's
    /// `m_IncreaseMountSpeed`): wired by Phase 4 Task 13 as the upper bound of a rider's speed
    /// ([`SpeedModifiers::mount_bonus_percent`]).
    SetMountSpeedBonus = 4,
    /// Item set speed-debuff rates (`increase_speed_debuff_rate`, `decrease_speed_debuff_rate`).
    /// Not wired (Phase 4).
    SetSpeedDebuffRate = 5,
}

impl SpeedSource {
    /// Every source, in bit order of [`UnwiredSources`].
    pub const ALL: [Self; 6] = [
        Self::Mount,
        Self::SpeedSlot,
        Self::Transform,
        Self::Freeze,
        Self::SetMountSpeedBonus,
        Self::SetSpeedDebuffRate,
    ];

    /// The log value of the source.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mount => "mount",
            Self::SpeedSlot => "speed_slot",
            Self::Transform => "transform",
            Self::Freeze => "freeze",
            Self::SetMountSpeedBonus => "set_mount_speed_bonus",
            Self::SetSpeedDebuffRate => "set_speed_debuff_rate",
        }
    }

    const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// The speed fields of the pawn's movement component, in cm/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PawnSpeeds {
    /// `MaxWalkSpeed`: the run base; a mount writes it.
    pub max_walk_speed: f32,
    /// `MaxPlayerWalkSpeed`: the walk base.
    pub max_player_walk_speed: f32,
}

impl PawnSpeeds {
    /// The defaults of the in-world pawn (catalog facts, live read, observed).
    pub fn pawn_defaults() -> Self {
        Self {
            max_walk_speed: fact_speed(facts::PAWN_MOVEMENT_MAX_WALK_SPEED_CM_PER_S),
            max_player_walk_speed: fact_speed(facts::PAWN_MOVEMENT_MAX_PLAYER_WALK_SPEED_CM_PER_S),
        }
    }

    /// The field a catalog fact `pawn.movement.*_base` names. The fact is one of the two field names
    /// (the codegen test `facts.rs` refuses any other), so every name but `MaxPlayerWalkSpeed` is
    /// `MaxWalkSpeed`.
    fn field(&self, name: &str) -> f32 {
        if name == FIELD_MAX_PLAYER_WALK_SPEED {
            self.max_player_walk_speed
        } else {
            self.max_walk_speed
        }
    }
}

/// A speed fact in whole cm/s as f32. The facts are 150 and 450 (the codegen test `facts.rs` pins
/// them); a value outside the `i16` range would be a catalog error and becomes 0 (every move
/// refused, visible at once in the first real-client test), never a panic.
fn fact_speed(value: i64) -> f32 {
    i16::try_from(value).map_or(0.0, f32::from)
}

/// The terms the sources modify; the effective speed is `base(mode) × speed_factor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedTerms {
    /// The movement component's speed fields (a mount swaps `max_walk_speed`).
    pub pawn: PawnSpeeds,
    /// `SpeedPercend`: 1.0 when no speed effect is active.
    pub speed_factor: f32,
}

/// What a source did to the terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// The source is inactive or its effect is in the terms.
    Wired,
    /// The source is active but its effect could not be computed: the speed is unjudgeable.
    Unwired(SpeedSource),
}

/// One speed modifier source (K96): the extension point every system that changes movement speed
/// feeds (skills and buffs incl. the MAGIC speed types in Phase 3, debuffs and slows, items and set
/// bonuses in Phase 4). A new source becomes a field of [`SpeedModifiers`] that implements this
/// trait and is listed by [`SpeedModifiers::sources`]; until then it is reported in
/// [`UnwiredSources`].
pub trait SpeedModifierSource {
    /// Which source this is.
    fn source(&self) -> SpeedSource;
    /// Applies the source's current effect to `terms`.
    fn apply(&self, terms: &mut SpeedTerms) -> Applied;
}

/// The mount a unit rides (K94 P7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MountSpeed {
    /// The mount item's `content.mount.speed`, cm/s (unit guessed, K98 O-4).
    Known(f32),
    /// A mount item `content.mount` does not hold: its speed is unknown, so it cannot be judged.
    Unknown(ItemId),
}

impl MountSpeed {
    /// The speed of mount item `item` from `content.mount`.
    pub fn of(mounts: &MountTable, item: ItemId) -> Self {
        mounts.speed(item).map_or(Self::Unknown(item), Self::Known)
    }
}

impl SpeedModifierSource for Option<MountSpeed> {
    fn source(&self) -> SpeedSource {
        SpeedSource::Mount
    }

    fn apply(&self, terms: &mut SpeedTerms) -> Applied {
        match self {
            None => Applied::Wired,
            Some(MountSpeed::Known(speed)) => {
                terms.pawn.max_walk_speed = *speed;
                Applied::Wired
            }
            Some(MountSpeed::Unknown(_)) => Applied::Unwired(SpeedSource::Mount),
        }
    }
}

/// The client's one speed factor `SpeedPercend`: the buff layer's fold of the MAGIC_TYPE4 speed
/// entries ([`crate::buff::speed::fold`]); the freeze is a separate slot ([`SpeedModifiers::freeze`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeedSlot {
    /// No speed effect: factor 1.0.
    #[default]
    Neutral,
    /// The latest effect's `MAGIC_TYPE4.Speed` (100 = unchanged): factor `Speed / 100`.
    Percent(u16),
}

impl SpeedModifierSource for SpeedSlot {
    fn source(&self) -> SpeedSource {
        SpeedSource::SpeedSlot
    }

    fn apply(&self, terms: &mut SpeedTerms) -> Applied {
        terms.speed_factor = match self {
            Self::Neutral => 1.0,
            // base × pct, not base × (1 + pct), and no clamp: guessed (register).
            Self::Percent(percent) => f32::from(*percent) / SPEED_PERCENT_NEUTRAL,
        };
        Applied::Wired
    }
}

/// The sources a system reported active whose effect the server cannot compute yet (K96).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnwiredSources(u8);

impl UnwiredSources {
    /// Marks `source` active.
    pub fn insert(&mut self, source: SpeedSource) {
        self.0 |= source.bit();
    }

    /// Marks `source` inactive.
    pub fn remove(&mut self, source: SpeedSource) {
        self.0 &= !source.bit();
    }

    /// The first active source, if any.
    pub fn first(&self) -> Option<SpeedSource> {
        SpeedSource::ALL.into_iter().find(|s| self.0 & s.bit() != 0)
    }
}

/// The movement mode of a unit on foot that does not sit: a run. The server has no wire signal of the
/// client's walk/run toggle yet (gap list), so a player is taken to run, the fastest mode on foot
/// (guessed). A unit that stands up from sitting goes back to it (Task 29, [`crate::posture`]).
pub const ON_FOOT: EWalkType = EWalkType::Sprint;

/// The movement mode and the speed modifiers of a unit: what its effective speed is computed from.
/// Changed only in the apply phase, like the rest of the unit (R-ARCH-2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedModifiers {
    /// The movement mode (`PlayerWalkType`): [`ON_FOOT`], or `EWalkType::SitDown` while the unit
    /// sits (Task 29, [`crate::posture::write`]; K98).
    pub walk_type: EWalkType,
    /// The ridden mount, `None` on foot.
    pub mount: Option<MountSpeed>,
    /// The `SpeedPercend` slot.
    pub slot: SpeedSlot,
    /// The freeze slot (`SetFrezePlayer`, Task 28): while it holds, the unit does not move.
    pub freeze: Option<crate::buff::Frozen>,
    /// The sets' mount bonus (`m_IncreaseMountSpeed`, percent), set by every stat recalc (Phase 4
    /// Task 13). The client adds `Speed × bonus × 0.01` to a known mount's speed when a global switch
    /// is on (`0x14578B8B0`, verified; the switch `0x14BEEB69A` was not read), so a rider is judged
    /// against the upper bound `Speed × (100 + bonus) / 100`, which an honest client meets either way.
    /// The run cap the server pushes (s2c 0x24) stays the bare mount speed.
    pub mount_bonus_percent: u16,
    /// Active sources the server cannot compute yet.
    pub unwired: UnwiredSources,
}

impl Default for SpeedModifiers {
    fn default() -> Self {
        Self {
            walk_type: ON_FOOT,
            mount: None,
            slot: SpeedSlot::Neutral,
            freeze: None,
            mount_bonus_percent: 0,
            unwired: UnwiredSources::default(),
        }
    }
}

impl SpeedModifiers {
    /// Every wired source, in the order they apply: the base swap before the factor.
    pub fn sources(&self) -> [&dyn SpeedModifierSource; 2] {
        [&self.mount, &self.slot]
    }

    /// The run cap the client's `MaxWalkSpeed` holds: the pawn's run field after the sources that
    /// swap it (a mount), without the percent slot, which the client keeps in `SpeedPercend`. What
    /// s2c 0x24 carries ([`crate::movement::speed_push`], Task 23).
    pub fn max_walk_speed(&self) -> f32 {
        let mut terms = SpeedTerms {
            pawn: PawnSpeeds::pawn_defaults(),
            speed_factor: 1.0,
        };
        for source in self.sources() {
            // An unwired source leaves the field as it is; the check reports it on its own.
            let _applied = source.apply(&mut terms);
        }
        terms.pawn.max_walk_speed
    }

    /// The effective speed (K96): 0 while the freeze slot holds.
    pub fn effective(&self) -> EffectiveSpeed {
        let mut terms = SpeedTerms {
            pawn: PawnSpeeds::pawn_defaults(),
            speed_factor: 1.0,
        };
        let mut unwired = None;
        for source in self.sources() {
            if let Applied::Unwired(s) = source.apply(&mut terms) {
                unwired.get_or_insert(s);
            }
        }
        // The sets' mount bonus, as the upper bound of a known mount's speed (field documentation).
        if matches!(self.mount, Some(MountSpeed::Known(_))) && self.mount_bonus_percent > 0 {
            terms.pawn.max_walk_speed *= (SPEED_PERCENT_NEUTRAL
                + f32::from(self.mount_bonus_percent))
                / SPEED_PERCENT_NEUTRAL;
        }
        if self.freeze.is_some() {
            terms.speed_factor = 0.0;
        }
        let unwired = unwired.or_else(|| self.unwired.first());
        let base = match self.walk_type {
            EWalkType::Sprint | EWalkType::Mound => terms.pawn.field(facts::PAWN_MOVEMENT_RUN_BASE),
            EWalkType::Walk => terms.pawn.field(facts::PAWN_MOVEMENT_WALK_BASE),
            // Sitting: no movement (guessed, K98 O-5); a sitting player stands up before it moves
            // (Task 29, `crate::posture`).
            EWalkType::SitDown => 0.0,
        };
        EffectiveSpeed {
            cm_per_s: base * terms.speed_factor,
            unwired,
        }
    }
}

/// A unit's effective movement speed (K96).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectiveSpeed {
    /// cm/s (Unreal units per second) over the ground.
    pub cm_per_s: f32,
    /// The first active source the speed does not include; `None` when every active source is
    /// wired. While one is set, the speed check does not reject (K96).
    pub unwired: Option<SpeedSource>,
}
