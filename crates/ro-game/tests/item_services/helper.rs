//! The player helper through the instance (plan Phase 4 Task 33, K211): the start and its refusals, the
//! time it spends, the items that add time, and what the other players see.

use std::time::Duration;

use ro_content::Item;
use ro_db::{AccountPremium, CharacterRepo, CharacterSnapshot, HelperCharge, ItemRepo};
use ro_game::helper::{HelperRpc, HelperTime};
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_game::persist::PersistJob;
use ro_game::premium::Premiums;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{FmmoPlayerHelperStartMode as Mode, PlayerResHpType};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::PlayerHelperStartResult;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::ItemId;

use crate::remote::VIEWER;
use crate::ue_client::{self, call};
use crate::{FREE_MINUTES, POTION, Services, held, inv, item, rows, serve, services};

pub const MAGIC_PUPPET: ItemId = ItemId(810_413_000);
pub const POWER_UP: ItemId = ItemId(810_411_000);
/// `DeleteOperationROCO`.
const REMOVAL: i16 = 6;
const NO_PREMIUM: &str = "ROWA is unavailable for non-Premium and Elite Premium users.";
const FARM: i16 = 3;
const ELITE: i16 = 1;
const DAY_MS: i64 = 86_400_000;

/// The two items as the client build has them: 7 and 3 hours.
pub fn helper_items() -> [Item; 2] {
    let row = |id, duration| Item {
        duration,
        ..item(id, 255, 0, 1, 0)
    };
    [row(MAGIC_PUPPET, 7), row(POWER_UP, 3)]
}

pub fn premium(s: &Services, kind: i16) -> Premiums {
    let row = AccountPremium {
        premium_type: kind,
        active_server: 0,
        expires_at: s
            .now()
            .checked_add(jiff::SignedDuration::from_hours(100))
            .unwrap(),
        is_active: true,
    };
    Premiums::from_stored(&[row], s.now().as_second())
}

/// A player with a Farm premium.
async fn ready() -> Services {
    let mut s = services().await;
    let own = premium(&s, FARM);
    s.player_mut().premiums = own;
    s
}

impl Services {
    /// The client calls `rpc` on its controller's `CharacterHelperComponent`, named by its path, or by
    /// the NetGUID the server gave it.
    fn helper_rpc<R: Rpc>(&mut self, rpc: &R, guid: Option<u64>) {
        self.helper_rpcs(std::slice::from_ref(rpc), guid);
    }

    /// The calls of [`Services::helper_rpc`] in one bunch.
    fn helper_rpcs<R: Rpc>(&mut self, rpcs: &[R], guid: Option<u64>) {
        let controller = self.h.session().actor_ids().unwrap().controller;
        let by_path = ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new("CharacterHelperComponent"),
                    network_checksum: udp::CHARACTER_HELPER_COMPONENT_C.checksum,
                }),
            })),
        };
        let target = ContentObject::ClientSubObject(guid.map_or(by_path, ObjectRef::new));
        let channel = self.h.pc_channel();
        let calls: Vec<_> = rpcs
            .iter()
            .map(|rpc| call(rpc, &udp::CHARACTER_HELPER_COMPONENT_C))
            .collect();
        let bunch = self.h.client.object_calls(channel, &target, &calls);
        self.h.send(&[bunch]);
    }

    fn start(&mut self, on: bool) {
        self.helper_rpc(
            &component::StartHelperServerParams { new_is_start: on },
            None,
        );
    }

    /// The `ClinetGetStatus` calls since `mark`: the component's NetGUID and the parameters.
    fn statuses(&self, mark: usize) -> Vec<(u64, component::ClinetGetStatusParams)> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::component_calls(d, &udp::CHARACTER_HELPER_COMPONENT_C))
            .collect()
    }

    /// The s2c 0x83 records since the last look.
    async fn results(&mut self) -> Vec<PlayerHelperStartResult> {
        self.h
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|m| match m {
                TcpMessage::PlayerHelperStartResult(r) => Some(r),
                _ => None,
            })
            .collect()
    }

    fn flags(&self, mark: usize) -> Vec<bool> {
        self.pawn_calls::<pawn::ChangePlayerHelperParams>(mark)
            .into_iter()
            .map(|p| p.is_start_helper)
            .collect()
    }

    fn run_for(&mut self, seconds: u64) {
        self.run_ms(seconds * 1000);
    }

    fn run_ms(&mut self, ms: u64) {
        self.h.clock.advance(Duration::from_millis(ms));
        self.h.tick();
        self.h.ack();
    }
}

