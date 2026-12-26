//! What the active premium changes in the instance: the same event with and without it. Every amount
//! is computed by hand from the kind's row.

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{
    BoxMode, Content, DropRate, DropReward, DropSlotDef, ItemBase, ItemDef, NpcStat, PremiumKind,
    RuneLayout, SetBonus, Stat, ValueStatus,
};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::equipment;
use ro_game::item::{Inventory, ItemInstance, TxnLimits, TxnNotice};
use ro_game::loot::pickup::{LootRefusal, gold_of, plan_take};
use ro_game::loot::{DropEntry, GOLD_ITEM};
use ro_game::persist::PersistJob;
use ro_game::player::Player;
use ro_game::premium::Premiums;
use ro_game::progression::ProgressionRpc;
use ro_game::shop::{SellLine, price, sell};
use ro_game::unit::{PlayerId, UnitRef};
use ro_util::{Exp, Gold, ItemId, ItemSerial};

use super::item_rows::{club, def, equip_at, instance};
use super::world::{self, HOME, MAX_HEALTH, World};
use super::{
    BATTLE, CRAFT, ELITE, FARM, MAX_EXP_82, ROYAL, XP, active, common, content_builder, row,
};

/// The world's wall clock when the tests act, Unix seconds (the clock starts at 0 and the monster
/// spawns after 15 s).
const NOW_S: i64 = 15;

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

/// A world whose monster of `level` gives 1000 experience, player 1 of `level` 2 m from it.
fn world_at(level: i32) -> (World, PlayerId) {
    let stat = NpcStat {
        level: guessed(level),
        experience: guessed(1000.0),
        ..world::stat(MAX_HEALTH)
    };
    let mut w = World::new(content_builder(HOME).npc_stat(stat), 7);
    let p = w.add_player(1, 200.0);
    w.instance.player_mut(p).unwrap().level = level;
    (w, p)
}

fn own(w: &mut World, p: PlayerId, kind: PremiumKind) {
    w.instance.player_mut(p).unwrap().premiums = active(kind, NOW_S);
}

fn player(w: &World, p: PlayerId) -> &Player {
    &w.instance.player(p).unwrap().player
}

/// `by` deals `amount` to the monster.
fn strike(w: &mut World, by: PlayerId, amount: i32) {
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(by),
        to: UnitRef::Npc(w.npc),
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }]);
}

#[test]
fn a_kill_gives_the_experience_of_the_level_band() {
    // The edges of the XP premium's bands (500 / 400 / 300 %) and the level above the last one.
    for (level, expected) in [(30, 6000), (31, 5000), (50, 5000), (51, 4000), (82, 2000)] {
        let (mut w, p) = world_at(level);
        own(&mut w, p, XP);
        strike(&mut w, p, MAX_HEALTH);
        assert!(!w.monster().is_alive());
        assert_eq!(player(&w, p).exp, Exp(expected), "level {level}");
    }
    let (mut w, p) = world_at(50);
    strike(&mut w, p, MAX_HEALTH);
    assert_eq!(player(&w, p).exp, Exp(1000), "without a premium");
}

#[test]
fn each_damager_raises_its_own_share() {
    let (mut w, a) = world_at(82);
    let b = w.add_player(2, 250.0);
    w.instance.player_mut(b).unwrap().level = 82;
    own(&mut w, b, BATTLE);
    strike(&mut w, a, MAX_HEALTH / 2);
    strike(&mut w, b, MAX_HEALTH / 2);
    assert!(!w.monster().is_alive());
    assert_eq!(player(&w, a).exp, Exp(500));
    assert_eq!(player(&w, b).exp, Exp(1000), "500 and 100 % more");
}

