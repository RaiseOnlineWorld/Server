//! K319: the claim of a kept item through the instance (`InstanceInput::ItemRecoveryClaim`). The server wiring
//! hands the row as a window's list read it; the instance plans the claim against memory and the month served
//! now, starts one Exchange that pays and carries the row's conditional mark with the item for the Auction
//! House box (official forum F 31073), and answers once the commit arrived. The persistence handle has no
//! writer: the test answers each job as the database would (that the database takes a row's mark once and
//! fills the box is `ro-db`'s `tests/recoverable_item`, on Postgres and in memory).
//!
//! The reclaim of a lost item (K341 (3), the clan socket's `item-recovery` buy of a lost row) is the same claim
//! with the terms of the item's recovery row: the asset's fee in gold instead of the row's guessed price, the
//! asset's item back, behind a premium when asked. A lost row without terms is never claimed.

use jiff::{SignedDuration, Timestamp};
use ro_db::{
    AccountPremium, KeptItem, NewItemRow, RecoverableItem, RecoverableSource, RecoveryWrite,
};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_game::item_recovery::{
    ClaimOrder, ClaimRefusal, ClaimReply, ReclaimTerms, RecoveryCalendar,
};
use ro_game::premium::Premiums;
use ro_protocol::enums::{ItemFlag, MerchantState};
use ro_util::{CharacterId, Clock, Gold};
use tokio::sync::oneshot::{self, error::TryRecvError};

use super::fixture::*;

/// What the sale paid for the kept bracers, and so their price.
const PRICE: i64 = 7_680;
/// The kept row's number.
const KEPT: i64 = 31;
/// What the player holds besides: three scrolls in slot 0.
const SCROLLS: u32 = 3;

fn now_s(s: &Smith) -> i64 {
    s.h.clock.unix_millis() / 1_000
}

/// The +6 bracers of serial 9, sold for [`PRICE`] `ago_s` seconds ago.
fn kept(s: &Smith, ago_s: i64) -> RecoverableItem {
    kept_at(Timestamp::from_second(now_s(s) - ago_s).unwrap())
}

/// The +6 bracers of serial 9, sold for [`PRICE`] at `at`.
fn kept_at(at: Timestamp) -> RecoverableItem {
    RecoverableItem {
        id: KEPT,
        kept: KeptItem {
            source: RecoverableSource::Sold,
            item: held(9, BRACERS_6, 1).to_row().unwrap(),
            sale_price: PRICE,
            price: PRICE,
        },
        kept_at: at,
        claimed_at: None,
    }
}

/// The start of the month served at the instance's clock (the default settings: the game day dated the first,
/// 22:00 Turkish time; F 31073).
fn since(s: &Smith) -> Timestamp {
    let now = Timestamp::from_millisecond(s.h.clock.unix_millis()).unwrap();
    RecoveryCalendar::default().served_since(now).unwrap()
}

/// The claim of the transaction: its row, the month start and the item for the box.
fn claim_of(record: &ro_db::ItemTxnRecord) -> (i64, Timestamp, NewItemRow) {
    let Some(RecoveryWrite::Claim {
        id,
        kept_since,
        item,
    }) = &record.recovery
    else {
        panic!("a claim: {:?}", record.recovery);
    };
    assert!(
        record.ops.is_empty(),
        "nothing enters the bags, the item waits in the box: {:?}",
        record.ops
    );
    (*id, *kept_since, NewItemRow::clone(item))
}

/// The wiring hands the claim of `entry` for `character` to the instance (one tick).
fn claim_as(
    s: &mut Smith,
    character: CharacterId,
    entry: RecoverableItem,
) -> oneshot::Receiver<ClaimReply> {
    let (reply, answer) = oneshot::channel();
    s.h.input(InstanceInput::ItemRecoveryClaim(Box::new(ClaimOrder {
        character,
        entry,
        terms: None,
        reply,
    })));
    answer
}

/// The asset's fee of the reclaim: not the row's guessed price ([`LOST_GUESS`]).
const FEE: i64 = 12_345;
/// The price the row was kept with (`LOST_PRICE_FACTOR` × `BuyPrice`, guessed): never taken by a reclaim.
const LOST_GUESS: i64 = 999;

/// The +6 bracers of serial 9, lost in a failed upgrade `ago_s` seconds ago.
fn lost_row(s: &Smith, ago_s: i64) -> RecoverableItem {
    RecoverableItem {
        id: KEPT,
        kept: KeptItem {
            source: RecoverableSource::LostInUpgrade,
            item: held(9, BRACERS_6, 1).to_row().unwrap(),
            sale_price: 0,
            price: LOST_GUESS,
        },
        kept_at: Timestamp::from_second(now_s(s) - ago_s).unwrap(),
        claimed_at: None,
    }
}

