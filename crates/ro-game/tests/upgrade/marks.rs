//! Test-shop items (K59) in the upgrade windows: a free piece never goes into an item that can be
//! traded, and an item that is marked stays marked.

use ro_game::item::ItemInstance;
use ro_protocol::enums::{EGameUpgradeErrorCodes as Code, EUpgradeRequestType as Type, ItemFlag};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use super::fixture::*;

/// An upgrade request of one window.
pub(super) enum Ask {
    Anvil(pawn::ServerUprageItemBpParams),
    Accessory(pawn::ServerJewelryUpgradeRequestParams),
    Relic(pawn::ServerRewindableUpgradeRequestParams),
}

/// One window with everything it takes: the item in slot 0, the pieces after it, the request, the
/// result.
pub(super) struct Case {
    pub(super) name: &'static str,
    pub(super) items: Vec<ItemInstance>,
    pub(super) ask: Ask,
    pub(super) result: ItemId,
}

pub(super) fn cases() -> [Case; 3] {
    let mut coupon = held(3, COUPON, 1);
    coupon.duration = 7;
    [
        Case {
            name: "anvil: scroll, shard, booster",
            items: vec![
                held(1, RARE_6, 1),
                held(2, RARE_SCROLL, 1),
                held(3, RARE_SHARD, 2),
                held(4, ARCANA, 1),
            ],
            ask: Ask::Anvil(anvil(1, 0, &[1, 2, 3])),
            result: RARE_7,
        },
        Case {
            name: "accessory: second piece, scroll, shard",
            items: vec![
                held(1, EARRING_1, 1),
                held(2, EARRING_1, 1),
                held(3, EARRING_SCROLL, 1),
                held(4, EARRING_SHARD, 2),
            ],
            ask: Ask::Accessory(accessory(Type::UpgradeItem, (0, EARRING_1), &[1], &[2, 3])),
            result: EARRING_2,
        },
        Case {
            name: "relic: scroll, coupon",
            items: vec![held(1, NYRA_6, 1), held(2, NYRA_SCROLL, 1), coupon],
            ask: Ask::Relic(rewindable(Type::UpgradeItem, (0, NYRA_6), &[1, 2])),
            result: NYRA_7,
        },
    ]
}

pub(super) fn lay(s: &mut Smith, items: &[ItemInstance]) {
    let slots: Vec<(u16, ItemInstance)> = (0..).zip(items.iter().copied()).collect();
    s.set_items(&slots);
}

pub(super) fn send(s: &mut Smith, ask: &Ask) {
    match ask {
        Ask::Anvil(p) => s.send(p),
        Ask::Accessory(p) => s.send(p),
        Ask::Relic(p) => s.send(p),
    }
}

/// The code the window that asked was told after `mark`.
pub(super) fn told(s: &Smith, mark: usize, ask: &Ask) -> Option<u8> {
    match ask {
        Ask::Anvil(_) => s.one::<pawn::ClinetUprageErrorParams>(mark).error_code,
        Ask::Accessory(_) => s
            .one::<pawn::ClientJewelryUpgradeResultParams>(mark)
            .result_code
            .map(u8::from),
        Ask::Relic(_) => s
            .one::<pawn::ClientRewindableUpgradeResultParams>(mark)
            .result_code
            .map(u8::from),
    }
}

fn marked(mut item: ItemInstance) -> ItemInstance {
    item.is_test_shop_item = true;
    item
}

/// Each kind of piece, marked alone beside an unmarked item: refused, nothing taken.
#[tokio::test]
async fn a_marked_piece_never_goes_into_an_unmarked_item() {
    let mut refused = 0;
    for case in cases() {
        for piece in 1..case.items.len() {
            let mut s = smith().await;
            let mut items = case.items.clone();
            items[piece] = marked(items[piece]);
            lay(&mut s, &items);
            let before = s.state();
            s.dice.set(0);
            let mark = s.mark();
            send(&mut s, &case.ask);
            s.no_job();
            assert_eq!(
                told(&s, mark, &case.ask),
                Some(u8::from(Code::UpgradeNoMatch)),
                "{}: piece {piece}",
                case.name
            );
            assert_eq!(s.dice.left(), 1, "{}: no roll for piece {piece}", case.name);
            assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
            refused += 1;
        }
    }
    assert_eq!(refused, 8, "vacuum guard: every kind of piece");
}