/// The items a kill by a player with `premium` drops, of ten slots at 50 %.
fn drops_of_ten(premium: Option<PremiumKind>) -> usize {
    const FIRST: i32 = 389_010_000;
    let stat = NpcStat {
        box_mode: guessed(BoxMode::Shared),
        ..world::stat(MAX_HEALTH)
    };
    let mut builder = content_builder(HOME)
        .npc_stat(stat)
        .drop_link(world::MONSTER, world::MONSTER.0)
        .item_base(ItemBase {
            item_base_id: ItemId(FIRST),
            extension_number: 0,
        });
    for n in 0..10 {
        let item = def(FIRST + n, |_| {});
        builder = builder
            .drop_slot(
                world::MONSTER.0,
                DropSlotDef {
                    reward: DropReward::Item(item.item.item_id),
                    rate: Some(DropRate(5000)),
                    rune_layout: RuneLayout::None,
                },
            )
            .item_def(item);
    }
    let mut w = World::new(builder, 7);
    let p = w.add_player(1, 200.0);
    if let Some(kind) = premium {
        own(&mut w, p, kind);
    }
    strike(&mut w, p, MAX_HEALTH);
    w.instance
        .loot_boxes()
        .flat_map(|(_, b)| b.entries_for(p))
        .filter(|e| e.drop.item.0 / 1000 == FIRST / 1000)
        .count()
}

#[test]
fn the_drop_bonus_is_a_share_of_the_table_chance() {
    // 5000 + 100 % of 5000 = 10000 of 10000: every slot fires with a Farm premium.
    assert_eq!(drops_of_ten(Some(FARM)), 10);
    let without = drops_of_ten(None);
    assert!(
        (1..10).contains(&without),
        "vacuum guard: 50 % slots without a premium dropped {without}"
    );
}

/// The gold entry of a box.
fn gold(count: i32) -> DropEntry {
    DropEntry {
        item: GOLD_ITEM,
        count,
        ..DropEntry::EMPTY
    }
}

#[test]
fn loot_gold_is_raised_for_the_one_who_picks_it_up() {
    let content = content_builder(HOME).build().unwrap();
    let entry = gold(101);
    let at = Timestamp::UNIX_EPOCH;
    let mut p = common::player(&common::warrior_row(), 1);
    let take = |p: &Player| {
        plan_take(p, &entry, &content, at)
            .unwrap()
            .unwrap()
            .gold_delta()
    };
    assert_eq!(take(&p), 101);
    // 101 + (25 × 101) / 100 = 101 + 25; the notice tells the same amount.
    p.premiums = active(BATTLE, 0);
    assert_eq!(take(&p), 126);
    assert_eq!(gold_of(&p, &entry, &content), Gold(126));
    // The raised amount is what the carry cap is checked against (`0x1455CCC30`).
    p.gold = Gold(2_100_000_000 - 126);
    assert_eq!(take(&p), 126);
    p.gold = Gold(2_100_000_000 - 125);
    assert_eq!(
        plan_take(&p, &entry, &content, at).err(),
        Some(LootRefusal::GoldCap)
    );
    // An entry of 0 pieces stays one.
    assert!(plan_take(&p, &gold(0), &content, at).unwrap().is_none());
}

/// A player whose inventory slot 0 holds a sword of `buy_price` 38,400 at half its 1000 duration.
fn with_sword() -> (Player, Content) {
    let sword = def(110_050_048, |d| {
        d.buy_price = Gold(38_400);
        d.item.duration = 1000;
    });
    let held = ItemInstance::plain(ItemSerial(1), sword.item.item_id, 1, 500);
    let content = content_builder(HOME)
        .item_base(ItemBase {
            item_base_id: ItemId(110_050_000),
            extension_number: 0,
        })
        .item_def(sword)
        .build()
        .unwrap();
    let mut p = common::player(&common::warrior_row(), 1);
    let mut inventory = Inventory::new();
    inventory.place(equip_at(6), held, false).unwrap();
    p.inventory = inventory;
    p.weight.maximum = 5000;
    p.gold = Gold(100_000);
    (p, content)
}

#[test]
fn a_sale_pays_the_premium_share_after_the_division() {
    let (mut p, content) = with_sword();
    let line = SellLine {
        item: ItemId(110_050_048),
        at: equip_at(6),
        count: 1,
    };
    let paid = |p: &Player| sell::check(p, &[line], &content).unwrap();
    assert_eq!(price::SELL_DIVISOR, 5);
    assert_eq!(paid(&p), 7_680);
    // fpl §6.5: 7680 + (10 × 7680) / 100.
    p.premiums = active(ELITE, 0);
    assert_eq!(paid(&p), 8_448);
    p.premiums = active(FARM, 0);
    assert_eq!(paid(&p), 8_832);
}

