//! `ServerKostumRuneItem`: a coupon gives a costume its bonus and is used up (Phase 4 Task 35, K210 (4)).

use std::time::Duration;

use ro_game::item::service::costume_rune::{
    CostumeRuneRefusal, NFT_FEATURE_INTERVAL, refusal_text,
};
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_game::player::RuneSlot;
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Gold, ItemId, ItemSerial};

use crate::{
    BLUE, COUPON, COUPON_PRICE, FREE_COUPON, ORB, PURSE, RED, SWORD, Services, flagged, held, inv,
    rows, services,
};

fn request(costume: u8, coupon: u8) -> pc::ServerKostumRuneItemParams {
    pc::ServerKostumRuneItemParams {
        itemslot: Some(costume),
        scrol_slot: Some(coupon),
    }
}

/// How many `ClinetKostumRuneItem` the client got since `mark`.
fn ends(s: &Services, mark: usize) -> usize {
    s.controller_calls::<pc::ClinetKostumRuneItemParams>(mark)
        .len()
}

const BONUS: RuneSlot = RuneSlot {
    is_empty: false,
    is_open: true,
    kind: ERuinType::Hpbonus,
    value: 75,
    limited: ERuinLimitedSlotType::None,
    flag: ERuinFlagType::None,
    expiration_time: 0,
};

// covers: rpc:MMOPlayerController_C.ServerKostumRuneItem rpc:MMOPlayerController_C.ClinetKostumRuneItem
#[tokio::test]
async fn a_coupon_gives_the_costume_its_bonus_and_is_used_up() {
    let mut s = services().await;
    let end = s.now() + jiff::SignedDuration::from_hours(1);
    // A bonus in the first slot is replaced, one in the second stays.
    let old = RuneSlot { value: 3, ..BONUS };
    let costume = ItemInstance {
        expires_at: Some(end),
        runes: [old, old, RuneSlot::default(), RuneSlot::default()],
        ..held(1, RED, 1)
    };
    s.set_items(&[(inv(0), costume), (inv(1), held(2, COUPON, 3))]);
    let mark = s.mark();
    s.controller_rpc(&request(0, 1));
    assert_eq!(ends(&s, mark), 0, "nothing is told before the commit");
    let record = s.answer(Ok(()));
    let after = s.item(inv(0)).unwrap();
    assert_ne!(after.serial, costume.serial, "a new object (K58)");
    assert_eq!(
        after,
        ItemInstance {
            serial: after.serial,
            runes: [BONUS, old, RuneSlot::default(), RuneSlot::default()],
            ..costume
        }
    );
    assert_eq!(s.item(inv(1)), Some(held(2, COUPON, 2)), "one piece");
    assert_eq!(s.player().gold, Gold(PURSE.0 - COUPON_PRICE));
    let (mut items, gold) = rows(&record);
    items.sort_unstable();
    // EItemDeleteOperationType::DeleteOperationItemExchange, EGiveItemType::ChangeItemModule 25,
    // EGoldLossType::RuneCost 16.
    let removal =
        u8::from(ro_protocol::enums::EItemDeleteOperationType::DeleteOperationItemExchange);
    assert_eq!(
        items,
        [
            (COUPON.0, -1, removal.into()),
            (RED.0, -1, removal.into()),
            (RED.0, 1, 25)
        ]
    );
    assert_eq!(gold, [(-COUPON_PRICE, 16)]);
    assert_eq!(ends(&s, mark), 1);
    assert!(matches!(&s.lines().await[..], [(_, true)]));
}

/// The game's own coupons cost nothing: no gold leaves, no gold row is written and the client hears of
/// none, even with an empty purse.
#[tokio::test]
async fn a_free_coupon_moves_no_gold() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, RED, 1)), (inv(1), held(2, FREE_COUPON, 1))]);
    s.player_mut().gold = Gold(0);
    let mark = s.mark();
    s.controller_rpc(&request(0, 1));
    let record = s.answer(Ok(()));
    assert_eq!(s.item(inv(0)).unwrap().runes[0], BONUS, "vacuum guard");
    assert_eq!(s.item(inv(1)), None);
    assert_eq!(s.player().gold, Gold(0));
    assert_eq!(rows(&record).1, []);
    assert!(
        s.pawn_calls::<pawn::ChangeGoldClinetSendParams>(mark)
            .is_empty()
    );
    assert_eq!(ends(&s, mark), 1);
}

