//! The accessory window: up with a second piece and shards, down with a degrade scroll.

use ro_db::ItemOpRecord;
use ro_game::item::ItemInstance;
use ro_protocol::enums::{EGameUpgradeErrorCodes as Code, EUpgradeRequestType as Type};
use ro_protocol::rpcs::modular_player_character_c as pawn;

use super::fixture::*;

/// Two +1 earrings, the scroll and five shards: 46.2 %, 400,000 gold, two shards.
fn earrings() -> [(u16, ItemInstance); 4] {
    [
        (0, held(1, EARRING_1, 1)),
        (1, held(2, EARRING_1, 1)),
        (2, held(3, EARRING_SCROLL, 2)),
        (3, held(4, EARRING_SHARD, 5)),
    ]
}

fn up(kind: Type) -> pawn::ServerJewelryUpgradeRequestParams {
    accessory(kind, (0, EARRING_1), &[1], &[2, 3])
}

// covers: rpc:ModularPlayerCharacter_C.Server_JewelryUpgradeRequest rpc:ModularPlayerCharacter_C.Client_JewelryUpgradeResult
#[tokio::test]
async fn a_success_takes_the_second_piece_and_gives_the_next_grade() {
    let mut s = smith().await;
    s.set_items(&earrings());
    let mark = s.mark();
    let job = s.attempt(&up(Type::UpgradeItem), 4_620);
    assert!(
        s.names(mark).is_empty(),
        "nothing is told before the commit"
    );
    s.answer(job, Ok(()));
    assert_eq!(
        s.state(),
        [
            (0, 1, EARRING_2.0, 1),
            (2, 3, EARRING_SCROLL.0, 1),
            (3, 4, EARRING_SHARD.0, 3)
        ]
    );
    assert_eq!(s.player().gold.0, GOLD - 400_000);
    // The window reads the inventory when the result arrives, so the taken slots go first.
    assert_eq!(
        s.names(mark),
        [
            "ChangeGoldClinetSend",
            "UpdateInventoryNativeRobItemClinet",
            "UpdateInventoryNativeRobItemClinet",
            "UpdateInventoryNativeRobItemClinet",
            "Client_JewelryUpgradeResult"
        ]
    );
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (
            result.upgrade_request_type,
            result.main_item_slot.unwrap_or(0),
            result.result_code,
            result.result_item_id,
            result.result_item_duration
        ),
        (
            Some(Type::UpgradeItem),
            0,
            Some(Code::UpgradeSucceeded),
            Some(EARRING_2.0),
            Some(1)
        )
    );
}

/// A failure destroys the accessory; the client's result handler does nothing for item 0, so the empty
/// slot gets a record of its own.
#[tokio::test]
async fn a_failure_destroys_the_accessory_and_tells_its_slot() {
    let mut s = smith().await;
    s.set_items(&earrings());
    let mark = s.mark();
    let job = s.attempt(&up(Type::UpgradeItem), 4_621);
    let record = s.answer(job, Ok(()));
    assert!(
        record
            .ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Delete { serial: 1, .. }))
    );
    assert_eq!(
        s.state(),
        [(2, 3, EARRING_SCROLL.0, 1), (3, 4, EARRING_SHARD.0, 3)]
    );
    let removed: Vec<_> = s
        .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
        .into_iter()
        .filter(|p| p.is_remove)
        .map(|p| p.slot.unwrap_or(0))
        .collect();
    assert_eq!(removed.len(), 2);
    assert!(removed.contains(&0) && removed.contains(&1), "{removed:?}");
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (result.result_code, result.result_item_id),
        (None, None),
        "`UpgradeFailed` is 0, and the engine sends no zero parameter"
    );
}

/// The serial the instance draws for the second piece of a degrade.
const TWIN_SERIAL: i64 = 900;

/// A degrade splits the accessory into two of the grade below (official: F 21292 / F 21293, 2025-06-05): the
/// item keeps its slot and serial, the second piece takes the first free slot with a new serial, and needs
/// no second accessory laid in.
#[tokio::test]
async fn a_degrade_gives_two_pieces_of_the_grade_below_and_needs_no_second_piece() {
    let mut s = smith_drawing_serials(TWIN_SERIAL).await;
    s.set_items(&[(5, held(1, EARRING_2, 1)), (6, held(2, EARRING_DEGRADE, 1))]);
    let mark = s.mark();
    let job = s.attempt(
        &accessory(Type::UpgradeItem, (5, EARRING_2), &[], &[6]),
        10_000,
    );
    let record = s.answer(job, Ok(()));
    assert_eq!(
        record
            .ops
            .iter()
            .filter(|op| matches!(op, ItemOpRecord::Create { .. }))
            .count(),
        1,
        "{record:?}"
    );
    assert_eq!(
        s.state(),
        [(0, TWIN_SERIAL, EARRING_1.0, 1), (5, 1, EARRING_1.0, 1)]
    );
    assert_eq!(s.player().gold.0, GOLD - 100_000);
    // The second piece is a new slot: the client learns it whole, before the window's result.
    let names = s.names(mark);
    assert_eq!(names.first(), Some(&"ChangeGoldClinetSend"), "{names:?}");
    assert_eq!(
        names.last(),
        Some(&"Client_JewelryUpgradeResult"),
        "{names:?}"
    );
    let looted: Vec<pawn::ClientReceiveLootParams> = s.calls(mark);
    assert_eq!(looted.len(), 1, "{names:?}");
    let removed: Vec<_> = s
        .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
        .into_iter()
        .map(|p| (p.slot.unwrap_or(0), p.is_remove))
        .collect();
    assert_eq!(removed, [(6, true)], "only the scroll is taken");
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (result.main_item_slot.unwrap_or(0), result.result_item_id),
        (5, Some(EARRING_1.0))
    );
}

