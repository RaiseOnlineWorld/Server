//! The daily sign-in through the instance (plan Phase 7 Task 27, K217): when the list is sent, what a claim
//! gives and writes, and every way a claim comes to nothing.

use std::time::Duration;

use jiff::SignedDuration;
use ro_content::sign_in::{SignInEventRow, SignInRewardRow, SignInRows};
use ro_content::{Content, SignInTable};
use ro_db::{AccountSignIn, CharacterRepo, HelperCharge, ItemRepo, SignInClaim};
use ro_game::daily::sign_in::SignIns;
use ro_game::game_day::{DAILY_RESET_MINUTE_UTC, game_day};
use ro_game::item::{Container, ItemTxnFailure, SlotRef};
use ro_protocol::enums::{ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::ItemId;

use crate::helper::MAGIC_PUPPET;
use crate::{POTION, SWORD, Services, content, held, inv, rows, serve_content, services};

const EVENT: i32 = 1;
/// `EGiveItemType::DailySignInReward`.
const REASON: i16 = 11;
const MINUTES: i32 = 43_200;
/// `SequentialFlag`: Locked, Obtaniable, Completed.
const LOCKED: u8 = 0;
const OPEN: u8 = 1;
const TAKEN: u8 = 2;

fn gift(index: i16, item: ItemId, count: i32, duration: i32) -> SignInRewardRow {
    SignInRewardRow {
        event: EVENT,
        index,
        item,
        count,
        duration,
        unused_expiry_minutes: Some(MINUTES),
    }
}

/// The content of the binary with a list of four gifts: a Magic Puppet of `Duration` 1, a sword of 60
/// weight, a stack of three and a puppet.
fn with_list() -> Content {
    let mut content = content(None, crate::FREE_MINUTES);
    let rows = SignInRows {
        events: vec![SignInEventRow {
            event: EVENT,
            name: "Test".to_owned(),
            event_hash: 0,
            starts_at_s: None,
            completes_at_s: None,
            is_enabled: true,
        }],
        rewards: vec![
            gift(0, MAGIC_PUPPET, 1, 1),
            gift(1, SWORD, 1, 5),
            gift(2, POTION, 3, 0),
            gift(3, MAGIC_PUPPET, 1, 1),
        ],
    };
    content.sign_ins = SignInTable::new(rows, &content.items).unwrap();
    assert!(content.sign_ins.running(0).is_some(), "vacuum guard");
    content
}

async fn ready() -> Services {
    serve_content(None, true, with_list).await
}

impl Services {
    fn today(&self) -> i32 {
        game_day(self.now(), DAILY_RESET_MINUTE_UTC).0
    }

    /// The character received `count` gifts, the last one `days` full days ago (K303 (2): the next one opens
    /// 24 hours after the last).
    fn received(&mut self, count: i16, days: i32) {
        let ago = SignedDuration::from_hours(24 * i64::from(days));
        let row = AccountSignIn {
            event: EVENT,
            claimed_count: count,
            last_claimed_day: self.today() - days,
            last_claimed_at: self.now().checked_sub(ago).unwrap(),
        };
        self.player_mut().sign_ins = SignIns::from_stored(&[row]);
    }

    fn ask(&mut self) {
        self.social_rpc(&social::ServerGetDailySignInRewardDataParams {});
    }

    /// The client claims the gift `index`; the engine does not send a 0.
    fn claim(&mut self, index: i32) {
        self.social_rpc(&social::ServerGetDailySignInRewardItemParams {
            reward_id: (index != 0).then_some(index),
        });
    }

    /// The lists sent since `mark`: the count and the flags.
    fn lists(&self, mark: usize) -> Vec<(i32, Vec<u8>)> {
        self.controller_calls::<social::ClientUpdateSequentialDetailsParams>(mark)
            .into_iter()
            .map(|p| {
                let info = p.sequential_reward_info.unwrap();
                let flags = info.reward_details.iter().map(|d| u8::from(d.status_flag));
                (info.daily_reward_index, flags.collect())
            })
            .collect()
    }

    /// The result codes sent since `mark`.
    fn codes(&self, mark: usize) -> Vec<u8> {
        self.codes_on(mark, self.h.pc_channel())
    }

    /// [`Self::codes`] on `channel`, also after the player is gone.
    fn codes_on(&self, mark: usize, channel: u32) -> Vec<u8> {
        self.controller_calls_on::<social::ClientGetDailySignInRewardItemResultParams>(
            mark, channel,
        )
        .into_iter()
        // The engine does not send a 0.
        .map(|p| p.result_code.map_or(0, u8::from))
        .collect()
    }

    /// `seconds` pass, a tick each.
    fn pass(&mut self, seconds: u32) {
        for _ in 0..seconds {
            self.h.clock.advance(Duration::from_secs(1));
            self.h.tick();
            self.h.ack();
        }
    }
}

// covers: rpc:SocialSystemComponent_C.Server_GetDailySignInRewardData
// covers: rpc:SocialSystemComponent_C.Client_UpdateSequentialDetails
#[tokio::test]
async fn fresh_entry_is_answered() {
    let mut s = ready().await;
    let mark = s.mark();
    s.ask();
    assert_eq!(s.lists(mark), [(0, vec![OPEN, LOCKED, LOCKED, LOCKED])]);
    assert!(s.codes(mark).is_empty());
    s.no_job();
}

#[tokio::test]
async fn menu_request_is_answered() {
    let mut s = ready().await;
    s.received(1, 0);
    s.ask();
    s.pass(1);
    let mark = s.mark();
    s.ask();
    assert_eq!(s.lists(mark), [(1, vec![TAKEN, LOCKED, LOCKED, LOCKED])]);
    // A flood is not answered call by call.
    let mark = s.mark();
    for _ in 0..20 {
        s.ask();
    }
    assert!(s.lists(mark).is_empty());
    s.pass(1);
    s.ask();
    assert_eq!(s.lists(mark).len(), 1);
}

#[tokio::test]
async fn a_request_in_time_is_not_answered_twice() {
    let mut s = ready().await;
    let mark = s.mark();
    s.pass(1);
    s.ask();
    s.pass(30);
    assert_eq!(s.lists(mark).len(), 1);
}

/// The client asks once per process: a character that enters again from the character list, or another
/// one, gets the list from the server.
#[tokio::test]
async fn second_character_gets_the_record_once() {
    let mut s = ready().await;
    let mark = s.mark();
    s.pass(4);
    assert!(s.lists(mark).is_empty(), "the client may still ask");
    s.pass(2);
    assert_eq!(s.lists(mark).len(), 1);
    s.pass(30);
    assert_eq!(s.lists(mark).len(), 1);
}

// covers: rpc:SocialSystemComponent_C.Server_GetDailySignInRewardItem
// covers: rpc:SocialSystemComponent_C.Client_GetDailySignInRewardItemResult
#[tokio::test]
async fn claim_is_followed_by_fresh_details() {
    let mut s = ready().await;
    s.ask();
    let (mark, at, today) = (s.mark(), s.now(), s.today());
    s.claim(0);
    assert!(s.items().is_empty(), "nothing before the commit");
    assert!(s.codes(mark).is_empty() && s.lists(mark).is_empty());
    let record = s.answer(Ok(()));
    assert_eq!(
        record.sign_in,
        Some(SignInClaim {
            event: EVENT,
            reward_index: 0,
            day: today
        })
    );
    assert_eq!(rows(&record), (vec![(MAGIC_PUPPET.0, 1, REASON)], vec![]));
    let [(_, item)] = s.items()[..] else {
        panic!("one item, got {:?}", s.items());
    };
    assert_eq!(
        (item.item, item.amount, item.duration),
        (MAGIC_PUPPET, 1, 1)
    );
    assert_eq!(item.flag, ItemFlag::ItemFlagNone);
    assert_eq!(
        item.expires_at,
        Some(at.checked_add(SignedDuration::from_hours(30 * 24)).unwrap())
    );
    assert_eq!(s.pawn_calls::<pawn::ClientReceiveLootParams>(mark).len(), 1);
    assert_eq!(s.codes(mark), [0]);
    assert_eq!(s.lists(mark), [(1, vec![TAKEN, LOCKED, LOCKED, LOCKED])]);
    let place = *s.player().sign_ins.of(EVENT).unwrap();
    assert_eq!((place.claimed_count, place.last_claimed_day), (1, today));
}

#[tokio::test]
async fn a_double_click_gives_one_gift() {
    let mut s = ready().await;
    let mark = s.mark();
    s.claim(0);
    s.claim(0);
    s.claim(0);
    assert_eq!(s.codes(mark), [110], "told once");
    // The commit still waits when the player clicks again.
    s.pass(1);
    s.claim(0);
    assert_eq!(s.codes(mark), [110, 104]);
    s.answer(Ok(()));
    s.no_item_job();
    assert_eq!(s.codes(mark), [110, 104, 0]);
    // The same gift, and the next one, on the same day.
    s.pass(1);
    s.claim(0);
    s.pass(1);
    s.claim(1);
    assert_eq!(s.codes(mark), [110, 104, 0, 106, 103]);
    s.no_item_job();
    assert_eq!(s.items().len(), 1);
}

#[tokio::test]
async fn the_next_gift_comes_a_day_later_however_many_were_missed() {
    for days in [1, 11] {
        let mut s = ready().await;
        s.received(2, days);
        s.claim(2);
        let record = s.answer(Ok(()));
        assert_eq!(record.sign_in.unwrap().reward_index, 2);
        let [(_, item)] = s.items()[..] else {
            panic!("one stack, got {:?}", s.items());
        };
        assert_eq!((item.item, item.amount), (POTION, 3));
        let mark = s.mark();
        s.pass(1);
        s.claim(3);
        assert_eq!(s.codes(mark), [103], "{days} days");
        s.no_item_job();
    }
}

#[tokio::test]
async fn refused_claim_sends_only_the_result() {
    let mut s = ready().await;
    s.ask();
    for wrong in [1, 3, 4, -1, i32::MAX] {
        s.pass(1);
        let (mark, before) = (s.mark(), s.violations("unexpected_message"));
        s.claim(wrong);
        assert_eq!(s.codes(mark), [102], "gift {wrong}");
        assert!(s.lists(mark).is_empty());
        assert_eq!(s.violations("unexpected_message"), before + 1.0);
    }
    s.pass(1);
    let mark = s.mark();
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    s.claim(0);
    assert_eq!(s.codes(mark), [104], "a dead player");
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserStanding;
    s.no_item_job();
    assert_eq!(s.player().sign_ins, SignIns::default());
}

/// No free slot, or too heavy: the gift and the day stay open, and nothing was written.
#[tokio::test]
async fn full_bag_gives_105_and_keeps_the_claim() {
    // Every slot filled; the first gift.
    let mut s = ready().await;
    let slots = (0..).map_while(|i| SlotRef::new(Container::Inventory, i));
    let full: Vec<_> = slots
        .zip(1..)
        .map(|(at, serial)| (at, held(serial, MAGIC_PUPPET, 1)))
        .collect();
    assert!(full.len() > 10, "vacuum guard");
    s.set_items(&full);
    s.player_mut().weight.maximum = i32::MAX;
    let mark = s.mark();
    s.claim(0);
    assert_eq!(s.codes(mark), [105]);
    // 60 of 100 carried; the sword of the second gift weighs 60.
    let mut heavy = ready().await;
    heavy.set_items(&[(inv(0), held(1, SWORD, 1))]);
    heavy.received(1, 1);
    let heavy_mark = heavy.mark();
    heavy.claim(1);
    assert_eq!(heavy.codes(heavy_mark), [105]);
    for (s, gift) in [(&mut s, 0), (&mut heavy, 1)] {
        s.no_item_job();
        // Room is made on the same day: the same click works.
        s.set_items(&[]);
        s.pass(1);
        s.claim(gift);
        let record = s.answer(Ok(()));
        assert_eq!(
            record.sign_in.map(|c| i32::from(c.reward_index)),
            Some(gift)
        );
        assert_eq!(s.items().len(), 1);
    }
}

#[tokio::test]
async fn a_claim_the_database_refuses_changes_nothing() {
    let mut s = ready().await;
    let mark = s.mark();
    s.claim(0);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.codes(mark), [109]);
    assert!(s.lists(mark).is_empty());
    assert!(s.items().is_empty());
    assert_eq!(s.player().sign_ins, SignIns::default());
    s.pass(1);
    s.claim(0);
    s.answer(Ok(()));
    assert_eq!(s.codes(mark), [109, 0]);
}

