//! The world of the cast tests: Task 24's hand-ticked instance (`../combat/world.rs`) with the
//! skills of [`crate::rows`], the potion and arrow items, and a Paladin of level 82 3 m from the
//! monster: P82's profile (`official-session-mining.md` §1: attack 1332, HP 4154, MP 3336).

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{ItemDef, MagicBase, MagicEffect, Nation, PlayerClass};
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::SkillShortcut;
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType};
use ro_protocol::tcp::SkillCast;
use ro_util::{ItemId, ItemSerial};

use crate::rows::{ARROW_ITEM, FOOD_ITEM, HEALTH_POTION_ITEM, SPEAR_ITEM};
use crate::world::{self, World};

/// The character id of the caster.
pub const CASTER: i64 = 7;

/// A club and a vest of 10 000 durability, for the repairs.
pub const WORN_CLUB: i32 = 974_190_236;
pub const WORN_VEST: i32 = 210_010_004;
/// `Lamb Cutlet`, `Meat Skewer`: a food that repairs, several pieces in one stack.
pub const FOOD: i32 = 650_006_200;

/// A countable item row (a potion, an arrow).
pub fn stackable(id: i32) -> ItemDef {
    crate::item_rows::def(id, |d| {
        d.item.countable = 1;
        d.item.kind = 0;
    })
}

/// The caster's world.
pub struct Cast {
    /// The instance.
    pub w: World,
    /// The caster.
    pub p: PlayerId,
}

/// Every skill of [`crate::rows`] the tests use.
pub fn every_skill() -> Vec<(MagicBase, Vec<MagicEffect>)> {
    vec![
        crate::rows::superior_impact(),
        crate::rows::sprint(),
        crate::rows::chosen(),
        crate::rows::healing_spring(),
        crate::rows::holy_shock_ii(),
        crate::rows::great_health_potion(),
        crate::rows::arrow_shower(),
        crate::rows::rapid_arrow(),
        crate::rows::tripple_shot(),
    ]
}

impl Cast {
    /// The world of `skills` with RNG seed 1; the monster has `monster_hp`.
    pub fn new(skills: Vec<(MagicBase, Vec<MagicEffect>)>, monster_hp: i32) -> Self {
        Self::with_items(skills, monster_hp, [])
    }

    /// [`Self::new`] with the item rows `items` too.
    pub fn with_items(
        skills: Vec<(MagicBase, Vec<MagicEffect>)>,
        monster_hp: i32,
        items: impl IntoIterator<Item = ItemDef>,
    ) -> Self {
        Self::with_content(skills, monster_hp, |builder| {
            items.into_iter().fold(builder, |b, item| b.item_def(item))
        })
    }

    /// [`Self::new`] on content that `more` completes.
    pub fn with_content(
        skills: Vec<(MagicBase, Vec<MagicEffect>)>,
        monster_hp: i32,
        more: impl FnOnce(ContentBuilder) -> ContentBuilder,
    ) -> Self {
        Self::with(skills, world::content(monster_hp), more)
    }

    /// The world of `skills` whose monster of 20,000 HP has the `npc_rank` `rank`.
    pub fn ranked(skills: Vec<(MagicBase, Vec<MagicEffect>)>, rank: i32) -> Self {
        let mut stat = world::stat(20_000);
        stat.rank = Some(ro_content::Stat {
            value: rank,
            status: ro_content::ValueStatus::Guessed,
        });
        let builder = crate::common::content_builder(crate::common::dorion())
            .spawn_point(world::slot(world::HOME))
            .npc_stat(stat)
            .npc(world::template());
        Self::with(skills, builder, |builder| builder)
    }