/// The second piece of a degrade needs a free slot: a full bag is refused with `UpgradeEmptySlotNeeded`
/// before the roll, and nothing is taken.
#[tokio::test]
async fn a_degrade_without_a_free_slot_is_refused() {
    let mut s = smith_drawing_serials(TWIN_SERIAL).await;
    let full: Vec<(u16, ItemInstance)> = (0..32)
        .map(|slot| match slot {
            5 => (5, held(1, EARRING_2, 1)),
            6 => (6, held(2, EARRING_DEGRADE, 1)),
            other => (other, held(100 + i64::from(other), OTHER_EARRING_1, 1)),
        })
        .collect();
    assert_eq!(
        full.len(),
        32,
        "vacuum guard: every inventory slot is filled"
    );
    s.set_items(&full);
    let before = s.state();
    let mark = s.mark();
    s.send(&accessory(Type::UpgradeItem, (5, EARRING_2), &[], &[6]));
    s.no_job();
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(result.result_code, Some(Code::UpgradeEmptySlotNeeded));
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
}

/// The second piece must be there, be the same item and lie in a slot of its own; the shards must be
/// enough; the client's item number must be the slot's.
#[tokio::test]
async fn what_the_window_would_not_send_is_refused() {
    let mut s = smith().await;
    let [main, second, scroll, shards] = earrings();
    let degrade = (4, held(5, EARRING_DEGRADE, 1));
    let other = (5, held(6, OTHER_EARRING_1, 1));
    let one_shard = (6, held(7, EARRING_SHARD, 1));
    s.set_items(&[main, second, scroll, shards, degrade, other, one_shard]);
    let before = s.state();
    let ask = |item, second: &[u8], materials: &[u8]| {
        accessory(Type::UpgradeItem, (0, item), second, materials)
    };
    for (request, code) in [
        (ask(EARRING_1, &[], &[2, 3]), Code::UpgradeNoMatch),
        (ask(EARRING_1, &[5], &[2, 3]), Code::UpgradeNoMatch),
        (ask(EARRING_1, &[1, 5], &[2, 3]), Code::UpgradeNoMatch),
        (ask(EARRING_1, &[0], &[2, 3]), Code::UpgradeNoMatch),
        (ask(EARRING_1, &[1], &[2, 6]), Code::UpgradeNoMatch),
        (ask(EARRING_2, &[1], &[2, 3]), Code::UpgradeNoMatch),
        (ask(EARRING_1, &[1], &[3]), Code::UpgradeScrollFailed),
        // The degrade scroll of +2 does not fit a +1.
        (ask(EARRING_1, &[], &[4]), Code::UpgradeScrollFailed),
    ] {
        let mark = s.mark();
        s.send(&request);
        s.no_job();
        let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
        assert_eq!(
            (result.result_code, result.result_item_id.unwrap_or(0)),
            (Some(code), 0),
            "{request:?}"
        );
    }
    // A degrade takes no second piece.
    let pair = [
        (0, held(1, EARRING_2, 1)),
        (1, held(2, EARRING_2, 1)),
        (2, held(3, EARRING_DEGRADE, 1)),
    ];
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    s.set_items(&pair);
    let mark = s.mark();
    s.send(&ask(EARRING_2, &[1], &[2]));
    s.no_job();
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(result.result_code, Some(Code::UpgradeNoMatch));
    // Vacuum guard: the valid request starts.
    s.set_items(&earrings());
    let _job = s.attempt(&up(Type::UpgradeItem), 0);
}

#[tokio::test]
async fn a_preview_shows_the_next_grade_and_changes_nothing() {
    let mut s = smith().await;
    s.set_items(&earrings());
    let before = s.state();
    let mark = s.mark();
    s.send(&up(Type::PreviewNextItem));
    s.no_job();
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    let result: pawn::ClientJewelryUpgradeResultParams = s.one(mark);
    assert_eq!(
        (
            result.upgrade_request_type,
            result.result_code,
            result.result_item_id
        ),
        (
            Some(Type::PreviewNextItem),
            Some(Code::UpgradeSucceeded),
            Some(EARRING_2.0)
        )
    );
}
