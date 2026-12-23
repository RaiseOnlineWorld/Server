//! Type 2, arrows: the release on c2s 0x21 and the projectile ledger (plan Phase 3 Tasks 25, 25b;
//! `fsd` §6.3, §10; study S21, `magst` §2.6; `blk3` R3-06 "projectile leg"). The damage is Task 24's
//! type-2 leg of `get_damage` (also for the six arrow-area skills whose `Type1` is 3, `fsd` §5.2),
//! one call per arrow.
//!
//! **The wire** (R3-06, static decompile; `official-session-mining.md` §13, 42 casts of another
//! player's archer): c2s 0x19 phase 1 opens the cast, the client's c2s 0x21/0x01 (or 0x21/0x02
//! without a target) reports the release, the server answers one s2c 0x21 `magic_attack_arrow_apply`
//! per cast to the caster and its observers, then one s2c 0x14 on the target per landed arrow, up to
//! `NeedArrow`. The client reports the shot, never the hit: the server decides the landing, and a
//! miss sends nothing.
//!
//! **The release** ([`release`]) is a landing judged at apply ([`super::landing`]): its MP, all its
//! arrows (`FlySkillConsume`, [`super::costs::release_costs`]) and its cooldown are taken once, with
//! the effects, or the release is refused with s2c 0x20 and nothing changes. It pushes one ledger
//! record per paid arrow and queues the volley.
//!
//! **The volley** ([`volley`], `guessed (HDKO)` structure): the arrows land in the compute of the tick
//! after the release (the official s2c 0x14 follow the s2c 0x21 by 0.06 to 0.2 s; our flight is one
//! tick, registered: the flight time by distance ÷ `content.magic_flying_effect` velocity is not
//! built), each as one `GetDamage` on the target with its own hit roll (the body divides its chance
//! bonus by `SpellCount` = `NeedArrow`, `fsd` §6.4 step E: one call per arrow). Each landing consumes
//! one ledger record, so a volley never deals more than it bought; a record expires after
//! [`ARROW_RECORD_LIFE`]; a landing on a corpse does nothing (the damage path's guard) and repeats no
//! reward. The skill's second effect and the hidden stun row land with each arrow that hits (every
//! arrow skill with a second effect has one arrow); `Explosive Bolt`'s lands around the target
//! ([`explosion`]).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{MagicDef, MagicEffect, MagicId, MagicType3};

use super::cast::{CastPlan, Caster, Resolved};
use super::costs::{ReleaseInputs, arrow_count, release_costs};
use super::landing::{Landing, LandingInputs, LandingItem};
use super::riders;
use super::row_effects::{row_effects, weapon_hit};
use super::settings::MagicSettings;
use super::type3;
use crate::combat::CombatSettings;
use crate::combat::attack::fields_of;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::unit::UnitRef;

/// The percent base.
const PERCENT: u32 = 100;
/// `DirectType` 201: an explosion around the arrow's target (`Explosive Bolt`).
const DIRECT_EXPLOSION: i32 = 201;

/// How long a paid arrow can land after its release: HDKO's `kArrowExpirationMs` 2500
/// (`hdko/game/common/constants/Magic.h:1229`), `guessed (HDKO)` (K155: a named constant). Our volley
/// lands one tick after the release, far inside it.
pub const ARROW_RECORD_LIFE: Duration = Duration::from_millis(2500);

/// The least time between two releases of a unit: HDKO's `kArcheryReleaseFloorMs` 250
/// (`hdko/game/magic/MagicUnit.h:96`, `MagicEngine.cpp:4313-4315`; `hdko-archer-mage-skills.md` §2.4,
/// adapted: judged at the release, answered with s2c 0x20), `guessed (HDKO)` (K155: a named
/// constant). It bounds the cooldown-free arrow skills (50 of the 82, `Penta Shot` among them) to
/// one volley per 250 ms (Task 25b review I-1).
pub const ARCHERY_RELEASE_FLOOR: Duration = Duration::from_millis(250);

/// One paid arrow in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrowRecord {
    /// The skill that paid it.
    pub magic: MagicId,
    /// When it can no longer land.
    pub expires_at: Instant,
}

/// The paid arrows of a unit (changed only in apply).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArrowLedger {
    records: Vec<ArrowRecord>,
    /// The end of the archery release floor of the last release ([`ARCHERY_RELEASE_FLOOR`]).
    floor_until: Option<Instant>,
}

