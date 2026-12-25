//! K294 ("kasa her zaman sadece 1 item verir"): every chest opening gives exactly one reward. The
//! Fortune Teller's chest 385152000: its 28 `RATE_INFO_EXCHANGE` rows, copied as lots with the K172
//! placeholder chance, are 28 equal-weight outcomes of the client's wheel
//! (`docs/phase-4/re-fortune-teller-exchange.md`): each is reachable, and each opening gives one.

use ro_content::{ChestChance, ChestLot, DropReward, ItemBase, Nation};
use ro_game::item::{Container, ItemInstance, ItemOp, SlotRef};
use ro_game::loot::chest::{Opener, roll_lot};
use ro_game::random_stream::FRandomStream;
use ro_protocol::enums::ItemFlag;
use ro_util::{ItemId, ItemSerial};

use super::chests::CHEST_SLOT;
use super::{item, item_content};

/// The Fortune Teller's chest.
const WHEEL: ItemId = ItemId(385_152_000);

/// The 28 rows of `RATE_INFO_EXCHANGE` for [`WHEEL`] (build 2026-12-17): (item, pieces), as the RE read
/// lists them by item: 10 and 10 of the two health packs, 3 and 3 scrolls, a mount and a pet.
fn wheel_rows() -> Vec<(ItemId, u32)> {
    let mut rows = Vec::new();
    for amount in [200, 225, 250, 300, 325, 200, 225, 250, 300, 325] {
        rows.push((ItemId(810_410_800), amount));
        rows.push((ItemId(810_410_700), amount));
    }
    for _ in 0..3 {
        rows.push((ItemId(800_017_000), 1));
        rows.push((ItemId(800_016_000), 1));
    }
    rows.push((ItemId(800_450_300), 1));
    rows.push((ItemId(508_149_320), 1));
    rows
}

/// The chest's lots as the copy writes them: each with the K172 placeholder chance, no weight.
fn wheel_content() -> ro_content::Content {
    let rows = wheel_rows();
    item_content(|mut b| {
        let mut items: Vec<ItemId> = rows.iter().map(|(i, _)| *i).collect();
        items.push(WHEEL);
        items.sort_unstable();
        items.dedup();
        let mut bases: Vec<i32> = items.iter().map(|id| id.0 / 1000 * 1000).collect();
        bases.dedup();
        for base in bases {
            b = b.item_base(ItemBase {
                item_base_id: ItemId(base),
                extension_number: 0,
            });
        }
        for id in items {
            b = b.item_def(item(id, 1, 1));
        }
        for (slot, (reward, pieces)) in (1..).zip(rows) {
            b = b.chest_lot(
                WHEEL,
                ChestLot {
                    slot_number: slot,
                    reward: DropReward::Item(reward),
                    count: Some(pieces),
                    duration: None,
                    expiration: None,
                    item_flag: ItemFlag::ItemFlagNone,
                    nation: Nation::All,
                    level_minimum: 0,
                    level_maximum: 0,
                    chance: Some(ChestChance::BasisPoints(5_000)),
                    is_active: true,
                },
            );
        }
        b
    })
}

/// Every one of the 28 rows comes up, each draw gives exactly one, and its share is 1/28.
#[test]
fn the_fortune_tellers_chest_draws_one_of_its_28_rows_each_reachable() {
    let content = wheel_content();
    assert_eq!(
        content.chests.lots(WHEEL).unwrap().len(),
        28,
        "vacuum guard"
    );
    let opener = Opener {
        nation: Nation::Karus,
        level: 30,
    };
    let mut hits = [0_u32; 28];
    for seed in 0..2_800_u32 {
        let mut stream = FRandomStream::with_seed(seed);
        let (won, _) = roll_lot(
            WHEEL,
            &content,
            opener,
            jiff::Timestamp::UNIX_EPOCH,
            &mut stream,
        )
        .expect("one lot each time");
        let index = usize::from(won.lot.slot_number - 1);
        hits[index] += 1;
        // 10000 / 28, in ten-thousandths (guessed scale).
        assert_eq!(won.droprate, 357);
    }
    assert!(
        hits.iter().all(|h| *h > 0),
        "every row is reachable: {hits:?}"
    );
    assert_eq!(hits.iter().sum::<u32>(), 2_800);
}

/// An opening of the chest is one Exchange: one chest given, exactly one item created.
#[test]
fn an_opening_of_the_fortune_tellers_chest_creates_exactly_one_item() {
    let content = wheel_content();
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 50_000;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), WHEEL, 1, 0), true)
        .unwrap();
    for seed in 0..50_u32 {
        let txn = ro_game::loot::chest::open(
            &player,
            WHEEL,
            at,
            &content,
            jiff::Timestamp::UNIX_EPOCH,
            || seed,
        )
        .unwrap();
        let created = txn
            .ops()
            .iter()
            .filter(|op| matches!(op, ItemOp::Create { .. }))
            .count();
        assert_eq!(created, 1, "seed {seed}");
    }
}