#[tokio::test]
async fn a_refusal_changes_nothing_and_gives_the_window_back() {
    let sealed = |item| flagged(item, ItemFlag::ItemFlagSealedNone);
    let test_shop = ItemInstance {
        is_test_shop_item: true,
        ..held(2, COUPON, 1)
    };
    let (costume, coupon) = (held(1, RED, 1), held(2, COUPON, 1));
    use CostumeRuneRefusal as Refusal;
    for (what, first, second, asked, gold, why) in [
        (
            "no costume",
            held(1, SWORD, 1),
            coupon,
            request(0, 1),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "no coupon",
            costume,
            held(2, ORB, 1),
            request(0, 1),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "the wrong way round",
            costume,
            coupon,
            request(1, 0),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "an empty slot",
            costume,
            coupon,
            request(0, 5),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "one slot twice",
            costume,
            coupon,
            request(1, 1),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "no such slot",
            costume,
            coupon,
            request(0, 255),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "protected costume",
            sealed(costume),
            coupon,
            request(0, 1),
            PURSE,
            Refusal::Protected,
        ),
        (
            "protected coupon",
            costume,
            sealed(coupon),
            request(0, 1),
            PURSE,
            Refusal::Protected,
        ),
        (
            "test shop coupon",
            costume,
            test_shop,
            request(0, 1),
            PURSE,
            Refusal::WrongItems,
        ),
        (
            "no gold",
            costume,
            coupon,
            request(0, 1),
            Gold(COUPON_PRICE - 1),
            Refusal::NotEnoughGold,
        ),
    ] {
        let mut s = services().await;
        s.set_items(&[(inv(0), first), (inv(1), second)]);
        s.player_mut().gold = gold;
        let mark = s.mark();
        s.controller_rpc(&asked);
        s.no_job();
        assert_eq!(s.items(), [(inv(0), first), (inv(1), second)], "{what}");
        assert_eq!(s.player().gold, gold, "{what}");
        assert_eq!(ends(&s, mark), 1, "{what}");
        let line = (refusal_text(why).to_owned(), false);
        assert_eq!(s.lines().await, [line], "{what}");
    }
}

/// Anti-dupe: a second request while the first waits takes nothing, and a transaction the database
/// refuses leaves the costume, the coupon and the gold as they were.
#[tokio::test]
async fn a_coupon_is_spent_once_and_a_failed_commit_gives_nothing() {
    let mut s = services().await;
    let (costume, coupon) = (held(1, RED, 1), held(2, COUPON, 1));
    let before = [(inv(0), costume), (inv(1), coupon)];
    s.set_items(&before);
    s.controller_rpc(&request(0, 1));
    let job = s.next_job();
    s.rest();
    let mark = s.mark();
    s.controller_rpc(&request(0, 1));
    s.no_job();
    assert_eq!(ends(&s, mark), 1, "refused, the window is given back");
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    let mark = s.mark();
    s.h.tick();
    s.h.tick();
    assert_eq!(s.items(), before);
    assert_eq!(s.player().gold, PURSE);
    assert_eq!(ends(&s, mark), 1);
    // The coupon is gone after a commit: the same request finds none.
    s.rest();
    s.controller_rpc(&request(0, 1));
    s.answer(Ok(()));
    s.rest();
    s.controller_rpc(&request(0, 1));
    s.no_job();
    let left: Vec<(ItemId, ItemSerial)> = s
        .items()
        .into_iter()
        .map(|(_, item)| (item.item, item.serial))
        .collect();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, RED);
}