impl ArrowLedger {
    /// Pushes `count` records of `magic` that expire at `expires_at` (one release).
    pub fn release(&mut self, magic: MagicId, count: u32, expires_at: Instant) {
        for _ in 0..count {
            self.records.push(ArrowRecord { magic, expires_at });
        }
    }

    /// Whether a landing of `magic` at `now` finds an unexpired record (read-only: compute).
    pub fn has_record(&self, magic: MagicId, now: Instant) -> bool {
        self.live(magic, now) > 0
    }

    /// The unexpired records of `magic` at `now` (read-only: compute).
    pub fn live(&self, magic: MagicId, now: Instant) -> usize {
        self.records
            .iter()
            .filter(|r| r.magic == magic && r.expires_at > now)
            .count()
    }

    /// Consumes one unexpired record of `magic` at `now` (apply); `false` when there is none: the
    /// landing deals nothing. Expired records are dropped.
    pub fn land(&mut self, magic: MagicId, now: Instant) -> bool {
        self.records.retain(|r| r.expires_at > now);
        match self.records.iter().position(|r| r.magic == magic) {
            Some(index) => {
                self.records.remove(index);
                true
            }
            None => false,
        }
    }

    /// Whether a release at `now` falls within the release floor of the last one (read-only).
    pub fn within_floor(&self, now: Instant) -> bool {
        self.floor_until.is_some_and(|until| now < until)
    }

    /// Stamps the release floor of a release at `at` (apply).
    pub fn stamp_floor(&mut self, at: Instant) {
        self.floor_until = Some(crate::deadline::lock_until(at, ARCHERY_RELEASE_FLOOR));
    }

    /// The records in flight.
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// `true` if no arrow is in flight.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// A released volley waiting for the next tick's compute (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volley {
    /// Who released it.
    pub caster: UnitRef,
    /// The skill.
    pub magic: MagicId,
    /// The aimed target.
    pub target: UnitRef,
    /// The paid arrows.
    pub count: u32,
}

/// The release of the arrow skill `def` planned as `plan` (c2s 0x21; module documentation): one
/// [`Effect::CastLanding`] whose apply judges and takes the MP, `UseItem` × `NeedArrow` and the
/// cooldown (`FlySkillConsume`, `fsd` §10) with its effects: s2c 0x21 to the caster and its
/// observers, the MP record, the cooldown, the ledger records and the volley, the item's records,
/// and s2c 0x20 last (a registered guess: the caster's result of the cast, as every cast's).
pub fn release(inputs: &LandingInputs<'_, '_>, def: &MagicDef, plan: &CastPlan) -> Effect {
    let caster = inputs.caster;
    let base = &def.base;
    let magic = base.magic_id;
    let row = inputs.view.content().magic.type2_row_of(magic);
    let costs = release_costs(
        base,
        row,
        ReleaseInputs {
            cooldown_stamp_on: inputs.settings.cooldown_stamp_on,
            instant_cast: false,
        },
    );
    let target = match plan.target {
        Resolved::Single(unit) if unit != caster.who => Some(unit),
        _ => None,
    };
    let player = match caster.who {
        UnitRef::Player(id) => Some(id),
        _ => None,
    };
    let mana_cost = if caster.owner.is_some() {
        costs.mana
    } else {
        0
    };
    let mut effects = Vec::with_capacity(6);
    effects.push(Effect::AnnounceArrow {
        caster: caster.who,
        magic,
        target,
    });
    if let Some(id) = player
        && mana_cost != 0
    {
        effects.push(Effect::SendOwnMana { player: id });
    }
    if let Some(cooldown) = costs.cooldown {
        let kept = PERCENT.saturating_sub(inputs.settings.cooldown_grace_percent);
        // `kept` is at most 100: a product that overflows keeps the whole cooldown.
        let stamped = crate::deadline::scaled(cooldown, kept).unwrap_or(cooldown);
        effects.push(Effect::StartCooldown {
            unit: caster.who,
            magic,
            until: crate::deadline::lock_until(inputs.now, stamped),
        });
    }
    let count = u32::from(arrow_count(base, row));
    effects.push(Effect::ArrowsReleased {
        unit: caster.who,
        magic,
        count,
        expires_at: crate::deadline::lock_until(inputs.now, ARROW_RECORD_LIFE),
        target,
    });
    let item = match (player, costs.item) {
        (Some(id), Some((item, count))) if caster.owner.is_some() => Some(LandingItem {
            player: id,
            item,
            count,
            slot: None,
            records_at: effects.len(),
        }),
        _ => None,
    };
    effects.push(Effect::CastResult {
        caster: caster.who,
        magic,
        refusal: None,
    });
    Effect::CastLanding(Box::new(Landing {
        caster: caster.who,
        magic,
        at: inputs.now,
        mana_cost,
        item,
        buff_gate: None,
        // An arrow release never revives its caster (Task 31).
        revives_caster: false,
        effects,
        open_cast: plan.opened_at,
        release: true,
    }))
}

