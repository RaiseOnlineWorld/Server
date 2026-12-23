//! The systems of Phase 4 together in the anti-dupe proof (final review, "Anti-dupe tests", gaps 1 to 4):
//! two players trade, upgrade (the anvil and the accessory window), use the bags and the bank, send web
//! shop orders into the game and change their names, holding packs that hold several uses (`Kind` 255),
//! a timed, a bound and a protected one among them; mixed with uses kept in memory, moves, saves,
//! handovers and server crashes, under every fault. Beside the suite's invariant (`AntiDupeSim::check`)
//! the uses are counted: no pack ever holds more than before, in memory or stored, memory never holds more
//! than the database, and a clean leave stores exactly the uses memory left.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::character_service::CharacterRequest;
use ro_game::instance::LeaveReason;
use ro_game::item::bag::BagRequest;
use ro_game::item::service::ServiceRpc;
use ro_game::item::{Container, SlotRef};
use ro_game::trade::TradeRpc;
use ro_game::upgrade::UpgradeRpc;
use ro_protocol::enums::{EBankaServer, ETradeType, EUpgradeRequestType, ItemFlag, MmoBagInvOpr};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Clock, ItemId};

use super::sim::{
    AntiDupeSim, BAG, BLADES, EARRING_SCROLL, EARRING_SHARD, EARRINGS, Marks, NAME_SCROLL, PACK,
    PACK_PRODUCT, POTION, PRODUCT_USES, SCROLL, SHARD, Start, Stats, inv,
};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `the_systems_together_never_duplicate_under_faults`.
const CASES: u32 = 384;
/// The slots of the inventory the steps draw from.
const SLOTS: u16 = 16;
/// The uses of the packs at the start: few, so that runs reach the last one.
const USES: i32 = 6;

const FREE_PACK: u16 = 0;
const SMALL_PACK: u16 = 1;
const TIMED_PACK: u16 = 2;
const BOUND_PACK: u16 = 3;
const PROTECTED_PACK: u16 = 4;

const MARKS: Marks<'static> = Marks {
    timed: &[(TIMED_PACK, 24 * 30)],
    flagged: &[
        (BOUND_PACK, ItemFlag::ItemFlagSoulbound),
        (PROTECTED_PACK, ItemFlag::ItemFlagSealedNone),
    ],
    worn: &[
        (FREE_PACK, USES),
        (SMALL_PACK, 2),
        (TIMED_PACK, USES),
        (BOUND_PACK, USES),
        (PROTECTED_PACK, USES),
    ],
};

fn start() -> Start {
    let mut items: Vec<(u16, ItemId, u32)> = (0..5).map(|slot| (slot, PACK, 1)).collect();
    items.extend([
        (5, EARRINGS[0], 1),
        (6, EARRINGS[0], 1),
        (7, EARRINGS[0], 1),
        (8, EARRING_SCROLL, 10),
        (9, EARRING_SHARD, 20),
        (10, BLADES[0], 1),
        (11, SCROLL, 10),
        (12, SHARD, 10),
        (13, POTION, 30),
        (14, BAG, 1),
        (15, NAME_SCROLL, 1),
    ]);
    Start { gold: 3_000, items }
}