/// The asset's row: the lost +6 bracers come back as +1 bracers, bound, for [`FEE`].
fn terms(needs_premium: bool) -> ReclaimTerms {
    ReclaimTerms {
        item: BRACERS_6,
        flag: ItemFlag::ItemFlagNone,
        recovered: BRACERS_1,
        recovered_flag: ItemFlag::ItemFlagSoulbound,
        fee: Gold(FEE),
        needs_premium,
    }
}

/// The wiring hands the reclaim of `entry` on `terms` to the instance (one tick).
fn reclaim(
    s: &mut Smith,
    entry: RecoverableItem,
    terms: ReclaimTerms,
) -> oneshot::Receiver<ClaimReply> {
    let (reply, answer) = oneshot::channel();
    let character = s.player().character;
    s.h.input(InstanceInput::ItemRecoveryClaim(Box::new(ClaimOrder {
        character,
        entry,
        terms: Some(terms),
        reply,
    })));
    answer
}

/// An active premium for 100 hours.
fn with_premium(s: &mut Smith) {
    let now = now_s(s);
    let row = AccountPremium {
        premium_type: 1,
        active_server: 0,
        expires_at: Timestamp::from_second(now + 360_000).unwrap(),
        is_active: true,
    };
    s.player_mut().premiums = Premiums::from_stored(
        &[row],
        now,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert!(
        s.player().premiums.active().is_some(),
        "vacuum guard: premium"
    );
}

/// The player's items of `item` as (serial, pieces, flag).
fn pieces_of(s: &Smith, item: ro_util::ItemId) -> Vec<(i64, u32, ItemFlag)> {
    s.player()
        .inventory
        .all()
        .filter(|e| e.item.item == item)
        .map(|e| (e.item.serial.0, e.item.amount, e.item.flag))
        .collect()
}

fn claim(s: &mut Smith, entry: RecoverableItem) -> oneshot::Receiver<ClaimReply> {
    let character = s.player().character;
    claim_as(s, character, entry)
}

/// The player's bracers as (serial, item, pieces, duration).
fn bracers(s: &Smith) -> Vec<(i64, i32, u32, i32)> {
    s.player()
        .inventory
        .all()
        .filter(|e| e.item.item == BRACERS_6)
        .map(|e| {
            (
                e.item.serial.0,
                e.item.item.0,
                e.item.amount,
                e.item.duration,
            )
        })
        .collect()
}

/// The first serial the claimer's instance draws for a new item.
const FIRST_SERIAL: i64 = 5_000;

/// The player, whose instance draws serials for new items (the upgrade harness alone has no serial source,
/// and a claim creates its item in the box: without one the transaction is refused before it reaches the
/// writer).
async fn claimer() -> Smith {
    smith_drawing_serials(FIRST_SERIAL).await
}

fn ready(s: &mut Smith) {
    s.set_items(&[(0, held(1, COMMON_SCROLL, SCROLLS))]);
}

#[tokio::test]
async fn a_claim_lands_in_the_auction_house_box_once_and_takes_its_price() {
    let mut s = claimer().await;
    ready(&mut s);
    assert!(bracers(&s).is_empty(), "vacuum guard: no bracers before");
    let row = kept(&s, 3_600);
    let mut answer = claim(&mut s, row);
    // Nothing changes and nothing is answered before the commit.
    assert_eq!(answer.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(s.player().gold, Gold(GOLD));
    let job = s.next_job();
    let (id, kept_since, item) = claim_of(&job.record);
    assert_eq!((id, kept_since), (KEPT, since(&s)));
    assert_eq!(
        (item.item_id, item.amount, item.duration),
        (BRACERS_6.0, 1, BRACERS_DURATION)
    );
    assert_eq!(
        item.serial, FIRST_SERIAL,
        "a new serial, not the sold one (9)"
    );
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-PRICE));
    s.answer(job, Ok(()));
    assert_eq!(answer.try_recv(), Ok(ClaimReply::Claimed));
    assert_eq!(s.player().gold, Gold(GOLD - PRICE));
    assert!(
        bracers(&s).is_empty(),
        "the bracers wait in the Auction House box, not in the bag"
    );

    // The same row again, from a list read before the claim: the database refuses the mark, nothing changes.
    let row = kept(&s, 3_600);
    let mut again = claim(&mut s, row);
    let job = s.next_job();
    let (id, kept_since, item) = claim_of(&job.record);
    assert_eq!((id, kept_since), (KEPT, since(&s)));
    assert_eq!(item.serial, FIRST_SERIAL + 1, "a serial of its own");
    s.answer(job, Err(ItemTxnFailure::Conflict));
    assert_eq!(
        again.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::NotCommitted))
    );
    assert_eq!(s.player().gold, Gold(GOLD - PRICE));

    // From a list read after it: refused at once, no job.
    let mut taken = kept(&s, 3_600);
    taken.claimed_at = Some(Timestamp::from_second(now_s(&s)).unwrap());
    let mut late = claim(&mut s, taken);
    assert_eq!(
        late.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::Claimed))
    );
    s.no_job();
    assert_eq!(s.player().gold, Gold(GOLD - PRICE));
}