    /// The world of `skills` over the content of `builder` that `more` completes.
    fn with(
        skills: Vec<(MagicBase, Vec<MagicEffect>)>,
        builder: ContentBuilder,
        more: impl FnOnce(ContentBuilder) -> ContentBuilder,
    ) -> Self {
        let mut builder = builder
            .item_def(stackable(HEALTH_POTION_ITEM))
            .item_def(stackable(crate::rows::MANA_POTION_ITEM))
            .item_def(stackable(crate::rows::REJUVENATION_ITEM))
            .item_def(stackable(crate::rows::CATFISH_ITEM))
            .item_def(stackable(crate::rows::HP_RECOVERY_ITEM))
            .item_def(stackable(FOOD_ITEM))
            .item_def(stackable(ARROW_ITEM))
            .item_def(stackable(SPEAR_ITEM))
            .item_def(crate::item_rows::def(crate::rows::QUIVER_ITEM, |d| {
                d.item.kind = 255;
                d.item.duration = 1;
            }))
            .item_def(crate::item_rows::club(WORN_CLUB, 88, 0, 0))
            .item_def(crate::item_rows::armour(WORN_VEST, 4, 20))
            .item_def(stackable(FOOD));
        for (item, uses) in crate::rows::PACKS {
            builder = builder.item_def(crate::item_rows::def(item, |d| {
                d.item.kind = 255;
                d.item.duration = uses;
            }));
        }
        let food = skills
            .iter()
            .any(|s| s.0.required_item == Some(ItemId(FOOD_ITEM)));
        let ids: Vec<i32> = skills.iter().map(|s| s.0.magic_id.0).collect();
        for (base, rows) in skills {
            builder = builder.magic_def(base, rows);
        }
        let mut w = World::new(more(builder), 1);
        let p = w.add_player(CASTER, 300.0);
        let player = w.instance.player_mut(p).unwrap();
        player.class = PlayerClass::Paladin;
        player.nation = Nation::Karus;
        player.unit.faction = Faction(Nation::Karus);
        player.level = 82;
        player.skill_points = [0; 11];
        player.skill_points[5] = 50;
        player.skill_points[6] = 82;
        player.skill_points[8] = 10;
        player.unit.max_health = 4154;
        player.unit.health = 4154;
        player.unit.max_mana = 3336;
        player.unit.mana = 3336;
        player.derived.total_hit = 1332;
        player.skill_bar = ids
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: 0,
                slot,
                fill: [0, 0],
                skill,
            })
            .collect();
        let mut cast = Self { w, p };
        if food {
            cast.give(20, FOOD_ITEM, 100, 9_000_099);
        }
        cast
    }

    /// The caster's unit.
    pub fn unit(&self) -> &ro_game::unit::Unit {
        self.w.unit(UnitRef::Player(self.p))
    }

    /// The caster, mutable.
    pub fn player_mut(&mut self) -> &mut ro_game::player::Player {
        self.w.instance.player_mut(self.p).unwrap()
    }

    /// The monster's HP.
    pub fn monster_hp(&self) -> i32 {
        self.w.monster().unit.health
    }

    /// The effects c2s 0x19 `cast` proposes now (compute, read-only).
    pub fn judge(&self, cast: &SkillCast) -> Vec<Effect> {
        let now = self.w.clock_now();
        let placed = self.w.instance.player(self.p).unwrap();
        ro_game::magic::on_cast(&self.w.instance.view(), self.p, placed, cast, now)
    }

    /// Sends `cast` and runs one tick.
    pub fn send(&mut self, cast: SkillCast) {
        self.w.send(CASTER, TcpMessage::SkillCast(cast));
        self.w.step();
    }

    /// Advances the clock by `d` (ticks of 50 ms).
    pub fn wait(&mut self, d: Duration) {
        self.w.run(d);
    }

    /// Places `amount` pieces of `item` in inventory slot `index`.
    pub fn give(&mut self, index: u16, item: i32, amount: u32, serial: i64) {
        let at = SlotRef::new(Container::Inventory, index).unwrap();
        self.player_mut()
            .inventory
            .place(
                at,
                ItemInstance::plain(ItemSerial(serial), ItemId(item), amount, 0),
                true,
            )
            .unwrap();
    }

    /// The pieces of `item` in the inventory.
    pub fn count(&self, item: i32) -> u32 {
        self.w
            .instance
            .player(self.p)
            .unwrap()
            .player
            .inventory
            .iter(Container::Inventory)
            .filter(|(_, i)| i.item == ItemId(item))
            .map(|(_, i)| i.amount)
            .sum()
    }
}