/// The landing of a released volley in the compute of the tick after its release (module
/// documentation): as many arrows as the caster's ledger still holds for it, at most the volley's,
/// each one `GetDamage` on the target ([`Effect::SkillHit`] with `arrow`, which consumes a record);
/// an arrow that hits also carries the second effect and the hidden stun row. The draws are replayed
/// once. Nothing when the caster, the target or the skill is gone.
pub fn volley(view: &InstanceView<'_>, volley: &Volley, now: Instant) -> Vec<Effect> {
    let content = view.content();
    let Some(def) = content.magic.get(volley.magic) else {
        return Vec::new();
    };
    let Some(unit) = view.unit(volley.caster) else {
        return Vec::new();
    };
    let Some(mut fields) = fields_of(view, volley.caster) else {
        return Vec::new();
    };
    fields.rune_critical_ready_at = unit.combat.rune_critical_ready_at;
    let Some(place) = view.unit(volley.target).map(|target| target.position) else {
        tracing::debug!(
            magic_id = volley.magic.0,
            "volley of a target that left: nothing lands"
        );
        return Vec::new();
    };
    let owner = match volley.caster {
        UnitRef::Player(id) => view.player(id).map(|p| &p.player),
        _ => None,
    };
    let caster = Caster {
        who: volley.caster,
        unit,
        owner,
        fields: &fields,
    };
    let inputs = LandingInputs {
        view,
        caster: &caster,
        settings: MagicSettings::from_mechanics(&content.mechanics),
        combat: CombatSettings::from_mechanics(&content.mechanics),
        now,
        item_slot: None,
    };
    let plan = CastPlan {
        target: Resolved::Single(volley.target),
        cast_bar: false,
        timing: None,
        opened_at: None,
        point: None,
    };
    let arrows = unit.combat.arrows.live(volley.magic, now);
    let count = usize::try_from(volley.count).map_or(arrows, |n| n.min(arrows));
    let mut streams = unit.streams;
    let before = streams;
    let mut effects = Vec::with_capacity(count * 2 + 1);
    for _ in 0..count {
        let Ok(hit) = weapon_hit(&inputs, def, volley.target, true, &mut streams) else {
            break;
        };
        let hits = matches!(
            &hit,
            Effect::SkillHit { outcome, .. } if outcome.refusal.is_none() && outcome.damage > 0
        );
        let mut arrow = vec![hit];
        if hits {
            let (second, plan) = match explosion(def, place) {
                Some((row, plan)) => (Some(MagicEffect::Vital(row)), plan),
                None => (def.second.clone(), plan),
            };
            if let Some(row) = &second
                && let Ok(rows) = row_effects(&inputs, def, row, &plan, &mut streams)
            {
                arrow.extend(rows);
            }
            riders::hidden_stun(&inputs, def, plan.target, &mut streams, &mut arrow);
        }
        effects.extend(arrow);
    }
    if !effects.is_empty() {
        effects.push(Effect::ReplayStreams {
            unit: volley.caster,
            before,
            after: streams,
        });
    }
    effects
}

/// The explosion of an arrow that hits at `place` (Phase 4 Task 38c, guessed): the second effect of `Explosive
/// Bolt` (direct type 201: "When the arrow hits the enemy it explodes", `Radius` 500, `FirstDamage` -100 of
/// lightning) as direct damage of its row on every enemy within the radius of the target, the target too.
/// `None` for any other second effect.
fn explosion(def: &MagicDef, place: Vec3) -> Option<(MagicType3, CastPlan)> {
    let Some(MagicEffect::Vital(row)) = &def.second else {
        return None;
    };
    if row.direct_type != DIRECT_EXPLOSION {
        return None;
    }
    let row = MagicType3 {
        direct_type: type3::DIRECT_HP,
        ..*row
    };
    let plan = CastPlan {
        target: Resolved::Area(place),
        cast_bar: false,
        timing: None,
        opened_at: None,
        point: None,
    };
    Some((row, plan))
}
