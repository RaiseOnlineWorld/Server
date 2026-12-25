//! The items that raise what a kill gives (Phase 4 Task 37, K222): the seven experience boosts and the
//! battle point items of build 2026-12-04, cast from the inventory, with and without a premium. Amounts
//! are computed by hand from the rows.

use glam::Vec3;
use ro_content::{MagicEffect, NpcStat, PremiumKind, Stat, ValueStatus};
use ro_game::buff::BuffType;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::SkillShortcut;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EExpChangeProcessTye, MagicOpcodeBluePrint, MagicSendType, SkillMoral};
use ro_protocol::tcp::SkillCast;
use ro_util::{Exp, ItemId, ItemSerial};

use super::item_rows::def;
use super::world::{self, HOME, MAX_HEALTH, World};
use super::{BATTLE, FARM, XP, active, common, content_builder, rows};

/// An item: number, magic, `BuffType`, its amount (`ExpPct` or `SpecialAmount`), levels, uses.
#[derive(Debug, Clone, Copy)]
struct Boost {
    item: i32,
    magic: i32,
    kind: i32,
    amount: i32,
    levels: (i32, i32),
    uses: i32,
}

const fn experience(item: i32, magic: i32, amount: i32, levels: (i32, i32)) -> Boost {
    Boost {
        item,
        magic,
        kind: 11,
        amount,
        levels,
        uses: 1,
    }
}

const COMMON: Boost = experience(810_411_300, 30_028_688, 100, (1, 50));
const LEGENDARY: Boost = experience(810_411_900, 30_028_684, 15, (1, 85));
const EXPERIENCE: [Boost; 7] = [
    COMMON,
    experience(810_411_400, 30_028_687, 60, (1, 60)),
    experience(810_411_500, 30_028_686, 30, (1, 70)),
    experience(810_411_800, 30_028_685, 20, (1, 75)),
    LEGENDARY,
    experience(800_051_000, 30_028_691, 20, (0, 75)),
    experience(800_052_000, 30_028_689, 50, (0, 55)),
];
const VALOR: Boost = Boost {
    item: 800_027_000,
    magic: 30_028_180,
    kind: 55,
    amount: 10,
    levels: (60, 100),
    uses: 10,
};

/// The world of a monster of `level` with `experience`, player 1 of `level` 2 m from it with `boost` in
/// slot 0.
fn holding(boost: Boost, level: i32, experience: f32) -> (World, PlayerId) {
    holding_above(boost, level, 0, experience)
}

/// [`holding`] with the monster `above` levels below the player.
fn holding_above(boost: Boost, level: i32, above: i32, experience: f32) -> (World, PlayerId) {
    let stat = NpcStat {
        level: Some(Stat {
            value: level - above,
            status: ValueStatus::Guessed,
        }),
        experience: Some(Stat {
            value: experience,
            status: ValueStatus::Guessed,
        }),
        ..world::stat(MAX_HEALTH)
    };
    build(boost, level, content_builder(HOME).npc_stat(stat))
}

fn build(
    boost: Boost,
    level: i32,
    content: ro_content::test_support::ContentBuilder,
) -> (World, PlayerId) {
    let MagicEffect::Buff(mut row) = rows::buff(boost.magic, boost.kind, 100, 3600) else {
        unreachable!()
    };
    if boost.kind != 55 {
        row.experience_percent = boost.amount;
    } else {
        row.special_amount = boost.amount;
    }
    let types = (4, 0);
    let moral = SkillMoral::MoralSelf;
    let base = rows::base(
        boost.magic,
        0,
        0,
        0,
        boost.item,
        0.0,
        0.0,
        0.0,
        moral,
        types,
        100,
        9,
    );
    let item = def(boost.item, |d| {
        d.item.kind = 255;
        d.item.duration = boost.uses;
        d.item.required_level = boost.levels.0;
        d.required_maximum_level = boost.levels.1;
    });
    let builder = content
        .item_def(item)
        .magic_def(base, vec![MagicEffect::Buff(row)]);
    let mut w = World::new(builder, 7);
    let p = w.add_player(1, 200.0);
    let player = w.instance.player_mut(p).unwrap();
    player.level = level;
    player.skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: boost.magic,
    }];
    let piece = ItemInstance::plain(ItemSerial(1), ItemId(boost.item), 1, boost.uses);
    player.inventory.place(slot(), piece, false).unwrap();
    (w, p)
}

fn slot() -> SlotRef {
    SlotRef::new(Container::Inventory, 0).unwrap()
}

