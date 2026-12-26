//! The process is killed at every step between a player's action and its commit (Phase 8 Task 11;
//! `docs/phase-8/crash-safety.md`). For each action the database holds afterwards either everything of
//! it or nothing, the player enters with exactly that, and which of the two follows from the moment
//! alone: an action is durable from its commit on, a use kept in memory from the next save on.
//!
//! The invariant of the suite (`AntiDupeSim::check`: serials, economy log, no gold made) runs beside it
//! in every step and after every restart. The random crashes among other actions are in `upgrades.rs`,
//! `services.rs`, `professions.rs` and `mixed.rs`. Quest rewards join the list with their transaction
//! (Phase 5).
//!
//! Phase 8 Task 31 (pulled forward into Task 11): after a kill the sum over every store the sim holds is
//! the snapshot plus the economy log (`gold_and_items_in_every_store_add_up_after_a_kill`).

use std::collections::BTreeMap;

use ro_db::market::ListingKind;
use ro_db::{CharacterItem, EconomyLogRow};
use ro_game::item::bag::BagRequest;
use ro_game::social::MarketCommand;
use ro_game::social::market::NewLines;
use ro_game::trade::TradeRpc;
use ro_protocol::enums::{EBankaServer, EconomyCounterpartKind, MmoBagInvOpr, ServerEconomyReason};
use ro_util::ItemId;

use super::sim::{
    ARROW, AntiDupeSim, BAG, BLADES, Holding, POTION, SCROLL, SWORD, Start, Stores, inv,
};
use super::trade::decide;
use super::upgrades::anvil;

/// What the player does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    /// A sword from the merchant.
    Buy,
    /// Ten potions to the merchant.
    Sell,
    /// The sword into the account's bank.
    BankItem,
    /// 300 gold into the bank.
    BankGold,
    /// A certain upgrade at the anvil.
    Upgrade,
    /// A web shop order sent into the game.
    ShopOrder,
    /// The sword for 100 gold of the other player.
    Trade,
    /// The sword into another slot: applied at once, written behind.
    Move,
    /// Three potions used: kept in memory until the next save (K173 (1)).
    Use,
}

const ACTIONS: [Action; 9] = [
    Action::Buy,
    Action::Sell,
    Action::BankItem,
    Action::BankGold,
    Action::Upgrade,
    Action::ShopOrder,
    Action::Trade,
    Action::Move,
    Action::Use,
];

/// When the process dies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kill {
    /// The write waits in the queue.
    Queued,
    /// The database holds it, the game has not read the answer.
    Committed,
    /// The answer is applied; no save came since.
    Answered,
    /// The next save is written.
    Saved,
}

const KILLS: [Kill; 4] = [Kill::Queued, Kill::Committed, Kill::Answered, Kill::Saved];

fn sim() -> AntiDupeSim {
    AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 1_000,
                items: vec![
                    (0, POTION, 40),
                    (1, SWORD, 1),
                    (2, BLADES[0], 1),
                    (3, SCROLL, 5),
                ],
            },
            Start {
                gold: 500,
                items: vec![(0, POTION, 20)],
            },
        ],
    )
}

fn act(sim: &mut AntiDupeSim, action: Action) {
    let jobs = sim.job_count();
    match action {
        Action::Buy => sim.buy(0, &[(SWORD, 1)]),
        Action::Sell => sim.sell(0, 0, 10),
        Action::BankItem => assert!(sim.bank(0, (EBankaServer::InventoryToBanka, 6, 1, 1))),
        Action::BankGold => assert!(sim.bank_gold(0, 2, 300)),
        Action::Upgrade => {
            let request = anvil(sim, 0).unwrap();
            assert!(sim.upgrade(0, &request));
        }
        Action::ShopOrder => sim.send_order(0),
        Action::Trade => {
            sim.open_trade(0, 1);
            sim.trade(0, TradeRpc::Item { slot: 1, count: 1 });
            sim.trade(1, TradeRpc::Gold { amount: 100 });
            // The windows are told of the offers at the end of the tick; nobody confirms one that is
            // not shown (`trade.rs`).
            sim.step();
            decide(sim, 0);
            decide(sim, 1);
        }
        Action::Move => sim.move_item(0, 1, 9),
        Action::Use => assert!(sim.land_item(0, POTION, 3, Some(0))),
    }
    if action != Action::Use {
        // The move and the trade's end are read by the next tick.
        if sim.job_count() == jobs {
            sim.step();
        }
        assert!(
            sim.job_count() > jobs,
            "vacuum guard: {action:?} queued a write"
        );
    }
}

/// Everything the database holds of both players: gold, inventory, and the bank of each account.
type Stored = Vec<(Holding, Option<i64>, Vec<CharacterItem>)>;

