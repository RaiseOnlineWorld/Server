//! The bingo card through the instance (Phase 7 Task 29, K309 (1)): the window's card, a chip and the row it
//! completes, a draw ticket, and every way a step comes to nothing.

use std::sync::Arc;

use ro_content::Content;
use ro_content::bingo::{BingoEventRow, BingoRewardRow, BingoRows, BingoTable};
use ro_content::event::definition::EventModuleKind;
use ro_db::{BingoWrite, EventRunId};
use ro_game::daily::bingo::{BingoCard, BingoCards, card_of, next_cell};
use ro_game::event::message::{EventInput, StatusLine};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::BingoEventTicketGenerateResultInfo;
use ro_util::{EventId, Gold, ItemId};

use ro_protocol::udp;

use crate::ue_client::call;
use crate::{POTION, Services, content, held, inv, rows, serve_content};

const EVENT: i32 = 1;
const NEW_YEAR: EventId = EventId(-24);
/// The chip of the 2027 card and an old year's chip (`Kind` 225; `docs/phase-9/re-p9-bingo-coupon-register.md` Q3).
pub const CHIP: ItemId = ItemId(800_655_000);
pub const OLD_CHIP: ItemId = ItemId(800_654_000);
/// `Kind` of the chips (B7).
pub const CHIP_KIND: i32 = 225;
const PRICE: i64 = 1_000;
/// `EGiveItemType::BingoReward`, `EItemDeleteOperationType::DeleteOperationUserSelf`,
/// `EGoldLossType::BingoDrawTicketCost`.
const GIVEN: i16 = 13;
const USED: i16 = 1;
const TICKET: i16 = 25;

/// The content with a bingo that runs while the New Year runs; every row gives a potion.
fn with_bingo() -> Content {
    let mut content = content(None, crate::FREE_MINUTES);
    assert_eq!(
        content.items.get(CHIP).map(|chip| chip.item.kind),
        Some(CHIP_KIND),
        "vacuum guard"
    );
    let rows = BingoRows {
        events: vec![BingoEventRow {
            id: EVENT,
            event: Some(NEW_YEAR),
            starts_at_s: None,
            ends_at_s: None,
            number_max: 90,
            draw_ticket_price: PRICE,
            chip: CHIP,
            background: [1.0, 0.5, 0.25],
            is_enabled: true,
        }],
        rewards: (1..=3)
            .map(|row| BingoRewardRow {
                event: EVENT,
                row,
                line: 1,
                item: POTION,
                count: 1,
                duration: 10,
                flag: 10,
                drop_rate: 10_000,
            })
            .collect(),
    };
    content.bingo = BingoTable::new(rows, &content.items).unwrap();
    content
}

impl Services {
    /// The New Year runs (`true`) or nothing does.
    fn new_year(&mut self, runs: bool) {
        let lines: Vec<StatusLine> = runs
            .then(|| StatusLine {
                event: NEW_YEAR,
                name: "New Year".to_owned(),
                zone: None,
                ends: None,
                module: EventModuleKind::Seasonal,
                run: EventRunId(7),
                is_listed: false,
            })
            .into_iter()
            .collect();
        self.h
            .input(InstanceInput::Event(EventInput::Status(Arc::new(lines))));
        self.h.tick();
    }

    /// The cards sent since `mark`.
    fn cards(&self, mark: usize) -> Vec<BingoEventTicketGenerateResultInfo> {
        self.controller_calls::<social::ClientGetBingoTicketDataParams>(mark)
            .into_iter()
            .filter_map(|p| p.bingo_result_info)
            .collect()
    }

    fn chip(&mut self, slot: i32) {
        self.controller_rpc(&pc::ServerRegisterBingoNumberCouponParams {
            item_id: Some(CHIP.0),
            itemslot: (slot != 0).then_some(slot),
        });
    }
}

async fn ready() -> Services {
    let mut s = serve_content(None, true, with_bingo).await;
    s.new_year(true);
    s
}

/// The marked numbers of a card, row by row.
fn marked(card: &BingoEventTicketGenerateResultInfo) -> Vec<usize> {
    [&card.row1, &card.row2, &card.row3]
        .iter()
        .map(|row| {
            row.numbers
                .iter()
                .filter(|cell| cell.register_time != 0)
                .count()
        })
        .collect()
}