/// A marked item takes marked and unmarked pieces; its result is marked, so it stays out of trade.
/// Vacuum guard of the test above: the same requests start without a mark, and their result has none.
#[tokio::test]
async fn a_marked_item_takes_any_piece_and_stays_marked() {
    let mut done = 0;
    for (main_marked, pieces_marked) in [(true, true), (true, false), (false, false)] {
        for case in cases() {
            let mut s = smith().await;
            let mut items = case.items.clone();
            items[0].is_test_shop_item = main_marked;
            for piece in &mut items[1..] {
                piece.is_test_shop_item = pieces_marked;
            }
            lay(&mut s, &items);
            s.dice.set(0);
            send(&mut s, &case.ask);
            let job = s.next_job();
            s.answer(job, Ok(()));
            let item = s.item(0);
            assert_eq!(
                (item.item, item.is_test_shop_item),
                (case.result, main_marked),
                "{}",
                case.name
            );
            done += 1;
        }
    }
    assert_eq!(done, 9);
}

/// K197 (2): the strictest binding of everything that is used up passes to the result, for the anvil and
/// the accessories, whichever piece carries it; a piece that binds on upgrade binds the result. Relics
/// and Nyra follow the client's own executor, which changes the item number alone (`0x1457BA9D0`).
#[tokio::test]
async fn a_bound_piece_binds_the_result() {
    use ItemFlag as F;
    let mut done = 0;
    for case in cases() {
        for piece in 1..case.items.len() {
            for (main, flag, result) in [
                (F::ItemFlagNone, F::ItemFlagSoulbound, F::ItemFlagSoulbound),
                (
                    F::ItemFlagNone,
                    F::ItemFlagSoulboundlock,
                    F::ItemFlagSoulbound,
                ),
                (
                    F::ItemFlagNotRuneable,
                    F::ItemFlagSoulbound,
                    F::ItemFlagSoulbound,
                ),
                (
                    F::ItemFlagSoulbound,
                    F::ItemFlagNotRuneable,
                    F::ItemFlagSoulbound,
                ),
                (
                    F::ItemFlagSoulboundlock,
                    F::ItemFlagNotTrade,
                    F::ItemFlagSoulbound,
                ),
                (F::ItemFlagNone, F::ItemFlagNone, F::ItemFlagNone),
            ] {
                let mut s = smith().await;
                let mut items = case.items.clone();
                items[0].flag = main;
                items[piece].flag = flag;
                lay(&mut s, &items);
                s.dice.set(0);
                let mark = s.mark();
                send(&mut s, &case.ask);
                let job = s.next_job();
                s.answer(job, Ok(()));
                let relic = matches!(case.ask, Ask::Relic(_));
                let expected = match main {
                    F::ItemFlagSoulboundlock => F::ItemFlagSoulbound,
                    own if relic => own,
                    _ => result,
                };
                let item = s.item(0);
                assert_eq!(
                    (item.item, item.flag),
                    (case.result, expected),
                    "{}: {main:?} and piece {piece} {flag:?}",
                    case.name
                );
                // No result record carries a flag: the slot is sent again when it changed.
                let told = s.calls::<pawn::ClientReceiveLootParams>(mark).len();
                assert_eq!(told, usize::from(relic || expected != main));
                done += 1;
            }
        }
    }
    assert_eq!(done, 48, "vacuum guard");
}

/// The client's slot test refuses a `BOUND` (5) accessory (`0x14579BC80`), as the second piece too; a
/// `BOUND` scroll or shard is no accessory and binds the result.
#[tokio::test]
async fn a_bound_flag_5_piece_binds_unless_it_is_an_accessory() {
    let [_, case, _] = cases();
    for (piece, taken) in [(1, false), (2, true), (3, true)] {
        let mut s = smith().await;
        let mut items = case.items.clone();
        items[0].flag = ItemFlag::ItemFlagSoulbound;
        items[piece].flag = ItemFlag::ItemFlagBound;
        lay(&mut s, &items);
        s.dice.set(0);
        send(&mut s, &case.ask);
        if taken {
            let job = s.next_job();
            s.answer(job, Ok(()));
            assert_eq!(s.item(0).flag, ItemFlag::ItemFlagBound, "{piece}");
        } else {
            s.no_job();
        }
    }
}