fn text(r: &PlayerHelperStartResult) -> (bool, Mode, String) {
    let text = r.error_message.to_ascii().unwrap().to_owned();
    (r.new_is_start, r.mode, text)
}

// covers: rpc:CharacterHelperComponent_C.ServerGetStatus rpc:CharacterHelperComponent_C.ClinetGetStatus
#[tokio::test]
async fn the_status_is_answered_on_the_component_by_path_and_by_net_guid() {
    let mut s = services().await;
    let mark = s.mark();
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    let first = s.statuses(mark);
    assert_eq!(first.len(), 1);
    let (guid, status) = &first[0];
    assert_eq!(*status, HelperTime::default().status(None), "never used");
    let mark = s.mark();
    s.helper_rpc(
        &component::ServerGetStatusParams { is_show: true },
        Some(*guid),
    );
    assert_eq!(s.statuses(mark), first);
    assert_eq!(s.violations("malformed_packet"), 0.0);
}

// covers: rpc:CharacterHelperComponent_C.StartHelperServer tcp:0x83:player_helper_start_result
// covers: rpc:ModularPlayerCharacter_C.ChangePlayerHelper
#[tokio::test]
async fn a_start_runs_on_the_free_time_and_a_stop_ends_it() {
    let mut s = ready().await;
    let mark = s.mark();
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (true, Mode::FreeMode, String::new()));
    assert_eq!(r[0].helper_free_current_minutes, 120);
    assert!(s.h.instance.helper_runs(s.h.viewer));
    assert_eq!(s.flags(mark), [true]);
    assert!(
        s.player().display.is_player_helper,
        "later observers see it"
    );
    // A second start is answered and changes nothing.
    s.run_for(1);
    s.start(true);
    assert!(text(&s.results().await[0]).0);
    assert_eq!(s.flags(mark), [true]);
    s.run_for(1);
    let mark = s.mark();
    s.start(false);
    assert_eq!(
        text(&s.results().await[0]),
        (false, Mode::StopMode, String::new())
    );
    assert_eq!(s.flags(mark), [false]);
    assert!(!s.player().display.is_player_helper);
}

#[tokio::test]
async fn every_refusal_is_told_in_the_order_of_the_checks() {
    // No rule row, and the configuration does not open every channel.
    let mut s = serve(None, false, None, FREE_MINUTES).await;
    s.start(true);
    let none = s.results().await;
    assert_eq!(text(&none[0]), (false, Mode::StopMode, NO_PREMIUM.into()));
    let elite = premium(&s, ELITE);
    s.player_mut().premiums = elite;
    s.start(true);
    assert_eq!(text(&s.results().await[0]).2, NO_PREMIUM);
    let farm = premium(&s, FARM);
    s.player_mut().premiums = farm;
    s.start(true);
    assert_eq!(text(&s.results().await[0]).2, "Auto Attack Disabled");
    // The same player with its time used up: the channel is judged first.
    s.player_mut().helper.spend(u32::MAX);
    s.start(true);
    assert_eq!(text(&s.results().await[0]).2, "Auto Attack Disabled");
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    assert!(s.flags(0).is_empty(), "nobody was told of a start");
    let mut s = ready().await;
    s.start(true);
    s.run_for(1);
    s.start(false);
    s.results().await;
    s.run_for(1);
    s.player_mut().helper.spend(u32::MAX);
    s.start(true);
    assert_eq!(text(&s.results().await[0]).2, "Auto Attack Wait Minutes");
}

#[tokio::test]
async fn the_channels_rule_decides_without_the_switch() {
    for (rule, runs) in [(true, true), (false, false)] {
        let row = ro_content::ChannelRule {
            is_row_enable: rule,
            ..ro_content::ChannelRule::default()
        };
        let mut s = serve(None, false, Some(row), FREE_MINUTES).await;
        let own = premium(&s, FARM);
        s.player_mut().premiums = own;
        s.start(true);
        assert_eq!(text(&s.results().await[0]).0, runs, "rule {rule}");
    }
}