#[tokio::test]
async fn a_claim_while_busy_of_last_month_or_unaffordable_writes_nothing() {
    let mut s = claimer().await;
    ready(&mut s);
    // Vacuum guard: the same claim passes as the player stands.
    let row = kept(&s, 3_600);
    let mut answer = claim(&mut s, row);
    let job = s.next_job();
    s.answer(job, Err(ItemTxnFailure::Conflict));
    assert_eq!(
        answer.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::NotCommitted))
    );

    type Setup = fn(&mut Smith) -> RecoverableItem;
    let cases: [(&str, Setup, ClaimRefusal); 3] = [
        (
            "a stall",
            |s| {
                s.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
                kept(s, 3_600)
            },
            ClaimRefusal::Busy,
        ),
        (
            "kept a second before the month served began (F 31073)",
            |s| kept_at(since(s).checked_sub(SignedDuration::from_secs(1)).unwrap()),
            ClaimRefusal::TooOld,
        ),
        (
            "one gold short",
            |s| {
                s.player_mut().gold = Gold(PRICE - 1);
                kept(s, 3_600)
            },
            ClaimRefusal::NotEnoughGold,
        ),
    ];
    for (what, setup, refusal) in cases {
        let mut s = claimer().await;
        ready(&mut s);
        let entry = setup(&mut s);
        let (gold, state) = (s.player().gold, s.state());
        let mut answer = claim(&mut s, entry);
        assert_eq!(
            answer.try_recv(),
            Ok(ClaimReply::Refused(refusal)),
            "{what}"
        );
        s.no_job();
        assert_eq!((s.player().gold, s.state()), (gold, state), "{what}");
    }

    // A character that does not play here.
    let mut s = claimer().await;
    ready(&mut s);
    let entry = kept(&s, 3_600);
    let mut answer = claim_as(&mut s, CharacterId(999_999), entry);
    assert_eq!(answer.try_recv(), Ok(ClaimReply::NotHere));
    s.no_job();
}

/// The item waits in the Auction House box: a bag with every slot taken does not stop a claim, and a row kept at
/// the first moment of the month served is claimed.
#[tokio::test]
async fn a_full_bag_does_not_stop_a_claim() {
    let mut s = claimer().await;
    let full: Vec<_> = (0..32)
        .map(|i| (i, held(100 + i64::from(i), BRACERS_1, 1)))
        .collect();
    s.set_items(&full);
    let state = s.state();
    let row = kept_at(since(&s));
    let mut answer = claim(&mut s, row);
    let job = s.next_job();
    assert_eq!(claim_of(&job.record).0, KEPT);
    s.answer(job, Ok(()));
    assert_eq!(answer.try_recv(), Ok(ClaimReply::Claimed));
    assert_eq!(s.player().gold, Gold(GOLD - PRICE));
    assert_eq!(s.state(), state, "the bag is as it was");
}

/// K145: the commit's answer is lost, so memory can follow neither way: the player is disconnected and the
/// claim answered as unknown.
#[tokio::test]
async fn a_lost_commit_answer_disconnects_the_claimer() {
    let mut s = claimer().await;
    ready(&mut s);
    let row = kept(&s, 3_600);
    let mut answer = claim(&mut s, row);
    let job = s.next_job();
    assert!(
        s.h.instance.player(s.h.viewer).is_some(),
        "vacuum guard: in the game while the claim waits"
    );
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    assert_eq!(answer.try_recv(), Ok(ClaimReply::Unknown));
    assert!(s.h.instance.player(s.h.viewer).is_none(), "disconnected");
}

