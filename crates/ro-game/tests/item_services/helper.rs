//! The player helper through the instance (plan Phase 4 Task 33, K211): the start and its refusals, the
//! time it spends, the items that add time, what the other players see, and the official rules the
//! server enforces (P9-185: the 10 s cooldown, the stop below half the health on a PvP map, no craft
//! while it runs; the Death Valley rule is judged in `ro_game::helper::rules`).

use std::time::Duration;

use ro_content::{Item, ZoneDefinition};
use ro_db::{AccountPremium, CharacterRepo, CharacterSnapshot, HelperCharge, ItemRepo};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::helper::{HelperRpc, HelperTime};
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_game::persist::PersistJob;
use ro_game::player::AbnormalType;
use ro_game::premium::Premiums;
use ro_game::unit::{PlayerId, UnitRef};
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{FmmoPlayerHelperStartMode as Mode, PlayerResHpType, RoomType};
use ro_protocol::refusal::never_sent;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::PlayerHelperStartResult;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::{Clock, ItemId};

use crate::remote::VIEWER;
use crate::ue_client::{self, call};
use crate::{FREE_MINUTES, POTION, Services, held, inv, item, rows, serve, serve_in, services};

pub const MAGIC_PUPPET: ItemId = ItemId(810_413_000);
pub const POWER_UP: ItemId = ItemId(810_411_000);
/// `DeleteOperationROCO`.
const REMOVAL: i16 = 6;
const NO_PREMIUM: &str = "ROWA is unavailable for non-Premium and Elite Premium users.";
const FARM: i16 = 3;
const ELITE: i16 = 1;
const DAY_MS: i64 = 86_400_000;
/// The answer to a start or stop within the official cooldown (our text, P9-185).
const COOLDOWN: &str = "Please wait 10 seconds between starting and stopping ROWA.";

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
    Premiums::from_stored(
        &[row],
        s.now().as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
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
    // The stop comes 10 s after the start (the official cooldown, P9-185).
    s.run_for(9);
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
    s.run_for(10);
    s.start(false);
    s.results().await;
    s.run_for(10);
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
    s.run_for(10);
    s.h.instance.helper_request(other, HelperRpc::Start(false));
    s.h.tick();
    assert_eq!(seen(&s, mark), [false]);
    assert!(s.flags(0).is_empty(), "the viewer's own pawn is not named");
}

/// K368 (4): `StartHelperClinet` is never sent. The official recording of 2026-12-22 holds a running
/// assistant (s2c 0x83 50 times, `ChangePlayerHelper` 56 times) and no call of it; a start is answered
/// with s2c 0x83. A status, a start, a minute of running and a stop: no `never_sent` row of the
/// helper component reaches the client on the component. The session reader of the other never-sent
/// tests (`common/never_sent.rs`) reads a sub-object's calls as the social component's, so this test
/// reads the helper component's calls by its own NetGUID.
// covers: rpc:CharacterHelperComponent_C.StartHelperClinet
#[tokio::test]
async fn a_running_assistant_gets_no_start_call_on_its_component() {
    let prefix = format!("rpc:{}.", udp::CHARACTER_HELPER_COMPONENT_C.name);
    // The group this test proves, read from the generated table (vacuum guard: the one K368 row, the
    // one row of the component).
    let k368: Vec<&str> = never_sent()
        .iter()
        .filter(|row| row.decision == "K368")
        .map(|row| row.record)
        .collect();
    assert_eq!(k368, ["rpc:CharacterHelperComponent_C.StartHelperClinet"]);
    let component_rows: Vec<&str> = never_sent()
        .iter()
        .map(|row| row.record)
        .filter(|id| id.starts_with(&prefix))
        .collect();
    assert_eq!(component_rows, k368);

    let mut s = ready().await;
    let mark = s.mark();
    s.helper_rpc(&component::ServerGetStatusParams { is_show: true }, None);
    s.start(true);
    let started = s.results().await;
    assert_eq!(started.len(), 1);
    assert_eq!(text(&started[0]), (true, Mode::FreeMode, String::new()));
    s.run_for(60);
    assert!(s.h.instance.helper_runs(s.h.viewer));
    s.start(false);
    assert_eq!(
        text(&s.results().await[0]),
        (false, Mode::StopMode, String::new())
    );
    s.run_for(1);

    // Vacuum guards: the component answered (its NetGUID from the status), and the pawn showed the
    // assistant running and stopping.
    let statuses = s.statuses(mark);
    assert!(!statuses.is_empty());
    let guid = statuses[0].0;
    assert_eq!(s.flags(mark), [true, false]);
    let channel = s.h.pc_channel();
    let called: Vec<&str> = s.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::component_rpc_names(d, &udp::CHARACTER_HELPER_COMPONENT_C))
        .filter(|(on, _)| *on == guid)
        .map(|(_, name)| name)
        .collect();
    assert_eq!(
        called
            .iter()
            .filter(|name| **name == component::ClinetGetStatusParams::NAME)
            .count(),
        statuses.iter().filter(|(on, _)| *on == guid).count(),
        "{called:?}"
    );
    for row in never_sent() {
        if let Some(name) = row.record.strip_prefix(prefix.as_str()) {
            assert!(
                !called.contains(&name),
                "{} was sent ({}: {})",
                row.record,
                row.decision,
                row.reason
            );
        }
    }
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
                recovery: None,
                broken_pool: None,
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