#[derive(Debug, Clone)]
enum Step {
    /// `count` uses of the first pack at or after `from`.
    Use {
        from: u16,
        count: u32,
    },
    /// `count` uses from the lowest packs (c2s 0x19 names the magic alone).
    UseAny {
        count: u32,
    },
    Open,
    /// The whole item of `slot` is offered.
    Offer {
        slot: u16,
    },
    Both,
    /// A use of the first pack at or after `from`, which is then traded or put into the bank before a save
    /// names its uses. One step: drawn one by one they would hardly ever meet.
    UseAndTrade {
        from: u16,
    },
    UseAndBank {
        from: u16,
        bank: u16,
    },
    /// The anvil with a blade, the accessory window with two earrings.
    Anvil,
    Accessory,
    /// The worn bag first, then the item of `slot` into tab 0, or back.
    IntoBag {
        slot: u16,
        bag: u16,
    },
    OutOfBag {
        slot: u16,
        bag: u16,
    },
    Deposit {
        slot: u16,
        bank: u16,
    },
    Withdraw {
        slot: u16,
        bank: u16,
    },
    /// A waiting web shop order is sent into the game, twice in one tick.
    Send,
    Rename,
    /// An NPC repair of the pack at or after `from`: refused.
    Repair {
        from: u16,
    },
    /// A blade is worn down in hand and the pack at or after `from` repairs it.
    WearAndHammer {
        from: u16,
    },
    EndTime,
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = (usize, Step)> {
    let step = prop_oneof![
        8 => (0..SLOTS, 1u32..4).prop_map(|(from, count)| Step::Use { from, count }),
        3 => (1u32..5).prop_map(|count| Step::UseAny { count }),
        4 => Just(Step::Open),
        6 => (0..SLOTS).prop_map(|slot| Step::Offer { slot }),
        6 => Just(Step::Both),
        3 => (0..SLOTS).prop_map(|from| Step::UseAndTrade { from }),
        2 => (0..SLOTS, 0u16..4).prop_map(|(from, bank)| Step::UseAndBank { from, bank }),
        3 => Just(Step::Anvil),
        4 => Just(Step::Accessory),
        3 => (0..SLOTS, 0u16..4).prop_map(|(slot, bag)| Step::IntoBag { slot, bag }),
        3 => (0..SLOTS, 0u16..4).prop_map(|(slot, bag)| Step::OutOfBag { slot, bag }),
        4 => (0..SLOTS, 0u16..4).prop_map(|(slot, bank)| Step::Deposit { slot, bank }),
        4 => (0..SLOTS, 0u16..4).prop_map(|(slot, bank)| Step::Withdraw { slot, bank }),
        3 => Just(Step::Send),
        2 => Just(Step::Rename),
        1 => (0..SLOTS).prop_map(|from| Step::Repair { from }),
        2 => (0..SLOTS).prop_map(|from| Step::WearAndHammer { from }),
        1 => Just(Step::EndTime),
        1 => Just(Step::Crash),
        3 => (0..SLOTS, 0..SLOTS)
            .prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        2 => (0..SLOTS, 1i32..5)
            .prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        2 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 1).prop_map(Step::Core),
    ];
    (0usize..2, step)
}

/// `op` by `who`.
fn by(op: Op, who: usize) -> Op {
    match op {
        Op::Move { from, to, .. } => Op::Move { who, from, to },
        Op::Sell { slot, count, .. } => Op::Sell { who, slot, count },
        Op::Save { .. } => Op::Save { who },
        Op::Leave { reason, to, .. } => Op::Leave { who, reason, to },
        other => other,
    }
}

/// The slots of `who` that hold `item`, from `from` on and then from the first.
fn slots_of(sim: &AntiDupeSim, who: usize, item: ItemId, from: u16) -> Vec<u16> {
    let Some((_, held)) = sim.memory(who) else {
        return Vec::new();
    };
    let mut slots: Vec<u16> = held
        .iter()
        .filter(|(_, held, _)| *held == item)
        .map(|(at, ..)| *at)
        .collect();
    slots.sort_by_key(|at| (*at < from, *at));
    slots
}

fn first_byte(sim: &AntiDupeSim, who: usize, item: ItemId) -> Option<u8> {
    let slot = *slots_of(sim, who, item, 0).first()?;
    u8::try_from(slot).ok()
}

fn anvil(sim: &AntiDupeSim, who: usize) -> Option<UpgradeRpc> {
    let blade = BLADES.iter().find_map(|item| first_byte(sim, who, *item))?;
    let laid = [SCROLL, SHARD]
        .iter()
        .filter_map(|item| first_byte(sim, who, *item))
        .collect();
    Some(UpgradeRpc::Anvil(Box::new(
        pawn::ServerUprageItemBpParams {
            type_value: Some(1),
            itemslot: Some(blade),
            slot_scroll_array: Some(laid),
            anvil_actor: None,
            price_type: None,
            price_value: None,
            ex_booster_percentage: None,
        },
    )))
}