#[tokio::test]
async fn a_pool_reclaim_takes_the_assets_fee_and_gives_its_item_once() {
    let mut s = claimer().await;
    ready(&mut s);
    assert!(
        pieces_of(&s, BRACERS_1).is_empty(),
        "vacuum guard: none before"
    );
    let row = lost_row(&s, 3_600);
    let mut answer = reclaim(&mut s, row, terms(false));
    assert_eq!(answer.try_recv(), Err(TryRecvError::Empty));
    let job = s.next_job();
    let (id, kept_since, item) = claim_of(&job.record);
    assert_eq!((id, kept_since), (KEPT, since(&s)));
    let soulbound = i16::from(u8::from(ItemFlag::ItemFlagSoulbound));
    assert_eq!(
        (item.item_id, item.amount, item.item_flag, item.serial),
        (BRACERS_1.0, 1, soulbound, FIRST_SERIAL),
        "the asset's item with its flag, a new serial"
    );
    assert_eq!(
        job.record.gold.map(|g| g.delta.get()),
        Some(-FEE),
        "the asset's fee, not the row's price"
    );
    s.answer(job, Ok(()));
    assert_eq!(answer.try_recv(), Ok(ClaimReply::Claimed));
    assert_eq!(s.player().gold, Gold(GOLD - FEE));
    assert!(
        pieces_of(&s, BRACERS_1).is_empty(),
        "the reclaimed item waits in the Auction House box"
    );
    assert!(
        pieces_of(&s, BRACERS_6).is_empty(),
        "the lost item stays lost"
    );

    // The same row again: the database refuses the mark, nothing changes.
    let row = lost_row(&s, 3_600);
    let mut again = reclaim(&mut s, row, terms(false));
    let job = s.next_job();
    s.answer(job, Err(ItemTxnFailure::Conflict));
    assert_eq!(
        again.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::NotCommitted))
    );
    // A row read as claimed: refused at once, no job.
    let mut taken = lost_row(&s, 3_600);
    taken.claimed_at = Some(Timestamp::from_second(now_s(&s)).unwrap());
    let mut late = reclaim(&mut s, taken, terms(false));
    assert_eq!(
        late.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::Claimed))
    );
    s.no_job();
    assert_eq!(s.player().gold, Gold(GOLD - FEE), "paid once");
}

#[tokio::test]
async fn a_pool_reclaim_without_the_fee_the_premium_or_of_another_row_writes_nothing() {
    type Setup = fn(&mut Smith) -> (RecoverableItem, ReclaimTerms);
    let cases: [(&str, Setup, ClaimRefusal); 5] = [
        (
            "one gold short of the fee",
            |s| {
                s.player_mut().gold = Gold(FEE - 1);
                (lost_row(s, 3_600), terms(false))
            },
            ClaimRefusal::NotEnoughGold,
        ),
        (
            "the asset asks for a premium the player has not",
            |s| (lost_row(s, 3_600), terms(true)),
            ClaimRefusal::NeedsPremium,
        ),
        (
            "a sold row",
            |s| {
                let mut row = lost_row(s, 3_600);
                row.kept.source = RecoverableSource::Sold;
                (row, terms(false))
            },
            ClaimRefusal::NotKept,
        ),
        (
            "a lost row of another item",
            |s| {
                let mut row = lost_row(s, 3_600);
                row.kept.item.item_id = BRACERS_1.0;
                (row, terms(false))
            },
            ClaimRefusal::NotKept,
        ),
        (
            "a lost row with another flag",
            |s| {
                let mut row = lost_row(s, 3_600);
                row.kept.item.item_flag = i16::from(u8::from(ItemFlag::ItemFlagSoulbound));
                (row, terms(false))
            },
            ClaimRefusal::NotKept,
        ),
    ];
    for (what, setup, refusal) in cases {
        let mut s = claimer().await;
        ready(&mut s);
        let (entry, terms) = setup(&mut s);
        let (gold, state) = (s.player().gold, s.state());
        let mut answer = reclaim(&mut s, entry, terms);
        assert_eq!(
            answer.try_recv(),
            Ok(ClaimReply::Refused(refusal)),
            "{what}"
        );
        s.no_job();
        assert_eq!((s.player().gold, s.state()), (gold, state), "{what}");
    }

    // Vacuum guards: the fee exactly, and the premium the asset asks for, pass.
    let mut s = claimer().await;
    ready(&mut s);
    s.player_mut().gold = Gold(FEE);
    with_premium(&mut s);
    let row = lost_row(&s, 3_600);
    let mut answer = reclaim(&mut s, row, terms(true));
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-FEE));
    s.answer(job, Ok(()));
    assert_eq!(answer.try_recv(), Ok(ClaimReply::Claimed));
    assert_eq!(s.player().gold, Gold(0));
}

/// K341 (3): a lost row is reclaimed only on its recovery row's terms; handed as a plain buy (the row's own
/// guessed price) it is refused and nothing is written.
#[tokio::test]
async fn a_lost_row_without_the_terms_of_a_recovery_row_is_never_claimed() {
    let mut s = claimer().await;
    ready(&mut s);
    let (gold, state) = (s.player().gold, s.state());
    let row = lost_row(&s, 3_600);
    let mut answer = claim(&mut s, row);
    assert_eq!(
        answer.try_recv(),
        Ok(ClaimReply::Refused(ClaimRefusal::NotKept))
    );
    s.no_job();
    assert_eq!((s.player().gold, s.state()), (gold, state));

    // Vacuum guard: the same row on its terms is planned.
    let row = lost_row(&s, 3_600);
    let _answer = reclaim(&mut s, row, terms(false));
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-FEE));
}