/// Player 1 uses the item; the uses it has left (0: gone).
fn press(w: &mut World, p: PlayerId, boost: Boost) -> i32 {
    w.send(
        1,
        TcpMessage::SkillCast(SkillCast {
            phase: MagicOpcodeBluePrint::MagicCasting,
            cast_mode: MagicSendType::TargetLocation,
            skill_id: u32::try_from(boost.magic).unwrap(),
            target_actor_id: None,
            target_registry: None,
            target_location_x: None,
            target_location_y: None,
            target_location_z: None,
            target_pos_x: Some(0.0),
            target_pos_y: Some(0.0),
            target_pos_z: Some(0.0),
        }),
    );
    w.step();
    let inventory = &w.instance.player(p).unwrap().player.inventory;
    inventory.get(slot()).map_or(0, |item| item.duration)
}

fn own(w: &mut World, p: PlayerId, kind: PremiumKind) {
    w.instance.player_mut(p).unwrap().premiums = active(kind, 15);
}

/// The experience of the monster's death by `p` alone.
fn kill(w: &mut World, p: PlayerId) -> i64 {
    let before = w.instance.player(p).unwrap().player.exp.0;
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: MAX_HEALTH,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert!(!w.monster().is_alive(), "vacuum guard");
    w.instance.player(p).unwrap().player.exp.0 - before
}

// covers-skill: buff-11
#[test]
fn every_boost_adds_its_percent_up_to_its_level_and_is_refused_above_it() {
    for boost in EXPERIENCE {
        let last = boost.levels.1.min(83);
        let (mut w, p) = holding(boost, last, 1000.0);
        assert_eq!(press(&mut w, p, boost), 0, "{boost:?}: its one use");
        assert_eq!(
            kill(&mut w, p),
            1000 + i64::from(boost.amount) * 10,
            "{boost:?}"
        );
        if last < boost.levels.1 {
            continue;
        }
        let (mut w, p) = holding(boost, last + 1, 1000.0);
        assert_eq!(press(&mut w, p, boost), 1, "{boost:?}: refused, kept");
        assert_eq!(kill(&mut w, p), 1000, "{boost:?}");
    }
}

/// Premium and boost are each their own truncated percent of the kill's experience, added: never one of
/// the other's result, and never one sum of percents.
#[test]
fn a_boost_and_a_premium_are_added() {
    // XP premium at level 30: 500 %.
    let (mut w, p) = holding(COMMON, 30, 1000.0);
    own(&mut w, p, XP);
    press(&mut w, p, COMMON);
    assert_eq!(kill(&mut w, p), 1000 + 5000 + 1000);
    // Of 33: 50 % is 16, 15 % is 4; 65 % together would be 21.
    let (mut w, p) = holding(LEGENDARY, 82, 33.0);
    own(&mut w, p, FARM);
    press(&mut w, p, LEGENDARY);
    assert_eq!(kill(&mut w, p), 33 + 16 + 4);
}

/// The cut by the level difference comes first and is rounded, then the bonuses: a Dire Boar's 55 at half
/// is 28 (not 27.5), six times that with the XP premium, and the boost's 100 % of 28.
#[test]
fn the_level_cut_is_rounded_before_the_bonuses() {
    let (mut w, p) = holding_above(COMMON, 30, 10, 55.0);
    own(&mut w, p, XP);
    press(&mut w, p, COMMON);
    assert_eq!(kill(&mut w, p), 28 * 7);
}

/// `Beef Bourguignon` (213): a kind of its own, so it runs beside the scroll (11), and both add up.
// covers-skill: buff-213 buff-11
#[test]
fn the_experience_food_runs_beside_the_scroll() {
    const FOOD: Boost = Boost {
        kind: 213,
        ..experience(650_012_580, 30_029_284, 10, (0, 100))
    };
    let (mut w, p) = holding(FOOD, 30, 1000.0);
    assert_eq!(press(&mut w, p, FOOD), 0);
    let scroll = ro_game::buff::Buff {
        kind: ro_game::buff::BuffType::EXPERIENCE,
        ..*w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .buffs
            .get(ro_game::buff::BuffType::FOOD_EXPERIENCE)
            .expect("the food runs")
    };
    assert_eq!(scroll.applied.experience_percent, 10);
    w.instance.player_mut(p).unwrap().unit.buffs.apply(scroll);
    assert_eq!(kill(&mut w, p), 1000 + 100 + 100);
}