impl World {
    /// The clock's time now.
    pub fn clock_now(&self) -> Instant {
        use ro_util::Clock;
        self.clock.now()
    }
}

/// c2s 0x19 of `skill` at the actor `target` (mode 1, AIRep) in `phase`.
pub fn targeted(phase: MagicOpcodeBluePrint, skill: i32, target: u64) -> SkillCast {
    SkillCast {
        phase,
        cast_mode: MagicSendType::Target,
        skill_id: u32::try_from(skill).unwrap(),
        target_actor_id: Some(target),
        target_registry: Some(ReplicationType::AiRep),
        target_location_x: Some(0.0),
        target_location_y: Some(0.0),
        target_location_z: Some(0.0),
        target_pos_x: None,
        target_pos_y: None,
        target_pos_z: None,
    }
}

/// c2s 0x19 of `skill` at the point `at` (mode 2; the zero point is a self cast) in `phase`.
pub fn at_point(phase: MagicOpcodeBluePrint, skill: i32, at: Vec3) -> SkillCast {
    SkillCast {
        phase,
        cast_mode: MagicSendType::TargetLocation,
        skill_id: u32::try_from(skill).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(f64::from(at.x)),
        target_pos_y: Some(f64::from(at.y)),
        target_pos_z: Some(f64::from(at.z)),
    }
}

/// A self cast (mode 2 with the zero point, as every decoded self cast) in `phase`.
pub fn on_self(phase: MagicOpcodeBluePrint, skill: i32) -> SkillCast {
    at_point(phase, skill, Vec3::ZERO)
}

/// Phase 1.
pub const CASTING: MagicOpcodeBluePrint = MagicOpcodeBluePrint::MagicCasting;
/// Phase 3.
pub const EFFECTING: MagicOpcodeBluePrint = MagicOpcodeBluePrint::MagicEffecting;

/// The refusal of the s2c 0x20 among `effects` (including those inside a landing).
pub fn result_of(effects: &[Effect]) -> Option<Option<ro_protocol::enums::SkillFailedType>> {
    flatten(effects).into_iter().find_map(|e| match e {
        Effect::CastResult { refusal, .. } => Some(refusal),
        _ => None,
    })
}

/// `effects` with the effects of every landing in place of the landing, in order.
pub fn flatten(effects: &[Effect]) -> Vec<Effect> {
    let mut out = Vec::new();
    for e in effects {
        match e {
            Effect::CastLanding(landing) => out.extend(flatten(&landing.effects)),
            other => out.push(other.clone()),
        }
    }
    out
}

/// The labels `label` gives `effects` in order: a landing's effects in its place, its item's Consume
/// as "item" where the Consume's records go ([`ro_game::magic::landing::LandingItem::records_at`]).
pub fn labels(
    effects: &[Effect],
    label: &dyn Fn(&Effect) -> Option<&'static str>,
) -> Vec<&'static str> {
    let mut out = Vec::new();
    for e in effects {
        let Effect::CastLanding(landing) = e else {
            out.extend(label(e));
            continue;
        };
        let at = landing.item.map(|item| item.records_at);
        for (i, inner) in landing.effects.iter().enumerate() {
            if at == Some(i) {
                out.push("item");
            }
            out.extend(label(inner));
        }
        if at.is_some_and(|at| at >= landing.effects.len()) {
            out.push("item");
        }
    }
    out
}

/// Whether `effects` record a violation.
pub fn has_violation(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Violation(_)))
}

/// A `tracing` writer that keeps every line (the instance logs on the test's thread).
#[derive(Clone, Default)]
pub struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    /// Everything written so far.
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// The lines of `level` that contain `text`.
    pub fn lines(&self, level: &str, text: &str) -> Vec<String> {
        self.text()
            .lines()
            .filter(|l| l.contains(level) && l.contains(text))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Captures the log lines of the test's thread until the guard drops.
pub fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}