fn stored(sim: &AntiDupeSim) -> Stored {
    sim.chars
        .iter()
        .enumerate()
        .map(|(who, character)| {
            (
                sim.stored(who),
                sim.repo.bank_gold(character.account),
                sim.repo.bank_items(character.account),
            )
        })
        .collect()
}

#[test]
fn a_kill_at_any_step_leaves_the_whole_action_or_nothing_of_it() {
    let mut cases = 0;
    for action in ACTIONS {
        // The action without a kill.
        let mut whole = sim();
        let before = stored(&whole);
        act(&mut whole, action);
        whole.steps(3);
        whole.save_now(0);
        whole.settle();
        let after = stored(&whole);
        assert_ne!(before, after, "vacuum guard: {action:?} changes something");

        let durable_from = if action == Action::Use {
            Kill::Saved
        } else {
            Kill::Committed
        };
        for kill in KILLS {
            let mut sim = sim();
            // No write reaches the database before it is let through.
            sim.stub.paused = true;
            act(&mut sim, action);
            assert_eq!(
                stored(&sim),
                before,
                "{action:?}: nothing is written before the commit"
            );
            sim.stub.paused = false;
            match kill {
                Kill::Queued => {}
                Kill::Committed => sim.persist_now(),
                Kill::Answered => sim.steps(3),
                Kill::Saved => {
                    sim.steps(3);
                    sim.save_now(0);
                    sim.steps(3);
                }
            }
            sim.restart();
            sim.settle();
            let expected = if kill >= durable_from {
                &after
            } else {
                &before
            };
            assert_eq!(&stored(&sim), expected, "{action:?} killed at {kill:?}");
            // The next entry holds the database's state.
            for who in 0..2 {
                assert_eq!(
                    sim.memory(who),
                    Some(sim.stored(who)),
                    "{action:?} killed at {kill:?}"
                );
            }
            // Nothing of the dead process comes back after a second start.
            sim.restart();
            sim.settle();
            assert_eq!(&stored(&sim), expected, "{action:?}: a second restart");
            cases += 1;
        }
    }
    assert_eq!(cases, ACTIONS.len() * KILLS.len());
}

/// An action after a kill is a new one: the player that got its gold and item back does the same again,
/// and it counts once.
#[test]
fn an_action_done_again_after_a_kill_counts_once() {
    for action in ACTIONS.into_iter().filter(|a| *a != Action::Use) {
        let mut once = sim();
        act(&mut once, action);
        once.settle();
        let after = stored(&once);

        let mut sim = sim();
        sim.stub.paused = true;
        act(&mut sim, action);
        sim.restart();
        sim.settle();
        act(&mut sim, action);
        sim.settle();
        assert_eq!(stored(&sim), after, "{action:?}");
    }
}

// ---------------------------------------------------------------- every store (T31, pulled forward)

/// The price of each line of the hired stall.
const STALL_PRICE: i64 = 50;

/// Two players and a merchant who is not in the game, whose goods are the lines of its hired stall.
fn store_starts() -> [Start; 3] {
    [
        Start {
            gold: 20_000,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, ARROW, 100),
                (3, SWORD, 1),
                (4, BAG, 1),
            ],
        },
        Start {
            gold: 15_000,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, ARROW, 100),
                (3, SWORD, 1),
            ],
        },
        Start {
            gold: 0,
            items: vec![
                (0, POTION, 90),
                (1, SWORD, 1),
                (2, SWORD, 1),
                (3, ARROW, 60),
            ],
        },
    ]
}

/// `who` puts `count` pieces (0: all) of its stack in `slot` up for sale at `price` each.
fn put_up(sim: &mut AntiDupeSim, who: usize, slot: u16, count: u32, price: i64) {
    let item = *sim.player(who).unwrap().inventory.get(inv(slot)).unwrap();
    let count = if count == 0 { item.amount } else { count };
    let command = sim.new_orders(who, NewLines::Sells(vec![(item, count, price)]));
    sim.ask_market(who, command);
}

/// A drag of the whole stack of `from` (`ServerBagProcess`).
fn bag_move(sim: &mut AntiDupeSim, opr: MmoBagInvOpr, from: u16, to: u16) {
    let amount = sim
        .player(0)
        .unwrap()
        .inventory
        .get(inv(from))
        .map_or(0, |item| i32::try_from(item.amount).unwrap());
    let request = BagRequest {
        opr,
        tab: 0,
        source: i32::from(from),
        target: i32::from(to),
        amount,
    };
    // Whether it was planned shows in the stores (`fill_every_store`'s caller).
    sim.bag(0, request);
}