#[tokio::test]
async fn a_running_helper_spends_its_time_tells_the_minutes_and_stops_without_any() {
    let mut s = ready().await;
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    s.start(true);
    s.results().await;
    let mark = s.mark();
    s.run_for(30);
    assert_eq!(s.player().helper.used_today_s, 30);
    assert!(s.statuses(mark).is_empty(), "still 120 minutes");
    s.run_for(30);
    let told = s.statuses(mark);
    assert_eq!(told.len(), 1);
    let detay = told[0].1.detay.as_ref().unwrap();
    // `FreeMode` is 0, and the engine does not send a zero parameter.
    assert_eq!(told[0].1.mode, None);
    assert_eq!(
        (
            detay.helper_free_current_minutes,
            detay.helper_total_daily_minutes
        ),
        (119, 60)
    );
    // Two seconds before its end nothing stops it.
    let left = s.player().helper.free_left_s;
    s.player_mut().helper.spend(left - 2);
    s.run_for(1);
    assert!(s.h.instance.helper_runs(s.h.viewer));
    let mark = s.mark();
    s.run_for(1);
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    let r = s.results().await;
    assert_eq!(text(&r[0]).2, "Auto Attack Wait Minutes");
    assert_eq!(s.flags(mark), [false]);
    assert_eq!(minutes_left(&s, mark), [0], "the HUD reads 0m left");
    s.run_for(60);
    assert_eq!(
        s.player().helper.used_today_s,
        7_200,
        "a stopped helper spends nothing"
    );
}

#[tokio::test]
async fn a_premium_that_ends_stops_the_helper() {
    let mut s = ready().await;
    s.start(true);
    s.results().await;
    s.player_mut().premiums = Premiums::default();
    s.run_for(1);
    assert_eq!(
        text(&s.results().await[0]),
        (false, Mode::StopMode, NO_PREMIUM.into())
    );
}

#[tokio::test]
async fn another_player_sees_the_helper_start_and_stop() {
    let mut s = ready().await;
    let (other, ids) = s.h.subject(VIEWER + glam::Vec3::X * 200.0);
    s.h.update();
    let own = premium(&s, FARM);
    s.h.instance.player_mut(other).unwrap().premiums = own;
    let channel = s.h.channel_of(ids.pawn);
    let mark = s.mark();
    s.h.instance.helper_request(other, HelperRpc::Start(true));
    s.h.tick();
    let seen = |s: &Services, from| {
        s.h.calls_since::<pawn::ChangePlayerHelperParams>(from, channel)
            .into_iter()
            .map(|p| p.is_start_helper)
            .collect::<Vec<_>>()
    };
    assert_eq!(seen(&s, mark), [true]);
    let mark = s.mark();
    s.run_for(1);
    s.h.instance.helper_request(other, HelperRpc::Start(false));
    s.h.tick();
    assert_eq!(seen(&s, mark), [false]);
    assert!(s.flags(0).is_empty(), "the viewer's own pawn is not named");
}

// covers: rpc:CharacterHelperComponent_C.SetParytTargetServer
#[tokio::test]
async fn a_target_without_a_party_goes_to_nobody() {
    let mut s = ready().await;
    s.start(true);
    s.h.tcp.drain().await;
    s.helper_rpc(
        &component::SetParytTargetServerParams {
            rowtaget: Some(ObjectRef::new(12)),
        },
        None,
    );
    let sent = s.h.tcp.drain().await;
    assert!(
        !sent
            .iter()
            .any(|m| matches!(m, TcpMessage::CharacterHelperSetTarget(_)))
    );
    assert_eq!(s.violations("malformed_packet"), 0.0);
    assert!(s.h.instance.helper_runs(s.h.viewer));
}

fn use_slot(slot: u8) -> pc::ServerPlayerHelperUpdateParams {
    pc::ServerPlayerHelperUpdateParams {
        itemslot: Some(slot),
    }
}

fn puppet(serial: i64) -> ItemInstance {
    ItemInstance::plain(ro_util::ItemSerial(serial), MAGIC_PUPPET, 1, 7)
}