#[test]
fn a_repair_costs_the_premium_share_less() {
    let (mut p, content) = with_sword();
    let limits = TxnLimits::for_player(&p, Gold(2_100_000_000));
    let cost = |p: &Player| {
        let effects = equipment::repair(
            p,
            PlayerId::default(),
            equip_at(6),
            &content,
            &limits,
            Gold(2_100_000_000),
        );
        match effects.as_slice() {
            [
                Effect::ItemTxnNoticed {
                    txn,
                    notice: TxnNotice::Repaired { cost, .. },
                    ..
                },
            ] => {
                assert_eq!(txn.gold_delta(), -cost.0, "what is charged is what is told");
                cost.0
            }
            other => panic!("one repair: {other:?}"),
        }
    };
    let full = cost(&p);
    assert_eq!(full, 1373, "fpl §6.5: half of 38,400's repair");
    // `ItemRepair` takes the percent off (`0x1457CA7F0`): 30 % of 1373 is 411, so 962 stay.
    // Multiplying by the percent, as the shop window's `GetShopGold` does, would give 411.
    p.premiums = active(ROYAL, 0);
    assert_eq!(cost(&p), 962);
    p.premiums = active(BATTLE, 0);
    assert_eq!(cost(&p), 687);
}

#[test]
fn a_death_costs_the_premium_share_less_experience() {
    // K142: 4 % of the level's maximum, less 50, 80 or 90 % of it.
    for (premium, lost) in [
        (None, 221_315_968),
        (Some(BATTLE), 110_657_984),
        (Some(XP), 44_263_194),
        (Some(CRAFT), 22_131_597),
    ] {
        let (mut w, p) = world_at(82);
        if let Some(kind) = premium {
            own(&mut w, p, kind);
        }
        w.instance.player_mut(p).unwrap().exp = Exp(MAX_EXP_82 - 1);
        w.apply(vec![Effect::Kill {
            unit: UnitRef::Player(p),
            killer: Some(UnitRef::Npc(w.npc)),
        }]);
        assert!(player(&w, p).is_dead());
        assert_eq!(player(&w, p).exp, Exp(MAX_EXP_82 - 1 - lost), "{premium:?}");
    }
}

#[test]
fn a_rewarded_kill_of_a_player_gives_the_premium_battle_points() {
    let duel = |premium: Option<PremiumKind>| {
        let (mut w, p) = world_at(82);
        let victim = w.add_player(2, 250.0);
        w.instance.player_mut(victim).unwrap().loyalty = 100;
        if let Some(kind) = premium {
            own(&mut w, p, kind);
            // The victim's premium changes nothing of what it loses.
            own(&mut w, victim, kind);
        }
        w.apply(vec![Effect::Kill {
            unit: UnitRef::Player(victim),
            killer: Some(UnitRef::Player(p)),
        }]);
        (player(&w, p).loyalty, player(&w, victim).loyalty)
    };
    // Dorion's reward: 50 to the killer, −50 to the victim.
    assert_eq!(duel(None), (50, 50));
    assert_eq!(duel(Some(BATTLE)), (70, 50));
    assert_eq!(duel(Some(ELITE)), (55, 50));
    assert_eq!(duel(Some(CRAFT)), (50, 50));
}

#[test]
fn a_zone_without_a_reward_gives_no_premium_battle_points() {
    let zone = ro_content::ZoneDefinition {
        loyalty_source: 0,
        ..common::dorion()
    };
    let builder = common::content_builder(zone)
        .spawn_point(world::slot(HOME))
        .npc_stat(world::stat(MAX_HEALTH))
        .npc(world::template())
        .level(1, Exp(30))
        .with_premiums();
    let mut w = World::new(builder, 7);
    let p = w.add_player(1, 200.0);
    let victim = w.add_player(2, 250.0);
    own(&mut w, p, BATTLE);
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(victim),
        killer: Some(UnitRef::Player(p)),
    }]);
    assert!(player(&w, victim).is_dead(), "vacuum guard");
    assert_eq!(player(&w, p).loyalty, 0);
}