/// Something in every store: player 0 wears a bag with its arrows in it, puts a sword and 300 gold into
/// its bank and buys ten potions at the merchant's stall (the merchant's box holds the gold); player 1 puts
/// ten potions up for sale.
fn fill_every_store(sim: &mut AntiDupeSim) {
    bag_move(sim, MmoBagInvOpr::BagItemInit, 4, 0);
    sim.step();
    bag_move(sim, MmoBagInvOpr::InvToBag, 2, 0);
    sim.settle();
    assert!(sim.bank(0, (EBankaServer::InventoryToBanka, 6, 1, 1)));
    sim.settle();
    assert!(sim.bank_gold(0, 2, 300));
    sim.settle();
    let line = sim
        .listings(0, ListingKind::Sale)
        .into_iter()
        .find(|line| line.item_id == POTION.0)
        .expect("the merchant's potions");
    sim.ask_market(
        0,
        MarketCommand::Buy {
            listing: line.id,
            count: 10,
            unit_price: STALL_PRICE,
        },
    );
    sim.settle();
    put_up(sim, 1, 0, 10, 30);
    sim.settle();
}

/// What `rows` change in all stores together: a row between two stores (the market, a bank transfer)
/// moves pieces or gold inside them and changes no total; the market's tax leaves them (as in
/// `AntiDupeSim::check_market`).
fn outside(rows: &[EconomyLogRow]) -> (BTreeMap<ItemId, i64>, i64) {
    let market = i16::from(u8::from(EconomyCounterpartKind::Market));
    let tax = i16::try_from(u16::from(ServerEconomyReason::MarketTax)).unwrap();
    let bank = [
        ServerEconomyReason::BankDeposit,
        ServerEconomyReason::BankWithdrawal,
    ]
    .map(|reason| i16::try_from(u16::from(reason)).unwrap());
    let mut items: BTreeMap<ItemId, i64> = BTreeMap::new();
    let mut gold = 0;
    for row in rows {
        let in_market = row.counterpart_kind == Some(market) && row.reason != tax;
        if in_market || bank.contains(&row.reason) {
            continue;
        }
        if let (Some(item), Some(amount)) = (row.item_id, row.amount) {
            *items.entry(ItemId(item)).or_default() += i64::from(amount);
        }
        gold += row.gold_delta.unwrap_or(0);
    }
    (items, gold)
}

fn plus(a: &BTreeMap<ItemId, i64>, b: &BTreeMap<ItemId, i64>) -> BTreeMap<ItemId, i64> {
    let mut sum = a.clone();
    for (item, n) in b {
        *sum.entry(*item).or_default() += n;
    }
    sum.retain(|_, n| *n != 0);
    sum
}

/// Phase 8 Task 31 (pulled forward into Task 11): the process is killed while writes wait (a purchase
/// from the NPC, a bank deposit, a sale put up at the market), once before they commit and once after
/// they committed and before anybody heard it. After the kill the sum over every store the sim holds
/// (bags, inventories, banks with their gold, the market's listings and boxes) is the snapshot taken when
/// nothing waited plus the rows of the economy log written since, and no serial exists twice. Clan
/// balances, party and duel stakes and pending rewards are not in the sim yet (gap row).
#[test]
fn gold_and_items_in_every_store_add_up_after_a_kill() {
    for commits in [false, true] {
        let mut sim = AntiDupeSim::with_market(&store_starts(), STALL_PRICE);
        fill_every_store(&mut sim);
        let before: Stores = sim.stores();
        // Vacuum guard: each store holds something at the kill.
        for (store, held) in [
            ("bags", &before.bags),
            ("bank", &before.bank),
            ("market", &before.market),
            ("carried", &before.carried),
        ] {
            assert!(!held.is_empty(), "{commits}: {store} is empty: {before:?}");
        }
        assert!(
            before.gold > 0 && before.bank_gold > 0 && before.market_gold > 0,
            "{commits}: {before:?}"
        );
        assert_eq!(before.twice(), None);
        let logged = sim.repo.all_economy_log().len();

        sim.stub.paused = true;
        let jobs = sim.job_count();
        sim.buy(0, &[(SWORD, 1)]);
        assert!(sim.bank(1, (EBankaServer::InventoryToBanka, 7, 1, 1)));
        put_up(&mut sim, 1, 3, 0, 40);
        sim.step();
        // The purchase and the deposit at least; the sale's payment when the market asked for it already.
        assert!(
            sim.job_count() >= jobs + 2,
            "{commits}: vacuum guard: writes wait"
        );
        if commits {
            sim.stub.paused = false;
            sim.persist_now();
        }
        sim.restart();
        sim.settle();

        let after = sim.stores();
        assert_eq!(after.twice(), None, "{commits}: a serial twice");
        let log = sim.repo.all_economy_log();
        let since = &log[logged..];
        assert_eq!(since.is_empty(), !commits, "{commits}: {since:?}");
        let (items, gold) = outside(since);
        assert_eq!(after.items(), plus(&before.items(), &items), "{commits}");
        assert_eq!(after.all_gold(), before.all_gold() + gold, "{commits}");
        if !commits {
            assert_eq!(after, before, "nothing of the killed writes");
        }
    }
}