// covers: rpc:MMOPlayerController_C.Server_GetBingoTicketInformation
// covers: rpc:SocialSystemComponent_C.Client_GetBingoTicketData
#[tokio::test]
async fn the_window_shows_the_card_of_the_account_and_season() {
    let mut s = ready().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerGetBingoTicketInformationParams {});
    let [card] = &s.cards(mark)[..] else {
        panic!("one card, got {:?}", s.cards(mark));
    };
    assert!(card.status);
    assert_eq!(card.ret_code, 0);
    let expected = BingoCard::of(s.player().account, EVENT);
    for (row, numbers) in [&card.row1, &card.row2, &card.row3]
        .iter()
        .zip(&expected.rows)
    {
        let shown: Vec<i32> = row.numbers.iter().map(|cell| cell.number).collect();
        let drawn: Vec<i32> = numbers.iter().map(|n| i32::from(*n)).collect();
        assert_eq!(shown, drawn);
    }
    assert_eq!(marked(card), [0, 0, 0]);
    assert_eq!(
        (
            card.ticket_bg_color.r,
            card.ticket_bg_color.g,
            card.ticket_bg_color.b
        ),
        (1.0, 0.5, 0.25)
    );
    assert_eq!(card.rewards.len(), 3);
    assert_eq!(card.draw_ticket, 0);
    // Nothing is stored for a look.
    s.no_job();
}

/// The bingo button asks three times at once (dev server, 2026-12-24): the session hands the instance one request and
/// one card comes back.
#[tokio::test]
async fn the_window_asked_three_times_at_once_is_answered_once() {
    let mut s = ready().await;
    let mark = s.mark();
    let ask = || {
        call(
            &pc::ServerGetBingoTicketInformationParams {},
            &udp::MMO_PLAYER_CONTROLLER_C,
        )
    };
    let channel = s.h.pc_channel();
    let bunch =
        s.h.client
            .actor_calls(channel, true, &[ask(), ask(), ask()]);
    s.h.send(&[bunch]);
    assert_eq!(s.cards(mark).len(), 1);
}

/// B6: without the New Year the window gets the default answer.
#[tokio::test]
async fn without_the_season_the_window_is_closed() {
    let mut s = ready().await;
    s.new_year(false);
    let mark = s.mark();
    s.controller_rpc(&pc::ServerGetBingoTicketInformationParams {});
    let [card] = &s.cards(mark)[..] else {
        panic!("one answer");
    };
    assert!(!card.status);
    assert_eq!(card.ret_code, 100);
}

/// The first chip stores the card and marks its first number (`guessed`); the chip is used up.
// covers: rpc:MMOPlayerController_C.Server_RegisterBingoNumberCoupon
#[tokio::test]
async fn a_chip_marks_the_first_open_number_and_stores_the_card() {
    let mut s = ready().await;
    s.set_items(&[(inv(4), held(1, CHIP, 3))]);
    let mark = s.mark();
    s.chip(4);
    assert!(s.cards(mark).is_empty(), "nothing before the commit");
    let record = s.answer(Ok(()));
    let account = s.player().account;
    let first = next_cell(&BingoCard::of(account, EVENT).stored(EVENT)).unwrap();
    let Some(BingoWrite::Mark {
        event,
        new_card: Some(new_card),
        row,
        column,
        rewarded_row: None,
        ..
    }) = &record.bingo
    else {
        panic!("a first mark, got {:?}", record.bingo);
    };
    assert_eq!((*event, *row, *column), (EVENT, first.row, first.column));
    assert_eq!(new_card.cells.len(), 15);
    assert_eq!(rows(&record), (vec![(CHIP.0, -1, USED)], vec![]));
    assert_eq!(s.item(inv(4)).unwrap().amount, 2);
    let [card] = &s.cards(mark)[..] else {
        panic!("one card");
    };
    assert_eq!(card.ret_code, 3);
    assert_eq!(marked(card), [1, 0, 0]);
    assert!(s.player().bingo.of(EVENT).is_some());
}