/// The answer of the commit is lost: the player is disconnected and enters again with what the database
/// holds, the gift with its place or neither.
#[tokio::test]
async fn an_unknown_outcome_gives_the_gift_once_or_not_at_all() {
    for committed in [true, false] {
        let mut s = ready().await;
        let mark = s.mark();
        let channel = s.h.pc_channel();
        s.claim(0);
        let record = s.answer(Err(ItemTxnFailure::OutcomeUnknown));
        assert!(s.h.instance.player(s.h.viewer).is_none(), "disconnected");
        assert!(s.codes_on(mark, channel).is_empty());
        let repo = std::sync::Arc::clone(&s.h.characters);
        if committed {
            repo.apply_txn(&record).await.unwrap();
        }
        let entry = repo.load_entry(s.h.character).await.unwrap().unwrap();
        let expected = usize::from(committed);
        assert_eq!(
            (entry.sign_ins.len(), entry.items.len()),
            (expected, expected)
        );
        // The click repeated after the next entry is written only where the first one was not.
        let mut again = record.clone();
        if let Some(ro_db::ItemOpRecord::Create { at, item }) = again.ops.first_mut() {
            at.slot_number += 1;
            item.serial += 1;
        }
        assert_eq!(repo.apply_txn(&again).await.is_ok(), !committed);
        let entry = repo.load_entry(s.h.character).await.unwrap().unwrap();
        assert_eq!((entry.sign_ins.len(), entry.items.len()), (1, 1));
    }
}

#[tokio::test]
async fn without_an_event_nothing_opens_and_a_claim_gives_101() {
    let mut s = services().await;
    let mark = s.mark();
    s.ask();
    s.pass(30);
    s.claim(0);
    assert!(s.lists(mark).is_empty());
    assert_eq!(s.codes(mark), [101]);
    s.no_item_job();
}

/// K217 (5): the captured `Duration` 1 is one piece; its use adds the 7 hours of the item row.
#[tokio::test]
async fn gifted_magic_puppet_adds_seven_hours() {
    let mut s = ready().await;
    s.claim(0);
    s.answer(Ok(()));
    let at = s.items()[0].0;
    s.rest();
    s.controller_rpc(&pc::ServerPlayerHelperUpdateParams {
        itemslot: Some(u8::try_from(at.index()).unwrap()),
    });
    let record = s.answer(Ok(()));
    assert_eq!(
        record.helper,
        Some(HelperCharge {
            magic_puppet_s: 7 * 3600,
            power_up_s: 0
        })
    );
    assert_eq!(s.player().helper.magic_puppet.left_s(), 7 * 3600);
    assert!(s.items().is_empty());
}