/// K197 (2): the strictest binding of the costume and the coupon passes to the costume, so the value of a
/// bound coupon never reaches a tradeable one; a sealed or locked one takes no part (final review I-2).
#[tokio::test]
async fn a_bound_coupon_binds_the_costume_and_a_locked_one_takes_no_part() {
    use ItemFlag as F;
    for (costume, coupon, after) in [
        (F::ItemFlagNone, F::ItemFlagNone, Some(F::ItemFlagNone)),
        (
            F::ItemFlagNone,
            F::ItemFlagSoulbound,
            Some(F::ItemFlagSoulbound),
        ),
        (
            F::ItemFlagSoulbound,
            F::ItemFlagNone,
            Some(F::ItemFlagSoulbound),
        ),
        (
            F::ItemFlagSoulbound,
            F::ItemFlagBound,
            Some(F::ItemFlagBound),
        ),
        (
            F::ItemFlagNotTrade,
            F::ItemFlagNone,
            Some(F::ItemFlagNotTrade),
        ),
        (F::ItemFlagNone, F::ItemFlagLockall, None),
        (F::ItemFlagSealed, F::ItemFlagNone, None),
        (F::ItemFlagNone, F::ItemFlagDuplicate, None),
    ] {
        let mut s = services().await;
        let before = [
            (inv(0), flagged(held(1, RED, 1), costume)),
            (inv(1), flagged(held(2, COUPON, 1), coupon)),
        ];
        s.set_items(&before);
        let mark = s.mark();
        s.controller_rpc(&request(0, 1));
        if let Some(flag) = after {
            s.answer(Ok(()));
            let item = s.item(inv(0)).unwrap();
            assert_eq!(
                (item.flag, item.runes[0]),
                (flag, BONUS),
                "{costume:?} {coupon:?}"
            );
        } else {
            s.no_job();
            assert_eq!(s.items(), before, "{costume:?} {coupon:?}");
            let line = (
                refusal_text(CostumeRuneRefusal::WrongItems).to_owned(),
                false,
            );
            assert_eq!(s.lines().await, [line]);
        }
        assert_eq!(ends(&s, mark), 1, "the window is given back");
    }
}

/// F 14752 (staff answer of 2022-09-22), RE-1.2: an NFT costume changes its feature once a minute, and the server
/// keeps the wait (the client has no timer). An ordinary costume waits only the services' second meanwhile; the
/// NFT costume's second change within the minute is refused and changes nothing; at the minute it changes again.
#[tokio::test]
async fn an_nft_costume_changes_its_feature_once_a_minute() {
    let mut s = services().await;
    let nft = flagged(held(1, RED, 1), ItemFlag::ItemFlagNft);
    s.set_items(&[
        (inv(0), nft),
        (inv(1), held(2, COUPON, 3)),
        (inv(2), held(3, BLUE, 1)),
    ]);
    s.controller_rpc(&request(0, 1));
    s.answer(Ok(()));
    let changed = s.item(inv(0)).unwrap();
    assert_eq!(
        (changed.flag, changed.runes[0]),
        (ItemFlag::ItemFlagNft, BONUS),
        "vacuum guard: the first change"
    );
    // An ordinary costume one second later.
    s.rest();
    s.controller_rpc(&request(2, 1));
    s.answer(Ok(()));
    assert_eq!(
        s.item(inv(2)).unwrap().runes[0],
        BONUS,
        "an ordinary costume"
    );
    s.lines().await;
    // The NFT costume one second before its minute.
    s.h.clock
        .advance(NFT_FEATURE_INTERVAL - Duration::from_secs(2));
    s.h.tick();
    let before = s.items();
    let mark = s.mark();
    s.controller_rpc(&request(0, 1));
    s.no_job();
    assert_eq!(s.items(), before, "nothing changed");
    assert_eq!(ends(&s, mark), 1, "the window is given back");
    let line = (
        refusal_text(CostumeRuneRefusal::NftTooSoon).to_owned(),
        false,
    );
    assert_eq!(s.lines().await, [line]);
    s.h.clock.advance(Duration::from_secs(1));
    s.h.tick();
    s.controller_rpc(&request(0, 1));
    // The minute also brings the character's periodic save (a snapshot job), queued before or beside the change's.
    let mut saves = 0;
    let change = loop {
        match s.jobs.try_recv() {
            Ok(ro_game::persist::PersistJob::Snapshot(_)) => saves += 1,
            Ok(ro_game::persist::PersistJob::ItemTxn(job)) => break job,
            other => panic!("expected the change's item transaction, got {other:?}"),
        }
    };
    assert_eq!(saves, 1, "vacuum guard: the minute's save");
    change.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(
        s.item(inv(1)),
        None,
        "at the minute: the third coupon is spent"
    );
}