/// The fifth chip completes row 1: its reward comes in the same transaction and the code names the row (B4).
#[tokio::test]
async fn the_chip_that_completes_a_row_gives_its_reward() {
    let mut s = ready().await;
    s.set_items(&[(inv(4), held(1, CHIP, 10))]);
    for _ in 0..4 {
        s.chip(4);
        s.answer(Ok(()));
    }
    let mark = s.mark();
    s.chip(4);
    let record = s.answer(Ok(()));
    assert!(matches!(
        record.bingo,
        Some(BingoWrite::Mark {
            new_card: None,
            rewarded_row: Some(1),
            ..
        })
    ));
    let mut items = rows(&record).0;
    items.sort_unstable();
    let mut expected = [(CHIP.0, -1, USED), (POTION.0, 1, GIVEN)];
    expected.sort_unstable();
    assert_eq!(items, expected);
    let [card] = &s.cards(mark)[..] else {
        panic!("one card");
    };
    assert_eq!(card.ret_code, 11);
    assert_eq!(marked(card), [5, 0, 0]);
    assert_ne!(card.row1.reward_time, 0);
}

/// A chip of another slot, an item that is no chip, an old year's chip (Q3: only the card's own chip registers),
/// or a refused commit change nothing.
#[tokio::test]
async fn a_wrong_or_refused_chip_changes_nothing() {
    let mut s = ready().await;
    s.set_items(&[
        (inv(4), held(1, CHIP, 1)),
        (inv(5), held(2, POTION, 1)),
        (inv(6), held(3, OLD_CHIP, 1)),
    ]);
    let mark = s.mark();
    s.chip(5);
    for (item, slot) in [(POTION, 5), (OLD_CHIP, 6)] {
        s.controller_rpc(&pc::ServerRegisterBingoNumberCouponParams {
            item_id: Some(item.0),
            itemslot: Some(slot),
        });
    }
    s.no_job();
    assert_eq!(
        s.cards(mark)
            .iter()
            .map(|c| (c.ret_code, c.status))
            .collect::<Vec<_>>(),
        [(4, false), (4, false), (4, false)],
        "a refusal is not a success (P9-128)"
    );
    let mark = s.mark();
    s.chip(4);
    s.answer(Err(ItemTxnFailure::Stale));
    assert_eq!(
        s.cards(mark).iter().map(|c| c.ret_code).collect::<Vec<_>>(),
        [4]
    );
    assert_eq!(s.player().bingo, BingoCards::default());
    assert_eq!(s.item(inv(4)).unwrap().amount, 1);
}

/// A draw ticket needs a completed row, one per row (`guessed`), and costs the event's price.
// covers: rpc:MMOPlayerController_C.Server_BuyDrawTicketAfterBingo
#[tokio::test]
async fn a_draw_ticket_follows_a_completed_row() {
    let mut s = ready().await;
    let buy = |s: &mut Services| s.controller_rpc(&pc::ServerBuyDrawTicketAfterBingoParams {});
    let mark = s.mark();
    buy(&mut s);
    s.no_job();
    assert_eq!(s.cards(mark)[0].ret_code, 14, "no card yet");
    s.set_items(&[(inv(4), held(1, CHIP, 5))]);
    for _ in 0..5 {
        s.chip(4);
        s.answer(Ok(()));
    }
    // After `set_items`, which fills the purse.
    s.player_mut().gold = Gold(PRICE * 3);
    let mark = s.mark();
    buy(&mut s);
    let record = s.answer(Ok(()));
    assert_eq!(
        record.bingo,
        Some(BingoWrite::BuyDrawTicket { event: EVENT })
    );
    assert_eq!(rows(&record).1, [(-PRICE, TICKET)]);
    assert_eq!(s.player().gold, Gold(PRICE * 2));
    let card = &s.cards(mark)[0];
    assert_eq!(
        (card.ret_code, card.draw_ticket, card.status),
        (16, 1, true)
    );
    let mark = s.mark();
    buy(&mut s);
    s.no_job();
    let card = &s.cards(mark)[0];
    assert_eq!((card.ret_code, card.status), (18, false));
}

/// A card with a row completed but no gold: the purchase fails and nothing is written.
#[tokio::test]
async fn a_draw_ticket_without_the_gold_fails() {
    let mut s = ready().await;
    s.set_items(&[(inv(4), held(1, CHIP, 5))]);
    for _ in 0..5 {
        s.chip(4);
        s.answer(Ok(()));
    }
    s.player_mut().gold = Gold(PRICE - 1);
    let mark = s.mark();
    s.controller_rpc(&pc::ServerBuyDrawTicketAfterBingoParams {});
    s.no_job();
    let card = &s.cards(mark)[0];
    assert_eq!((card.ret_code, card.status), (15, false));
    let card = card_of(&s.player().bingo, s.player().account, EVENT);
    assert_eq!((card.completed_rows(), card.draw_tickets), (1, 0));
}