// covers: rpc:MMOPlayerController_C.ServerPlayerHelperUpdate
#[tokio::test]
async fn an_item_adds_its_hours_in_the_transaction_that_uses_it_up() {
    let mut s = services().await;
    let power = ItemInstance::plain(ro_util::ItemSerial(2), POWER_UP, 1, 3);
    s.set_items(&[(inv(3), puppet(1)), (inv(4), power)]);
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    let mark = s.mark();
    s.controller_rpc(&use_slot(3));
    assert_eq!(
        s.player().helper.total_minutes(),
        0,
        "not before the commit"
    );
    let record = s.answer(Ok(()));
    assert_eq!(
        record.helper,
        Some(HelperCharge {
            magic_puppet_s: 7 * 3600,
            power_up_s: 0
        })
    );
    assert_eq!(rows(&record), (vec![(MAGIC_PUPPET.0, -1, REMOVAL)], vec![]));
    let told = s.statuses(mark);
    let detay = told.last().unwrap().1.detay.as_ref().unwrap();
    assert_eq!(
        (
            detay.helper_total_minutes,
            detay.helper_premium_current_minutes
        ),
        (420, 420),
        "7 hours"
    );
    // The official server tells the use with no text (recording of 2026-12-22).
    assert!(s.lines().await.is_empty());
    s.rest();
    s.controller_rpc(&use_slot(4));
    s.answer(Ok(()));
    assert_eq!(s.player().helper.power_up.left_s(), 3 * 3600);
    assert!(s.items().is_empty());
}

#[tokio::test]
async fn another_item_an_empty_slot_and_a_dead_player_add_nothing() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, POTION, 3)), (inv(1), puppet(2))]);
    for slot in [0, 9, 255] {
        s.controller_rpc(&use_slot(slot));
        s.no_item_job();
        assert!(matches!(&s.lines().await[..], [(_, false)]), "slot {slot}");
        // An empty slot can be a second click; the client offers neither another item nor slot 255.
        let impossible = if slot == 255 { 2.0 } else { 1.0 };
        assert_eq!(
            s.violations("unexpected_message"),
            impossible,
            "slot {slot}"
        );
    }
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    s.controller_rpc(&use_slot(1));
    s.no_item_job();
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserStanding;
    // Vacuum guard: the same slot works. Its refusal by the database changes nothing.
    s.controller_rpc(&use_slot(1));
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.player().helper.total_minutes(), 0);
    assert_eq!(s.items().len(), 2);
}

/// The commit answer of an item use is lost, so the player is disconnected and its final save is built
/// from a memory that never took the time. Where the transaction committed, the item is gone and its time
/// is there exactly once; where it did not, neither happened. A second save changes neither.
#[tokio::test]
async fn an_unknown_outcome_and_the_final_save_neither_lose_nor_double_the_time() {
    for committed in [true, false] {
        let mut s = ready().await;
        s.set_items(&[(inv(0), puppet(1))]);
        s.start(true);
        s.run_for(90);
        s.controller_rpc(&use_slot(0));
        let job = s.next_item_job();
        let charge = job.record.helper.unwrap();
        job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
        s.h.tick();
        let final_save: CharacterSnapshot = s.final_save();
        let spent = final_save.helper.expect("the helper ran");
        assert_eq!(
            spent.used_today_s, 90,
            "vacuum guard: the save writes the helper"
        );
        let repo = std::sync::Arc::clone(&s.h.characters);
        let id = s.h.character;
        // A save built before the use, then the transaction, then the final save, then a repeat of it.
        repo.save_snapshot(&final_save).await.unwrap();
        if committed {
            let record = ro_db::ItemTxnRecord {
                service: None,
                helper: Some(charge),
                character: id,
                carried: Vec::new(),
                ops: Vec::new(),
                gold: None,
                bank_gold: None,
                seal_password: None,
                awake: None,
                animal: None,
                log: Vec::new(),
                counterpart: None,
                shop_order: None,
                sign_in: None,
                bingo: None,
                reward: None,
                occurred_at: s.now(),
                skill_unlock: None,
                quest: None,
            };
            repo.apply_txn(&record).await.unwrap();
        }
        for _ in 0..2 {
            repo.save_snapshot(&final_save).await.unwrap();
            let stored = repo.load_entry(id).await.unwrap().unwrap().helper;
            let expected = if committed { 7 * 3600 } else { 0 };
            assert_eq!(
                stored.magic_puppet_bought_s, expected,
                "committed: {committed}"
            );
            assert_eq!(stored.spent, spent, "committed: {committed}");
        }
    }
}