#[test]
fn the_maximum_weight_rises_by_the_premium_share() {
    let content = content_builder(HOME).build().unwrap();
    let mut p = common::player(&common::warrior_row(), 1);
    p.refresh_stats(&content, 0).unwrap();
    let bare = p.weight.maximum;
    assert_eq!(bare, (70 + 1) * 50, "strength and level");
    for (kind, expected) in [(XP, 3905), (BATTLE, 4260), (CRAFT, 5325), (ELITE, 3550)] {
        p.premiums = active(kind, 0);
        p.refresh_stats(&content, 0).unwrap();
        assert_eq!(p.weight.maximum, expected, "kind {}", kind.0);
    }
    // The entry computes it too, so the login records carry it.
    let mut entry = common::entry(1, ro_game::unit::ActorId::new(9000).unwrap());
    entry.premiums = active(CRAFT, 0);
    let p = Player::from_row(&common::warrior_row(), entry, &content).unwrap();
    assert_eq!(p.weight.maximum, 5325);
    let login = p.inventory_sync().unwrap();
    assert_eq!(
        (login.premium_type, login.premium_time),
        (6, 4 * 3600),
        "an hour, in local time"
    );
    assert_eq!(login.premium_infos.len(), 1);
}

/// The gold a reset (`stats`, else the skills) of a level-60 player with `premiums` starts to charge,
/// and whether it was done.
fn reset(stats: bool, premiums: Premiums) -> (Option<i64>, bool) {
    let (mut w, p) = world_at(60);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.gold = Gold(100_000_000);
        player.stats.strength = 150;
        player.skill_points[5] = 9;
        player.premiums = premiums;
    }
    w.apply(vec![Effect::Progression {
        player: p,
        request: ProgressionRpc::ResetPoints { stats, free: true },
    }]);
    let charged = std::iter::from_fn(|| w.jobs.try_recv().ok()).find_map(|job| match job {
        PersistJob::ItemTxn(job) => job.record.gold.map(|g| g.delta.get()),
        _ => None,
    });
    let player = player(&w, p);
    let done = if stats {
        player.stats.strength == 70
    } else {
        player.skill_points[5] == 0
    };
    (charged, done)
}

#[test]
fn a_premium_with_the_free_flag_resets_for_nothing() {
    // `fpl` §3.3: level 60 costs 14,709,981.
    const COST: i64 = -14_709_981;
    let now = NOW_S;
    for stats in [true, false] {
        assert_eq!(reset(stats, Premiums::default()), (Some(COST), true));
        assert_eq!(reset(stats, active(XP, now)), (None, true));
        assert_eq!(reset(stats, active(ELITE, now)), (Some(COST), true));
        // The bodies also take the flag from any premium in the list: the active Farm has none, the
        // owned Battle has it.
        let complete = Premiums::from_stored(
            &[
                row(FARM, 0, now + 60, true),
                row(BATTLE, 0, now + 60, false),
            ],
            now,
            ro_game::server_number::ServerNumber::DEVELOPMENT,
        );
        assert_eq!(reset(stats, complete), (None, true));
    }
}