/// `Napoleon Fish` (16): 10 % of the entry, added beside the premium's 25 %.
// covers-skill: buff-16
#[test]
fn the_gold_food_raises_what_is_picked_up() {
    const FISH: Boost = Boost {
        kind: 16,
        ..experience(650_004_360, 30_029_290, 10, (0, 100))
    };
    let entry = ro_game::loot::DropEntry {
        item: ro_game::loot::GOLD_ITEM,
        count: 109,
        ..ro_game::loot::DropEntry::EMPTY
    };
    let (mut w, p) = holding(FISH, 30, 1000.0);
    let gold = |w: &World| {
        let player = &w.instance.player(p).unwrap().player;
        ro_game::loot::pickup::gold_of(player, &entry, &w.content).0
    };
    assert_eq!(gold(&w), 109);
    press(&mut w, p, FISH);
    assert_eq!(gold(&w), 109 + 10);
    own(&mut w, p, BATTLE);
    assert_eq!(gold(&w), 109 + 10 + 27);
}

#[test]
fn a_boost_raises_only_what_a_kill_gives() {
    let (mut w, p) = holding(COMMON, 30, 1000.0);
    press(&mut w, p, COMMON);
    w.apply(vec![Effect::GainExp {
        player: p,
        amount: Exp(100),
        reason: EExpChangeProcessTye::None,
    }]);
    assert_eq!(w.instance.player(p).unwrap().player.exp, Exp(100));
}

#[test]
fn a_boost_the_player_grew_out_of_adds_nothing() {
    let (mut w, p) = holding(COMMON, 50, 1000.0);
    press(&mut w, p, COMMON);
    w.instance.player_mut(p).unwrap().level = 51;
    assert_eq!(kill(&mut w, p), 1000);
}

/// The battle points `p` and its victim hold after a kill: Dorion gives 50 and takes 50.
fn duel(w: &mut World, p: PlayerId) -> (i64, i64) {
    let victim = w.add_player(2, 250.0);
    w.instance.player_mut(victim).unwrap().loyalty = 100;
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(victim),
        killer: Some(UnitRef::Player(p)),
    }]);
    let loyalty = |id| w.instance.player(id).unwrap().player.loyalty;
    (loyalty(p), loyalty(victim))
}

// covers-skill: buff-55
#[test]
fn the_scroll_of_valor_adds_ten_battle_points_to_a_kill() {
    let (mut w, p) = holding(VALOR, 60, 1000.0);
    assert_eq!(press(&mut w, p, VALOR), 9);
    assert_eq!(press(&mut w, p, VALOR), 9, "it runs: no second use");
    assert_eq!(duel(&mut w, p), (60, 50));
    // The Battle premium's 20 beside it.
    let (mut w, p) = holding(VALOR, 82, 1000.0);
    own(&mut w, p, BATTLE);
    press(&mut w, p, VALOR);
    assert_eq!(duel(&mut w, p), (80, 50));
    // Below its level: refused, kept.
    let (mut w, p) = holding(VALOR, 59, 1000.0);
    assert_eq!(press(&mut w, p, VALOR), 10);
    assert_eq!(duel(&mut w, p), (50, 50));
}

/// Phase 6 Task 7b (P4-C13): a running `BuffType` 55 adds its `special_amount` to the battle points of a
/// rewarded player kill (`Player::boosted_battle_points`). Vacuum guard: the same world without the buff
/// gives Dorion's 50 alone.
// covers-skill: buff-55
#[test]
fn buff_55_raises_battle_points() {
    let (mut w, p) = holding(VALOR, 60, 1000.0);
    press(&mut w, p, VALOR);
    let buffs = &w.instance.player(p).unwrap().player.unit.buffs;
    assert!(buffs.get(BuffType::BATTLE_POINTS).is_some(), "it runs");
    assert_eq!(
        duel(&mut w, p),
        (50 + i64::from(VALOR.amount), 50),
        "the killer gains 50 and the buff's 10, the victim loses 50"
    );
    let (mut w, p) = holding(VALOR, 60, 1000.0);
    let buffs = &w.instance.player(p).unwrap().player.unit.buffs;
    assert!(buffs.get(BuffType::BATTLE_POINTS).is_none(), "no buff");
    assert_eq!(duel(&mut w, p), (50, 50));
}

#[test]
fn a_zone_without_a_reward_gives_no_points_of_the_scroll() {
    let zone = ro_content::ZoneDefinition {
        loyalty_source: 0,
        ..common::dorion()
    };
    let builder = common::content_builder(zone)
        .spawn_point(world::slot(HOME + Vec3::ZERO))
        .npc_stat(world::stat(MAX_HEALTH))
        .npc(world::template())
        .level(1, Exp(30))
        .with_premiums();
    let (mut w, p) = build(VALOR, 82, builder);
    assert_eq!(press(&mut w, p, VALOR), 9, "vacuum guard: it runs");
    assert_eq!(duel(&mut w, p).0, 0);
}