impl Services {
    fn final_save(&mut self) -> CharacterSnapshot {
        std::iter::from_fn(|| self.jobs.try_recv().ok())
            .find_map(|job| match job {
                PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
                _ => None,
            })
            .expect("the disconnect's final save")
    }
}

/// Starts and stops in turn, the first a start or a stop.
fn alternating(first: bool, n: usize) -> Vec<component::StartHelperServerParams> {
    (0..n)
        .map(|i| component::StartHelperServerParams {
            new_is_start: (i % 2 == 0) == first,
        })
        .collect()
}

#[tokio::test]
async fn a_flood_of_starts_and_stops_is_one_start_and_one_stop() {
    let mut s = ready().await;
    let mark = s.mark();
    s.helper_rpcs(&alternating(true, 100), None);
    let r = s.results().await;
    assert_eq!(
        r.len(),
        1,
        "one answer in the tick, with the state at its end"
    );
    assert_eq!(text(&r[0]), (false, Mode::StopMode, String::new()));
    assert!(s.flags(mark).is_empty(), "as before the tick");
    assert_eq!(s.violations("flood_rate"), 98.0);
    // In a later tick, still too soon after the last start.
    s.run_ms(100);
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (false, Mode::StopMode, String::new()));
    assert_eq!(s.violations("flood_rate"), 99.0);
    // Vacuum guard: the same start works after the interval.
    s.run_for(1);
    s.start(true);
    assert_eq!(s.flags(mark), [true]);
    assert_eq!(s.violations("flood_rate"), 99.0);
}

#[tokio::test]
async fn a_flood_reaches_an_observer_as_one_record() {
    let mut s = ready().await;
    let (other, ids) = s.h.subject(VIEWER + glam::Vec3::X * 200.0);
    s.h.update();
    let own = premium(&s, FARM);
    s.h.instance.player_mut(other).unwrap().premiums = own;
    let channel = s.h.channel_of(ids.pawn);
    let mark = s.mark();
    let seen = |s: &Services| {
        s.h.calls_since::<pawn::ChangePlayerHelperParams>(mark, channel)
            .into_iter()
            .map(|p| p.is_start_helper)
            .collect::<Vec<_>>()
    };
    s.h.instance.helper_request(other, HelperRpc::Start(true));
    s.h.tick();
    assert_eq!(seen(&s), [true]);
    // Stops and starts while it runs: the first stop counts.
    s.run_for(1);
    for request in alternating(false, 101) {
        s.h.instance
            .helper_request(other, HelperRpc::Start(request.new_is_start));
    }
    s.h.tick();
    // The first stop, a start after the interval, and the last stop: one record, the state at the end.
    assert_eq!(seen(&s), [true, false]);
    assert!(!s.h.instance.helper_runs(other));
}

/// A stop is never refused and never counted, however soon it comes.
#[tokio::test]
async fn an_honest_stop_always_works() {
    let mut s = ready().await;
    // A start and its stop arrive in one tick.
    let mark = s.mark();
    s.helper_rpcs(&alternating(true, 2), None);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (false, Mode::StopMode, String::new()));
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    // A double click on start, then a stop, all within the interval.
    s.run_for(1);
    s.start(true);
    s.run_ms(100);
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 2);
    assert!(
        r.iter()
            .all(|r| text(r) == (true, Mode::FreeMode, String::new()))
    );
    s.run_ms(100);
    s.start(false);
    s.run_ms(100);
    s.start(false);
    let r = s.results().await;
    assert_eq!(r.len(), 2);
    assert!(r.iter().all(|r| !text(r).0));
    assert_eq!(s.flags(mark), [true, false]);
    assert_eq!(s.violations("flood_rate"), 0.0);
}