#[test]
fn the_end_of_a_premium_ends_its_changes_in_the_same_tick() {
    let (mut w, p) = world_at(82);
    // Ends 2 s after the spawn tick; nothing else is owned.
    w.instance.player_mut(p).unwrap().premiums = Premiums::from_stored(
        &[row(FARM, 0, NOW_S + 2, true)],
        NOW_S,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    w.tick_at(std::time::Duration::from_millis(16_950));
    assert!(player(&w, p).premiums.active().is_some(), "16.95 s: active");
    w.tick_at(std::time::Duration::from_millis(17_000));
    assert!(player(&w, p).premiums.active().is_none(), "17 s: ended");
    w.instance.player_mut(p).unwrap().unit.position = HOME + Vec3::X * 200.0;
    strike(&mut w, p, MAX_HEALTH);
    assert_eq!(player(&w, p).exp, Exp(1000), "no bonus any more");
}

/// An item whose set row gives 12 % experience, 7 % coins and 3 battle points, worn in the right
/// hand.
const BLESSED: i32 = 1;

fn blessed() -> (ItemDef, SetBonus) {
    let item = club(BLESSED, 1, 0, 0);
    let row = SetBonus {
        experience_bonus_percent: 12,
        coin_bonus_percent: 7,
        national_point_bonus: 3,
        ..SetBonus::default()
    };
    (item, row)
}

/// `player` wears `item` in `slot`; the recalc runs.
fn wear(player: &mut Player, slot: u16, item: &ItemDef, content: &Content) {
    player
        .inventory
        .place(equip_at(slot), instance(i64::from(slot), item, 100), false)
        .unwrap();
    player.refresh_stats(content, NOW_S).unwrap();
}

/// A world of a level-82 player who wears [`blessed`], with `premium`.
fn blessed_world(premium: Option<PremiumKind>) -> (World, PlayerId) {
    let (item, row) = blessed();
    let stat = NpcStat {
        level: guessed(82),
        experience: guessed(1000.0),
        ..world::stat(MAX_HEALTH)
    };
    let builder = content_builder(HOME)
        .npc_stat(stat)
        .item_def(item.clone())
        .set_bonus(BLESSED, row);
    let mut w = World::new(builder, 7);
    let p = w.add_player(1, 200.0);
    let content = w.content.clone();
    let player = w.instance.player_mut(p).unwrap();
    player.level = 82;
    wear(player, 6, &item, &content);
    if let Some(kind) = premium {
        own(&mut w, p, kind);
    }
    (w, p)
}

/// G-P4-26: the percents of the worn gear and of the premium are percents of the same base, added. A
/// percent of the raised amount would give 2240 experience and 135 gold instead of 2120 and 133.
#[test]
fn worn_gear_and_the_premium_each_raise_the_base() {
    // XP at level 82: 100 %.
    for (premium, expected) in [(None, 1120), (Some(XP), 2120)] {
        let (mut w, p) = blessed_world(premium);
        strike(&mut w, p, MAX_HEALTH);
        assert!(!w.monster().is_alive());
        assert_eq!(player(&w, p).exp, Exp(expected), "{premium:?}");
    }
    // Battle: 25 % of 101 is 25, the gear's 7 % is 7.
    for (premium, expected) in [(None, 108), (Some(BATTLE), 133)] {
        let (w, p) = blessed_world(premium);
        let credited = gold_of(player(&w, p), &gold(101), &w.content);
        assert_eq!(credited, Gold(expected), "{premium:?}");
    }
}

/// The battle points of worn gear are a number, as the premium's: 50 + 3 and 50 + 20 + 3.
#[test]
fn worn_battle_points_are_added_to_a_rewarded_kill() {
    for (premium, expected) in [(None, 53), (Some(BATTLE), 73)] {
        let (mut w, p) = blessed_world(premium);
        let victim = w.add_player(2, 250.0);
        w.instance.player_mut(victim).unwrap().loyalty = 100;
        w.apply(vec![Effect::Kill {
            unit: UnitRef::Player(victim),
            killer: Some(UnitRef::Player(p)),
        }]);
        assert_eq!(player(&w, p).loyalty, expected, "{premium:?}");
        assert_eq!(player(&w, victim).loyalty, 50);
    }
}

/// `0x1457C17AF`: the premium raises the weight of the points only, then a worn bag adds its 720:
/// 3550 + 20 % + 720 = 4980 (raised after the bag it would be 5124).
#[test]
fn the_premium_share_of_the_weight_leaves_a_worn_bag_out() {
    /// A bag slot of the equipment.
    const BAG_SLOT: u16 = 19;
    let bag = def(BLESSED, |d| d.item.duration = 720);
    let content = content_builder(HOME).item_def(bag.clone()).build().unwrap();
    let mut p = common::player(&common::warrior_row(), 1);
    wear(&mut p, BAG_SLOT, &bag, &content);
    assert_eq!(p.weight.maximum, 3550 + 720);
    p.premiums = active(BATTLE, 0);
    p.refresh_stats(&content, 0).unwrap();
    assert_eq!(p.weight.maximum, 4980);
}