fn accessory(sim: &AntiDupeSim, who: usize) -> Option<UpgradeRpc> {
    let pair = slots_of(sim, who, EARRINGS[0], 0);
    let [main, second, ..] = pair[..] else {
        return None;
    };
    let byte = |slot| u8::try_from(slot).unwrap();
    Some(UpgradeRpc::Accessory(Box::new(
        pawn::ServerJewelryUpgradeRequestParams {
            upgrade_request_type: Some(EUpgradeRequestType::UpgradeItem),
            main_item_slot: Some(byte(main)),
            main_item_id: Some(EARRINGS[0].0),
            required_items: Some(vec![byte(second)]),
            materials: Some(vec![
                first_byte(sim, who, EARRING_SCROLL)?,
                first_byte(sim, who, EARRING_SHARD)?,
            ]),
        },
    )))
}

/// The item of `at` as `who`'s client names it in a drag of the whole stack.
fn whole(sim: &AntiDupeSim, who: usize, container: Container, index: u16) -> i32 {
    SlotRef::new(container, index)
        .and_then(|at| sim.player(who)?.inventory.get(at))
        .map_or(0, |item| i32::try_from(item.amount).unwrap())
}

fn bag_move(sim: &mut AntiDupeSim, who: usize, opr: MmoBagInvOpr, from: (Container, u16), to: u16) {
    let amount = whole(sim, who, from.0, from.1);
    let request = BagRequest {
        opr,
        tab: 0,
        source: i32::from(from.1),
        target: i32::from(to),
        amount,
    };
    sim.bag(who, request);
}

fn run_step(sim: &mut AntiDupeSim, (who, step): (usize, Step)) {
    match step {
        Step::Use { from, count } => {
            if let Some(slot) = slots_of(sim, who, PACK, from).first() {
                sim.land_item(who, PACK, count, Some(*slot));
            }
        }
        Step::UseAny { count } => {
            sim.land_item(who, PACK, count, None);
        }
        Step::Open => sim.open_trade(who, 1 - who),
        Step::Offer { slot } => {
            let count = whole(sim, who, Container::Inventory, slot);
            let slot = i32::from(slot);
            sim.trade(who, TradeRpc::Item { slot, count });
        }
        Step::Both => {
            for side in [who, 1 - who] {
                let kind = ETradeType::Normal;
                sim.trade(side, TradeRpc::Decide { kind });
            }
        }
        Step::UseAndTrade { from } => {
            if let Some(slot) = slots_of(sim, who, PACK, from).first() {
                sim.land_item(who, PACK, 1, Some(*slot));
                // The least time between two requests of a player.
                sim.advance(Duration::from_secs(3));
                for step in [Step::Open, Step::Offer { slot: *slot }, Step::Both] {
                    run_step(sim, (who, step));
                }
            }
        }
        Step::UseAndBank { from, bank } => {
            if let Some(slot) = slots_of(sim, who, PACK, from).first() {
                sim.land_item(who, PACK, 1, Some(*slot));
                run_step(sim, (who, Step::Deposit { slot: *slot, bank }));
            }
        }
        Step::Anvil => {
            if let Some(request) = anvil(sim, who) {
                sim.upgrade(who, &request);
            }
        }
        Step::Accessory => {
            if let Some(request) = accessory(sim, who) {
                sim.upgrade(who, &request);
            }
        }
        Step::IntoBag { slot, bag } => {
            if let Some(worn) = slots_of(sim, who, BAG, 0).first() {
                bag_move(
                    sim,
                    who,
                    MmoBagInvOpr::BagItemInit,
                    (Container::Inventory, *worn),
                    0,
                );
                sim.step();
            }
            bag_move(
                sim,
                who,
                MmoBagInvOpr::InvToBag,
                (Container::Inventory, slot),
                bag,
            );
        }
        Step::OutOfBag { slot, bag } => {
            bag_move(
                sim,
                who,
                MmoBagInvOpr::BagtoToInv,
                (Container::Bag, bag),
                slot,
            );
        }
        Step::Deposit { slot, bank } => {
            let amount = whole(sim, who, Container::Inventory, slot);
            let ask = (
                EBankaServer::InventoryToBanka,
                i32::from(bank),
                i32::from(slot),
                amount,
            );
            sim.bank(who, ask);
        }
        Step::Withdraw { slot, bank } => {
            let amount = whole(sim, who, Container::Bank, bank);
            let ask = (
                EBankaServer::BankaToInventory,
                i32::from(bank),
                i32::from(slot),
                amount,
            );
            sim.bank(who, ask);
        }
        Step::Send => sim.send_order(who),
        Step::Rename => {
            let name = format!("Mixed{}", sim.job_count());
            let request = CharacterRequest::Name(Some(name));
            sim.service(who, ServiceRpc::Character(request));
        }
        Step::Repair { from } => {
            if let Some(slot) = slots_of(sim, who, PACK, from).first() {
                assert!(!sim.repair(who, inv(*slot)), "a pack was repaired");
            }
        }
        Step::WearAndHammer { from } => {
            let Some(blade) = BLADES.iter().find_map(|b| first_byte(sim, who, *b)) else {
                return;
            };
            sim.equip(who, u16::from(blade));
            sim.step();
            sim.wear(who, 2_000);
            if let Some(slot) = slots_of(sim, who, PACK, from).first() {
                sim.hammer(who, *slot);
                sim.hammer(who, *slot);
            }
            sim.unequip(who);
        }
        Step::EndTime => {
            let end = sim
                .player(who)
                .and_then(|p| p.inventory.all().filter_map(|e| e.item.expires_at).min());
            if let Some(end) = end {
                let left = end.as_millisecond() - sim.clock.unix_millis();
                sim.advance(Duration::from_millis(u64::try_from(left).unwrap_or(0)));
            }
        }
        Step::Crash => sim.restart(),
        Step::Core(op) => return run(sim, by(op, who)),
    }
    // The cooldowns of the services and the upgrades pass.
    sim.advance(Duration::from_millis(700));
}