/// The server's own stop does not hold the next start back, so the player reads why it is refused.
#[tokio::test]
async fn a_start_after_a_forced_stop_reads_its_reason() {
    let mut s = ready().await;
    s.start(true);
    s.run_for(1);
    s.player_mut().premiums = Premiums::default();
    s.run_for(1);
    s.results().await;
    s.start(true);
    assert_eq!(text(&s.results().await[0]).2, NO_PREMIUM);
    assert_eq!(s.violations("flood_rate"), 0.0);
}

#[tokio::test]
async fn a_flood_of_refused_item_uses_gets_one_line_a_tick() {
    let mut s = services().await;
    let channel = s.h.pc_channel();
    let flood = |s: &mut Services, slot: u8| {
        let calls = vec![call(&use_slot(slot), &udp::MMO_PLAYER_CONTROLLER_C); 100];
        let bunch = s.h.client.actor_calls(channel, true, &calls);
        s.h.send(&[bunch]);
    };
    flood(&mut s, 255);
    assert_eq!(s.lines().await.len(), 1);
    assert_eq!(s.violations("unexpected_message"), 100.0, "all are counted");
    assert_eq!(s.violations("flood_rate"), 0.0);
    // An empty slot is no violation, but a flood of it is.
    flood(&mut s, 3);
    assert_eq!(s.lines().await.len(), 1);
    assert_eq!(s.violations("unexpected_message"), 100.0);
    assert_eq!(s.violations("flood_rate"), 99.0);
    s.no_item_job();
}

#[tokio::test]
async fn a_flood_of_status_requests_gets_one_answer_a_tick() {
    let mut s = ready().await;
    let mark = s.mark();
    let asks = vec![component::ServerGetStatusParams { is_show: true }; 50];
    s.helper_rpcs(&asks, None);
    assert_eq!(s.statuses(mark).len(), 1);
    assert_eq!(s.violations("flood_rate"), 49.0);
    let mark = s.mark();
    s.helper_rpc(&asks[0], None);
    assert_eq!(s.statuses(mark).len(), 1, "the next tick answers again");
    assert_eq!(s.violations("flood_rate"), 49.0);
}

/// The player's period is a day old and its free time used up.
fn yesterday(s: &mut Services) {
    let time = &mut s.player_mut().helper;
    time.period_start_ms = time.period_start_ms.map(|start| start - DAY_MS);
    time.free_left_s = 0;
    time.used_today_s = 7_200;
}

fn free_and_used(s: &Services, mark: usize) -> (i32, i32) {
    let told = s.statuses(mark);
    let detay = told.last().unwrap().1.detay.as_ref().unwrap();
    (
        detay.helper_free_current_minutes,
        detay.helper_total_daily_minutes,
    )
}

#[tokio::test]
async fn a_status_after_the_reset_shows_the_new_day_to_a_premium_only() {
    let ask = component::ServerGetStatusParams { is_show: true };
    let mut s = ready().await;
    let mark = s.mark();
    s.helper_rpc(&ask, None);
    assert_eq!(free_and_used(&s, mark), (120, 0), "never used");
    yesterday(&mut s);
    let own = std::mem::take(&mut s.player_mut().premiums);
    let mark = s.mark();
    s.helper_rpc(&ask, None);
    assert_eq!(free_and_used(&s, mark), (0, 7_200), "as captured in 2026");
    s.player_mut().premiums = own;
    let mark = s.mark();
    s.helper_rpc(&ask, None);
    assert_eq!(free_and_used(&s, mark), (120, 0));
}

#[tokio::test]
async fn the_status_after_an_item_shows_what_may_run_today() {
    let mut s = ready().await;
    s.set_items(&[(inv(0), puppet(1))]);
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    yesterday(&mut s);
    s.player_mut().helper.magic_puppet_day_left_s = 0;
    let mark = s.mark();
    s.controller_rpc(&use_slot(0));
    s.answer(Ok(()));
    let told = s.statuses(mark);
    let detay = told.last().unwrap().1.detay.as_ref().unwrap();
    assert_eq!(
        (detay.helper_total_minutes, detay.helper_premium_limit),
        (7 * 60, 18 * 60)
    );
}