/// A hundred starts and stops in one tick: the first start runs the helper, every other request of the
/// tick is a flood, and the stops wait for the official cooldown.
#[tokio::test]
async fn a_flood_of_starts_and_stops_is_one_start() {
    let mut s = ready().await;
    let mark = s.mark();
    s.helper_rpcs(&alternating(true, 100), None);
    let r = s.results().await;
    assert_eq!(
        r.len(),
        1,
        "one answer in the tick, with the state at its end"
    );
    assert_eq!(text(&r[0]), (true, Mode::FreeMode, String::new()));
    assert_eq!(s.flags(mark), [true]);
    assert_eq!(s.violations("flood_rate"), 99.0);
    // In a later tick, still within the cooldown: refused, and no violation.
    s.run_ms(100);
    s.start(false);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (true, Mode::FreeMode, COOLDOWN.into()));
    assert_eq!(s.violations("flood_rate"), 99.0);
    // Vacuum guard: the same stop works 10 s after the start.
    s.run_ms(9_900);
    s.start(false);
    assert_eq!(s.flags(mark), [true, false]);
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
    // Stops and starts while it runs, after the cooldown: the first stop counts.
    s.run_for(10);
    for request in alternating(false, 101) {
        s.h.instance
            .helper_request(other, HelperRpc::Start(request.new_is_start));
    }
    s.h.tick();
    // The first stop; the rest of the tick is a flood: one record, the state at the end.
    assert_eq!(seen(&s), [true, false]);
    assert!(!s.h.instance.helper_runs(other));
}

/// P9-185 (PN 5.0.4): 10 s between two starts or stops the client asks for. One within it is refused with
/// the state as it is and our text; it is no violation, as the client has no cooldown of its own. One at
/// 10 s goes through.
#[tokio::test]
async fn a_start_or_stop_within_ten_seconds_is_refused_and_one_after_goes_through() {
    let mut s = ready().await;
    let mark = s.mark();
    s.start(true);
    assert_eq!(
        text(&s.results().await[0]),
        (true, Mode::FreeMode, String::new())
    );
    // A stop 9.999 s after the start: the helper runs on, and the client reads why.
    s.run_ms(9_999);
    s.start(false);
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (true, Mode::FreeMode, COOLDOWN.into()));
    assert!(s.h.instance.helper_runs(s.h.viewer));
    // At 10 s it stops.
    s.run_ms(1);
    s.start(false);
    assert_eq!(
        text(&s.results().await[0]),
        (false, Mode::StopMode, String::new())
    );
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    // A start 9.999 s after the stop is refused; at 10 s it goes through.
    s.run_ms(9_999);
    s.start(true);
    assert_eq!(
        text(&s.results().await[0]),
        (false, Mode::StopMode, COOLDOWN.into())
    );
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    s.run_ms(1);
    s.start(true);
    assert_eq!(
        text(&s.results().await[0]),
        (true, Mode::FreeMode, String::new())
    );
    assert_eq!(s.flags(mark), [true, false, true]);
    assert_eq!(
        s.violations("flood_rate"),
        0.0,
        "a click within the cooldown is honest"
    );
}