fn add_mixed(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let mut t = total.borrow_mut();
    t.upgraded += run.upgraded;
    t.upgrades_destroyed += run.upgrades_destroyed;
    t.accessories += run.accessories;
    t.bag_commits += run.bag_commits;
    t.trades += run.trades;
    t.items_expired += run.items_expired;
    t.bank.transfers += run.bank.transfers;
    t.renamed += run.renamed;
    t.orders += run.orders;
    t.packs.used += run.packs.used;
    t.packs.used_up += run.packs.used_up;
    t.packs.traded_used += run.packs.traded_used;
    t.packs.banked_used += run.packs.banked_used;
    t.packs.repairs += run.packs.repairs;
    t.packs.repairs_refused += run.packs.repairs_refused;
}

/// The marked packs of every account in the database: serial, account.
fn marked(sim: &AntiDupeSim) -> BTreeMap<i64, i64> {
    sim.stored_packs()
        .into_iter()
        .filter(|(_, item)| item.item_flag != 0 || item.expires_at.is_some())
        .map(|(account, item)| (item.serial, account.0))
        .collect()
}

#[test]
fn the_systems_together_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(CASES)
        .run(
            &(vec(step(), 20..70), vec(fault(), 96)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::marked(1, &[start(), start()], MARKS);
                let before = marked(&sim);
                assert_eq!(before.len(), 6, "vacuum guard");
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                // A timed, a bound and a protected pack may be used up or end; none changes its account.
                for (serial, account) in marked(&sim) {
                    assert_eq!(before.get(&serial), Some(&account), "pack {serial}");
                }
                add_mixed(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): every system committed, and packs crossed with uses taken before.
    assert!(stats.packs.used >= 2_000, "{stats:?}");
    assert!(stats.packs.used_up >= 100, "{stats:?}");
    assert!(stats.trades >= 100, "{stats:?}");
    assert!(stats.packs.traded_used >= 50, "{stats:?}");
    assert!(stats.packs.banked_used >= 50, "{stats:?}");
    assert!(stats.packs.repairs >= 50, "{stats:?}");
    assert!(stats.packs.repairs_refused >= 50, "{stats:?}");
    assert!(stats.bank.transfers >= 200, "{stats:?}");
    assert!(stats.bag_commits >= 100, "{stats:?}");
    assert!(stats.accessories >= 50, "{stats:?}");
    assert!(stats.upgraded > stats.accessories / 2, "{stats:?}");
    assert!(stats.renamed >= 50, "{stats:?}");
    assert!(stats.orders >= 100, "{stats:?}");
    assert!(stats.items_expired >= 20, "{stats:?}");
    assert!(stats.handovers > 0 && stats.clean_leaves > 0, "{stats:?}");
}

/// The uses across every place a pack goes, without a fault: 6 less 1, traded, less 1, banked, taken out,
/// less 1, a relog; 3 are left, in the hands of the partner.
#[test]
fn a_used_pack_keeps_its_uses_through_a_trade_the_bank_and_a_relog() {
    let mut sim = AntiDupeSim::marked(1, &[start(), start()], MARKS);
    let serial = sim.player(0).unwrap().inventory.get(inv(0)).unwrap().serial;
    let left = |sim: &AntiDupeSim, who: usize| {
        let inventory = &sim.player(who).unwrap().inventory;
        inventory
            .find_serial(serial)
            .and_then(|at| inventory.get(at))
            .map(|item| item.duration)
    };
    assert!(sim.land_item(0, PACK, 1, Some(0)));
    assert_eq!(left(&sim, 0), Some(5));
    sim.open_trade(0, 1);
    run_step(&mut sim, (0, Step::Offer { slot: 0 }));
    assert!(!sim.land_item(0, PACK, 1, Some(0)), "offered: not used");
    run_step(&mut sim, (0, Step::Both));
    sim.settle();
    assert_eq!((left(&sim, 0), left(&sim, 1)), (None, Some(5)));
    let slot = |sim: &AntiDupeSim| {
        let at = sim
            .player(1)
            .unwrap()
            .inventory
            .find_serial(serial)
            .unwrap();
        assert_eq!(at.container(), Container::Inventory);
        at.index()
    };
    let at = slot(&sim);
    assert!(sim.land_item(1, PACK, 1, Some(at)));
    run_step(&mut sim, (1, Step::Deposit { slot: at, bank: 2 }));
    sim.settle();
    let bank = SlotRef::new(Container::Bank, 2).unwrap();
    let banked = sim.player(1).unwrap().inventory.get(bank).copied();
    assert_eq!(banked.map(|item| item.duration), Some(4));
    run_step(&mut sim, (1, Step::Withdraw { slot: at, bank: 2 }));
    sim.settle();
    let at = slot(&sim);
    assert!(sim.land_item(1, PACK, 1, Some(at)));
    sim.leave(1, LeaveReason::Logout, 0);
    sim.settle();
    assert_eq!(left(&sim, 1), Some(3), "after the relog");
    assert_eq!(sim.stub.stats.clean_leaves, 1, "vacuum guard");
}

/// A web shop pack comes with the uses the shop sells (K199), and is used like any other.
#[test]
fn a_shop_pack_comes_with_its_uses() {
    let mut sim = AntiDupeSim::marked(1, &[start(), start()], MARKS);
    let before = slots_of(&sim, 0, PACK, 0).len();
    sim.sell(0, 13, 30);
    sim.settle();
    run_step(&mut sim, (0, Step::Send));
    sim.settle();
    let slots = slots_of(&sim, 0, PACK, 0);
    assert_eq!(
        slots.len(),
        before + 1,
        "one pack of one order: {PACK_PRODUCT}"
    );
    let uses = |sim: &AntiDupeSim| {
        let items = sim.player(0).unwrap().inventory.iter(Container::Inventory);
        items
            .filter(|(_, item)| item.item == PACK)
            .map(|(_, item)| item.duration)
            .max()
    };
    assert_eq!(uses(&sim), Some(PRODUCT_USES));
    let new = *slots.iter().find(|slot| **slot == 13).unwrap();
    assert!(sim.land_item(0, PACK, 1, Some(new)));
    assert_eq!(uses(&sim), Some(PRODUCT_USES - 1));
}
