//! Arcstones in the accessory window (WP-5.4; official staff guide F 30863, 2026-06-18): two of the same kind and
//! level and the Arcstone Upgrade Scroll give the next level, 50 %, with a Lucky Charm always.

use ro_content::{RuneBonusRow, RuneBonusTable};
use ro_game::item::ItemInstance;
use ro_protocol::enums::{
    EGameUpgradeErrorCodes as Code, ERuinFlagType, ERuinLimitedSlotType, ERuinType,
    EUpgradeRequestType as Type,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemSerial;

use super::fixture::*;

/// An Epic Arcstone of HP bonus (type 3), level 1 and 2: the rows 3003001 and 3003002 exist, 3003003 does not.
const HP_1: i32 = 3_001;
const HP_2: i32 = 3_002;

fn hp_row() -> RuneBonusRow {
    RuneBonusRow {
        kind: ERuinType::Hpbonus,
        minimum: 100,
        maximum: 100,
        weight: 5_000,
        flag: ERuinFlagType::Expirated,
        limited: ERuinLimitedSlotType::LeftHand,
        lifetime_minutes: 43_200,
    }
}

async fn jeweller() -> Smith {
    smith_with(content_with(|builder| {
        builder
            .rune_bonus(RuneBonusTable::OneHandTimed, 3_003_001, hp_row())
            .rune_bonus(RuneBonusTable::OneHandTimed, 3_003_002, hp_row())
    }))
    .await
}

fn stone(serial: i64, duration: i32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), ARCSTONE, 1, duration)
}

/// Two level-1 HP Arcstones and the scroll, optionally a Lucky Charm in slot 3.
fn pair(level: i32, charm: bool) -> Vec<(u16, ItemInstance)> {
    let mut items = vec![
        (0, stone(1, level)),
        (1, stone(2, level)),
        (2, held(3, ARCSTONE_SCROLL, 1)),
    ];
    if charm {
        items.push((3, held(4, LUCKY_CHARM, 1)));
    }
    items
}

fn up(materials: &[u8]) -> pawn::ServerJewelryUpgradeRequestParams {
    accessory(Type::UpgradeItem, (0, ARCSTONE), &[1], materials)
}

#[tokio::test]
async fn half_the_attempts_give_the_next_level_for_its_fee() {
    let mut s = jeweller().await;
    s.set_items(&pair(HP_1, false));
    let mark = s.mark();
    let job = s.attempt(&up(&[2]), 5_000);
    s.answer(job, Ok(()));
    assert_eq!(s.state(), [(0, 1, ARCSTONE.0, 1)]);
    assert_eq!(s.item(0).duration, HP_2, "the same stone one level up");
    // (level 1 % 100 + 1) x 100,000.
    assert_eq!(s.player().gold.0, GOLD - 200_000);
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (
            result.result_code,
            result.result_item_id,
            result.result_item_duration
        ),
        (Some(Code::UpgradeSucceeded), Some(ARCSTONE.0), Some(HP_2))
    );
    // One above 50 % fails: the stone, the second one and the scroll are gone (guessed, as an accessory).
    s.set_items(&pair(HP_1, false));
    s.rest();
    let job = s.attempt(&up(&[2]), 5_001);
    s.answer(job, Ok(()));
    assert!(s.state().is_empty());
}

#[tokio::test]
async fn a_lucky_charm_makes_it_certain() {
    let mut s = jeweller().await;
    s.set_items(&pair(HP_1, true));
    let job = s.attempt(&up(&[2, 3]), 10_000);
    s.answer(job, Ok(()));
    assert_eq!(s.state(), [(0, 1, ARCSTONE.0, 1)]);
    assert_eq!(s.item(0).duration, HP_2);
}

#[tokio::test]
async fn a_preview_names_the_next_level() {
    let mut s = jeweller().await;
    s.set_items(&pair(HP_1, false));
    let before = s.state();
    let mark = s.mark();
    s.send(&accessory(Type::PreviewNextItem, (0, ARCSTONE), &[1], &[2]));
    s.no_job();
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (result.result_item_id, result.result_item_duration),
        (Some(ARCSTONE.0), Some(HP_2))
    );
}

/// Another level beside it, no scroll, a foreign item, two scrolls, and the last level of its table.
#[tokio::test]
async fn what_does_not_make_an_arcstone_upgrade_is_refused() {
    let mut s = jeweller().await;
    let mut odd = pair(HP_1, false);
    odd[1] = (1, stone(2, HP_2));
    let mut two_scrolls = pair(HP_1, false);
    two_scrolls.push((4, held(5, ARCSTONE_SCROLL, 1)));
    let mut foreign = pair(HP_1, false);
    foreign.push((4, held(5, EARRING_SCROLL, 1)));
    for (items, materials, code) in [
        (odd, vec![2], Code::UpgradeNoMatch),
        (pair(HP_1, false), vec![], Code::UpgradeScrollFailed),
        (foreign, vec![2, 4], Code::UpgradeNoMatch),
        (two_scrolls, vec![2, 4], Code::UpgradeNoMatch),
        (pair(HP_2, false), vec![2], Code::UpgradeNoMatch),
    ] {
        s.set_items(&items);
        let mark = s.mark();
        s.send(&up(&materials));
        s.no_job();
        let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
        assert_eq!(result.result_code, Some(code), "{items:?} {materials:?}");
    }
    // Vacuum guard: the valid request starts.
    s.set_items(&pair(HP_1, false));
    let _job = s.attempt(&up(&[2]), 0);
}