#[tokio::test]
async fn a_helper_on_its_last_free_second_goes_on_at_the_reset() {
    let mut s = ready().await;
    s.start(true);
    s.results().await;
    yesterday(&mut s);
    s.player_mut().helper.free_left_s = 1;
    s.run_for(1);
    assert!(s.h.instance.helper_runs(s.h.viewer));
    let time = &s.player().helper;
    assert_eq!((time.free_left_s, time.used_today_s), (7_200, 0));
    assert!(s.results().await.is_empty(), "no stop was told");
}

#[tokio::test]
async fn the_parts_of_a_second_count_over_stops() {
    let mut s = ready().await;
    for _ in 0..4 {
        s.start(true);
        s.run_ms(700);
        s.start(false);
        assert!(!s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
        s.run_ms(700);
    }
    assert_eq!(s.player().helper.used_today_s, 2, "4 x 0.7 s");
}

/// A refused start changes nothing, so the interval does not hold the next one back: the answers are
/// limited by the tick alone.
#[tokio::test]
async fn a_flood_of_refused_starts_gets_one_answer_a_tick() {
    let mut s = services().await;
    let starts = vec![component::StartHelperServerParams { new_is_start: true }; 50];
    s.helper_rpcs(&starts, None);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]).2, NO_PREMIUM);
    assert_eq!(s.violations("flood_rate"), 49.0);
    assert!(s.statuses(0).is_empty(), "the minutes did not change");
}

/// The minutes the HUD shows ("ROWA {n}m left") after each status since `mark`.
fn minutes_left(s: &Services, mark: usize) -> Vec<i32> {
    s.statuses(mark)
        .iter()
        .map(|(_, status)| {
            status
                .detay
                .as_ref()
                .unwrap()
                .helper_premium_current_minutes
        })
        .collect()
}

/// K219 (6): no free time. A premium alone does not start the helper; bought time does.
#[tokio::test]
async fn without_free_time_a_premium_needs_bought_time() {
    let mut s = serve(None, true, None, 0).await;
    let own = premium(&s, FARM);
    s.player_mut().premiums = own;
    let mark = s.mark();
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(
        text(&r[0]),
        (false, Mode::StopMode, "Auto Attack Wait Minutes".into())
    );
    assert_eq!(r[0].helper_free_current_minutes, 0);
    assert_eq!(minutes_left(&s, mark), [0], "the HUD reads 0m left");
    assert!(s.flags(mark).is_empty());
    s.set_items(&[(inv(0), puppet(1))]);
    s.controller_rpc(&use_slot(0));
    s.answer(Ok(()));
    s.start(true);
    let r = s.results().await;
    assert_eq!(text(&r[0]), (true, Mode::PremiumMode, String::new()));
    assert_eq!(s.flags(mark), [true]);
}

/// A status request and a start (or stop) in one tick: the status holds the state at the end of the tick,
/// as the start's own answer does, whichever of the two arrives last.
#[tokio::test]
async fn a_status_tells_the_state_at_the_end_of_its_tick() {
    let mut s = ready().await;
    let viewer = s.h.viewer;
    // The client names the component once, so that the server has one to call.
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    let mut mark = s.mark();
    let mut tick = |s: &mut Services, requests: [HelperRpc; 2]| {
        for request in requests {
            s.h.instance.helper_request(viewer, request);
        }
        s.h.tick();
        let modes: Vec<_> = s.statuses(mark).into_iter().map(|(_, p)| p.mode).collect();
        mark = s.mark();
        modes
    };
    // `FreeMode` is 0, and the engine does not send a zero parameter.
    let started = tick(&mut s, [HelperRpc::Status, HelperRpc::Start(true)]);
    assert_eq!(started, [None]);
    let stopped = tick(&mut s, [HelperRpc::Status, HelperRpc::Start(false)]);
    assert_eq!(stopped, [Some(Mode::StopMode)]);
    // A refusal for want of time tells the minutes too: still one status.
    s.player_mut().helper.spend(u32::MAX);
    s.run_for(1);
    let refused = tick(&mut s, [HelperRpc::Status, HelperRpc::Start(true)]);
    assert_eq!(refused, [Some(Mode::StopMode)]);
}