/// The server's own stop does not start the cooldown again, so the player reads why it is refused: the
/// start comes 10 s after the client's own start and 8 s after the server's stop.
#[tokio::test]
async fn a_start_after_a_forced_stop_reads_its_reason() {
    let mut s = ready().await;
    s.start(true);
    s.run_for(1);
    s.player_mut().premiums = Premiums::default();
    s.run_for(1);
    assert!(!s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
    s.results().await;
    s.run_for(8);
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

/// Every run lasts 10.7 s (a stop waits for the cooldown), and every pause 10 s.
#[tokio::test]
async fn the_parts_of_a_second_count_over_stops() {
    let mut s = ready().await;
    for _ in 0..4 {
        s.start(true);
        s.run_ms(10_700);
        s.start(false);
        assert!(!s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
        s.run_ms(10_000);
    }
    assert_eq!(s.player().helper.used_today_s, 42, "4 x 10.7 s");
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
    // The stop waits for the official cooldown; 10 s change nothing the client is shown.
    s.run_for(10);
    let stopped = tick(&mut s, [HelperRpc::Status, HelperRpc::Start(false)]);
    assert_eq!(stopped, [Some(Mode::StopMode)]);
    // A refusal for want of time tells the minutes too: still one status.
    s.player_mut().helper.spend(u32::MAX);
    s.run_for(10);
    let refused = tick(&mut s, [HelperRpc::Status, HelperRpc::Start(true)]);
    assert_eq!(refused, [Some(Mode::StopMode)]);
}

/// Phase 8 Task 20: the player may be away from the machine while the assistant plays, so a GM's captcha waits
/// until it is off.
#[tokio::test]
async fn no_captcha_starts_while_the_assistant_runs() {
    use ro_game::gm::{GmCommand, GmError, GmRefusal, execute};
    let mut s = ready().await;
    let ask = |s: &Services| {
        let ctx = s.h.gm_context();
        let command = GmCommand::Captcha {
            character: s.h.character,
            kind: ro_protocol::enums::ECaptchaType::MacroReporting,
        };
        tokio::spawn(async move { execute(&ctx, command).await })
    };
    s.start(true);
    assert!(s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
    let task = ask(&s);
    let refused = s.h.run_until(task).await;
    assert!(
        matches!(refused, Err(GmError::Refused(GmRefusal::AssistantRuns))),
        "{refused:?}"
    );
    s.run_for(10);
    s.start(false);
    let task = ask(&s);
    s.h.run_until(task).await.unwrap();
}

/// The answer when a hit on a PvP map left less than half the health (our text, P9-185).
const LOW_HEALTH: &str = "ROWA stopped: health below 50% on a PvP map.";

/// The viewer at full health and out of its spawn protection; the least health that is not below half.
fn at_full_health(s: &mut Services) -> i32 {
    let player = s.player_mut();
    player.abnormal_type = AbnormalType::Normal;
    player.unit.health = player.unit.max_health;
    let max = player.unit.max_health;
    assert!(max > 2, "vacuum guard: {max}");
    (max + 1) / 2
}

/// A hit of `from` on the viewer that takes `amount` health, between ticks; the tick after it tells
/// the client.
fn hit(s: &mut Services, from: PlayerId, amount: i32) {
    let to = UnitRef::Player(s.h.viewer);
    s.h.instance.apply(&mut vec![Effect::Damage {
        from: UnitRef::Player(from),
        to,
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    s.h.tick();
}

/// P9-185 (PN 11.0.0): on a PvP map (the test Dorion lets the nations fight) a hit that leaves less than
/// half the health stops the assistant with s2c 0x83, start false and our text; exactly half does not.
#[tokio::test]
async fn assistant_stops_below_half_health_on_a_pvp_map() {
    let mut s = ready().await;
    let half = at_full_health(&mut s);
    let max = s.player().unit.max_health;
    let (other, _) = s.h.subject(VIEWER + glam::Vec3::X * 200.0);
    s.start(true);
    s.results().await;
    let mark = s.mark();
    hit(&mut s, other, max - half);
    assert_eq!(s.player().unit.health, half, "exactly half is left");
    assert!(s.h.instance.helper_runs(s.h.viewer));
    assert!(s.results().await.is_empty());
    hit(&mut s, other, 1);
    assert_eq!(s.player().unit.health, half - 1);
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(text(&r[0]), (false, Mode::StopMode, LOW_HEALTH.into()));
    assert_eq!(s.flags(mark), [false]);
    // The server's stop does not hold the next start back beyond the client's own cooldown.
    s.run_for(10);
    s.start(true);
    assert_eq!(
        text(&s.results().await[0]),
        (true, Mode::FreeMode, String::new())
    );
}

/// Off a PvP map the same hits change nothing: the assistant runs on down to the last point of health.
#[tokio::test]
async fn below_half_health_off_a_pvp_map_the_assistant_runs_on() {
    let peaceful = ZoneDefinition {
        is_attack_other_nation: false,
        is_attack_same_nation: false,
        ..crate::common::dorion()
    };
    let mut s = serve_in(peaceful, None, true, None, FREE_MINUTES).await;
    let own = premium(&s, FARM);
    s.player_mut().premiums = own;
    let half = at_full_health(&mut s);
    let max = s.player().unit.max_health;
    let (other, _) = s.h.subject(VIEWER + glam::Vec3::X * 200.0);
    s.start(true);
    s.results().await;
    assert!(s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
    hit(&mut s, other, max - half);
    hit(&mut s, other, half - 1);
    assert_eq!(s.player().unit.health, 1);
    assert!(s.h.instance.helper_runs(s.h.viewer));
    assert!(s.results().await.is_empty());
}

/// P9-185 (PN 5.0.4): no crafting while the assistant runs. The refusal carries the busy code 1
/// (`guessed`); the same craft goes through once the assistant is off.
#[tokio::test]
async fn no_craft_while_the_assistant_runs() {
    use crate::craft::{craft, ready as crafting, results};
    use crate::profession_rows::{BLADE, PLAIN};
    let mut s = crafting().await;
    let own = premium(&s, FARM);
    s.player_mut().premiums = own;
    s.start(true);
    assert!(s.h.instance.helper_runs(s.h.viewer), "vacuum guard");
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    assert_eq!(results(&s, mark), [(1, vec![])]);
    s.no_item_job();
    s.run_for(10);
    s.start(false);
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    s.answer(Ok(()));
    assert_eq!(results(&s, mark), [(0, vec![BLADE.0])]);
}

/// The answer when the assistant is started in a dungeon (our text, K409 (3)).
const DUNGEON: &str = "ROWA cannot be used in dungeons.";

/// K409 (3): in a dungeon the official server takes a start (s2c 0x83 start true, `ChangePlayerHelper(true)`)
/// and stops it at once with a message (0x83 start false, `StopMode`, `ChangePlayerHelper(false)`): Land of
/// Despair, recording of 2026-12-26 (`docs/phase-11/p11-d-recordings-sweep.md`, P11-050). The text is ours.
#[tokio::test]
async fn in_a_dungeon_a_start_is_taken_and_stopped_at_once() {
    let dungeon = ZoneDefinition {
        room_type: RoomType::Dungeon,
        ..crate::common::dorion()
    };
    let mut s = serve_in(dungeon, None, true, None, FREE_MINUTES).await;
    let own = premium(&s, FARM);
    s.player_mut().premiums = own;
    let mark = s.mark();
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 2, "the start and the stop");
    assert_eq!(text(&r[0]), (true, Mode::FreeMode, String::new()));
    assert_eq!(text(&r[1]), (false, Mode::StopMode, DUNGEON.into()));
    assert_eq!(s.flags(mark), [true, false]);
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    assert!(!s.player().display.is_player_helper);
    // No time ran, and the server's stop holds no later start back: the next one is taken and stopped again.
    assert_eq!(r[1].helper_free_current_minutes, 120);
    s.run_for(1);
    let mark = s.mark();
    s.start(true);
    let r = s.results().await;
    assert_eq!(r.len(), 2);
    assert_eq!(text(&r[1]), (false, Mode::StopMode, DUNGEON.into()));
    assert_eq!(s.flags(mark), [true, false]);
    // Off a dungeon nothing stops it (the test Dorion is no dungeon).
    let mut elsewhere = ready().await;
    elsewhere.start(true);
    assert_eq!(elsewhere.results().await.len(), 1);
    assert!(elsewhere.h.instance.helper_runs(elsewhere.h.viewer));
}

/// WP-5.9 (mini update F 14968, 2022-09-27): the assistant stops when the character is sent to town; s2c 0x83
/// carries start false and our text. A teleport of another kind leaves it running.
#[tokio::test]
async fn assistant_stops_when_the_character_is_sent_to_town() {
    let mut s = ready().await;
    s.start(true);
    s.results().await;
    let unit = UnitRef::Player(s.h.viewer);
    let to = ro_game::movement::Placement::at(s.h.viewer_at());
    let at = s.h.clock.now();
    let mut gate = ro_game::teleport::teleport_within_zone(
        unit,
        to,
        ro_game::teleport::TeleportKind::Gate,
        at,
    );
    s.h.instance.apply(&mut gate);
    s.h.tick();
    assert!(
        s.h.instance.helper_runs(s.h.viewer),
        "a gate does not stop it"
    );
    assert!(s.results().await.is_empty());
    let mark = s.mark();
    let mut town = ro_game::teleport::teleport_within_zone(
        unit,
        to,
        ro_game::teleport::TeleportKind::Town,
        at,
    );
    s.h.instance.apply(&mut town);
    s.h.tick();
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(
        text(&r[0]),
        (false, Mode::StopMode, "ROWA stopped: sent to town.".into())
    );
    assert_eq!(s.flags(mark), [false]);
}

/// P11-111 (mini update F 14968): a party's `Recall` stops the member's assistant when it reaches it, as a town return
/// does; s2c 0x83 carries start false and the town text (ours). A member without a running assistant hears nothing.
#[tokio::test]
async fn a_partys_recall_stops_the_members_assistant() {
    let mut s = ready().await;
    s.start(true);
    s.results().await;
    assert!(
        s.h.instance.helper_runs(s.h.viewer),
        "vacuum guard: it runs"
    );
    let mark = s.mark();
    let mut recalled = vec![Effect::Recalled { player: s.h.viewer }];
    s.h.instance.apply(&mut recalled);
    s.h.tick();
    assert!(!s.h.instance.helper_runs(s.h.viewer));
    let r = s.results().await;
    assert_eq!(r.len(), 1);
    assert_eq!(
        text(&r[0]),
        (false, Mode::StopMode, "ROWA stopped: sent to town.".into())
    );
    assert_eq!(s.flags(mark), [false]);
    // Recalled again without a running assistant: nothing more.
    let mut again = vec![Effect::Recalled { player: s.h.viewer }];
    s.h.instance.apply(&mut again);
    s.h.tick();
    assert!(s.results().await.is_empty());
}
