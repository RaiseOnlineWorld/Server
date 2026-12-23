//! The records through the simulated engine client (`common/remote.rs`): the registration's answers
//! (`UpdateInventoryNativeRobItemClinet`, `ClientUpdateAnimal`), the ride's s2c 0x33 to the rider
//! and an observer with the speed buff it sets aside and gives back, in the order of the official
//! capture 2026-12-22 (13 mountings and 13 dismountings, no s2c 0x24), and the refused c2s 0x33.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::MagicId;
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::item::{Container, SlotRef};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::{AbnormalType, SkillShortcut};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{PlayerChangeMount, PlayerChangeMountRequest};
use ro_protocol::udp;
use ro_util::{Clock, ItemId};

use crate::harness::{CASTING, on_self};
use crate::remote::{Harness, empty_setup, tuning};
use crate::rows;
use crate::setup::{MOUNT_ITEM, MOUNT_SPEED, animal_def, one};
use crate::ue_client::call;
use crate::zone_join::Login;

/// The rider and an observer 2 m away.
struct Ride {
    h: Harness,
    friend: Login,
    jobs: tokio::sync::mpsc::Receiver<PersistJob>,
    metrics: metrics_exporter_prometheus::PrometheusHandle,
}

impl Ride {
    /// The violations of the kind `unexpected_message`.
    fn unexpected_messages(&self) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains("kind=\"unexpected_message\"")
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    async fn new() -> Self {
        let content = crate::common::content_builder(crate::common::dorion())
            .magic_def(rows::dino_mount().0, rows::dino_mount().1)
            .item_def(animal_def(MOUNT_ITEM, 222, rows::DINO_MOUNT))
            .mount(ro_content::Mount {
                item_id: ItemId(MOUNT_ITEM),
                speed_cm_per_s: MOUNT_SPEED,
            })
            .cash_shop_product(crate::shop::mount_product(MOUNT_ITEM))
            .build()
            .unwrap();
        let content = Arc::new(content);
        let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
        let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let mut h = Harness::new_using(
            empty_setup(),
            &tuning(128, 0),
            Some(&recorder),
            move |deps| {
                deps.session.content = content;
                deps.persist = persist;
                deps.items.serials =
                    Some(Box::new(ro_game::item::CountingSerials::starting_at(5_000)));
                deps.items.shop_key = Some(shop_key());
            },
        )
        .await;
        let at = h.viewer_at();
        let friend = h.zone_login("friend", at + Vec3::Y * 200.0).await;
        let id = h.instance.player_id(friend.character).unwrap();
        h.instance.set_view_ready(id);
        h.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
        let viewer = h.viewer;
        let me = h.instance.player_mut(viewer).unwrap();
        me.abnormal_type = AbnormalType::Normal;
        me.skill_bar = vec![SkillShortcut {
            column: 0,
            slot: 0,
            fill: [0, 0],
            skill: rows::DINO_MOUNT,
        }];
        me.inventory
            .place(
                SlotRef::new(Container::Inventory, 5).unwrap(),
                one(90_000, MOUNT_ITEM),
                false,
            )
            .unwrap();
        h.update();
        let mut ride = Self {
            h,
            friend,
            jobs,
            metrics,
        };
        ride.h.tcp.drain().await;
        ride.friend.tcp.drain().await;
        ride
    }

    fn mount(&self) -> i32 {
        self.h
            .instance
            .player(self.h.viewer)
            .unwrap()
            .player
            .activity
            .mount_item
    }

    fn actor(&self) -> u64 {
        self.h
            .instance
            .player(self.h.viewer)
            .unwrap()
            .player
            .actor_id
            .get()
    }

    /// The client calls `rpc` on its controller (one tick).
    fn controller_call<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pc_channel();
        let bunch =
            self.h
                .client
                .actor_calls(channel, true, &[call(rpc, &udp::MMO_PLAYER_CONTROLLER_C)]);
        self.h.send(&[bunch]);
    }

    /// The mount records (s2c 0x33, 0x24) the rider and the observer got since the last call.
    async fn records(&mut self) -> [Vec<TcpMessage>; 2] {
        let of = |msgs: Vec<TcpMessage>| {
            msgs.into_iter()
                .filter(|m| {
                    matches!(
                        m,
                        TcpMessage::PlayerChangeMount(_) | TcpMessage::ActorMaxWalkSpeedSet(_)
                    )
                })
                .collect::<Vec<_>>()
        };
        [
            of(self.h.tcp.drain().await),
            of(self.friend.tcp.drain().await),
        ]
    }

    /// The next item transaction the instance queued.
    fn next_job(&mut self) -> ro_game::persist::ItemTxnJob {
        loop {
            match self.jobs.try_recv() {
                Ok(PersistJob::ItemTxn(job)) => return job,
                Ok(_) => {}
                Err(error) => panic!("no item transaction queued: {error:?}"),
            }
        }
    }

    /// The client registers the mount of inventory slot 5 and the database commits it.
    fn register(&mut self) {
        self.controller_call(&pc::ServerPlayerAnimalExchangeParams {
            itemslot: Some(5),
            item_num: Some(MOUNT_ITEM),
        });
        self.next_job().done.send(Ok(())).unwrap();
        self.h.ack();
    }

    /// The one entry `ClientUpdateAnimal` added since `mark`: a new one (`isfind` false), the test mount.
    fn added(&self, mark: usize) -> ro_protocol::structs::CharacterAnimals {
        let calls = self
            .h
            .controller_calls_since::<pc::ClientUpdateAnimalParams>(mark);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(!calls[0].isfind, "a new entry");
        let info = calls[0].info.clone().unwrap();
        assert_eq!(
            (info.item_id, info.skill_id, info.level, info.type_value),
            (MOUNT_ITEM, rows::DINO_MOUNT, 0, 222)
        );
        info
    }

    fn cast(&mut self) {
        self.h
            .send_tcp(TcpMessage::SkillCast(on_self(CASTING, rows::DINO_MOUNT)));
        self.h.update();
    }
}

fn shop_key() -> ro_game::cash_shop::token::ShopKey {
    ro_game::cash_shop::token::ShopKey::new([5; ro_game::cash_shop::token::KEY_BYTES])
}

fn change(mount_id: i32, actor_id: u64) -> TcpMessage {
    TcpMessage::PlayerChangeMount(PlayerChangeMount { mount_id, actor_id })
}

fn run_cap(records: &[TcpMessage]) -> Vec<f32> {
    records
        .iter()
        .filter_map(|m| match m {
            TcpMessage::ActorMaxWalkSpeedSet(set) => Some(set.max_walk_speed),
            _ => None,
        })
        .collect()
}

/// The registration through the client's controller call: once its transaction commits, the
/// inventory slot is cleared on the client and `ClientUpdateAnimal` adds the mount with its skill, kind
/// and end, as recorded; the whole list is not sent again.
// covers: rpc:MMOPlayerController_C.ServerPlayerAnimalExchange rpc:MMOPlayerController_C.ClientUpdateAnimal
#[tokio::test]
async fn a_registration_clears_the_slot_and_adds_the_entry() {
    let mut r = Ride::new().await;
    let slot = SlotRef::new(Container::Inventory, 5).unwrap();
    let held = |r: &Ride| {
        r.h.instance
            .player(r.h.viewer)
            .unwrap()
            .player
            .inventory
            .get(slot)
            .map(|i| i.item)
    };
    assert_eq!(held(&r), Some(ItemId(MOUNT_ITEM)), "vacuum guard: held");
    let mark = r.h.client.delivered.len();
    r.register();
    let pawn_channel = r.h.pawn_channel();
    assert_eq!(held(&r), None, "used up");
    let robbed =
        r.h.calls_since::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark, pawn_channel);
    assert_eq!(robbed.len(), 1, "the slot is cleared: {robbed:?}");
    assert!(robbed[0].is_remove);
    let lists =
        r.h.calls_since::<pawn::ClientReciveAnimalsInfoParams>(mark, pawn_channel);
    assert!(
        lists.is_empty(),
        "the client adds the entry itself: {lists:?}"
    );
    let added = r.added(mark);
    assert_eq!(added.item_flag, 0);
    let player = &r.h.instance.player(r.h.viewer).unwrap().player;
    let end = player.animals.entries[0].expires_at.expect("it ends");
    assert_eq!(
        i64::from(added.unix_expration_time),
        end.as_second() + 3 * 3600,
        "the server's local time"
    );
    assert_eq!(player.animals.list, [added], "the next login's list agrees");
}

/// An entry that ends leaves the client by the whole list: `ClientUpdateAnimal` removes none.
// covers: rpc:ModularPlayerCharacter_C.ClientReciveAnimalsInfo
#[tokio::test]
async fn an_ended_entry_leaves_by_the_whole_list() {
    let mut r = Ride::new().await;
    r.register();
    let mark = r.h.client.delivered.len();
    let pawn_channel = r.h.pawn_channel();
    let player = r.h.instance.player_mut(r.h.viewer).unwrap();
    assert_eq!(player.animals.entries.len(), 1, "vacuum guard");
    player.animals.entries[0].expires_at = Some(jiff::Timestamp::UNIX_EPOCH);
    r.h.clock.advance(Duration::from_secs(1));
    r.h.update();
    let lists =
        r.h.calls_since::<pawn::ClientReciveAnimalsInfoParams>(mark, pawn_channel);
    assert_eq!(lists.len(), 1, "{lists:?}");
    let left = lists[0].new_player_animals.clone().unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
}

/// The mount skill: the rider gets s2c 0x33 with the mount and no run cap (s2c 0x24: the client takes
/// the speed from the mount itself); the observer gets the same 0x33. The second cast: 0x33 with 0.
/// The refused c2s 0x33 sends nothing and changes nothing.
// covers: tcp:0x33:player_change_mount tcp:0x33:player_change_mount_request
#[tokio::test]
async fn a_ride_reaches_the_rider_and_its_observer() {
    let mut r = Ride::new().await;
    r.register();
    let _ = r.records().await;
    r.cast();
    assert_eq!(r.mount(), MOUNT_ITEM, "vacuum guard: it rides");
    let actor = r.actor();
    let [own, friend] = r.records().await;
    assert!(own.contains(&change(MOUNT_ITEM, actor)), "{own:?}");
    assert!(run_cap(&own).is_empty(), "{own:?}");
    assert_eq!(friend, [change(MOUNT_ITEM, actor)], "the observer");
    // c2s 0x33 with any byte: refused, nothing sent.
    for byte in [0_u8, 1, 255] {
        r.h.send_tcp(TcpMessage::PlayerChangeMountRequest(
            PlayerChangeMountRequest {
                mount_change_type: byte,
            },
        ));
    }
    r.h.update();
    assert_eq!(r.mount(), MOUNT_ITEM);
    assert!(r.records().await.iter().all(Vec::is_empty));
    assert_eq!(r.unexpected_messages(), 3.0, "each one is a violation");
    r.h.clock.advance(Duration::from_millis(2100));
    r.cast();
    assert_eq!(r.mount(), 0);
    let [own, friend] = r.records().await;
    assert!(own.contains(&change(0, actor)), "{own:?}");
    assert!(run_cap(&own).is_empty(), "{own:?}");
    assert_eq!(friend, [change(0, actor)]);
}

/// The records of a mounting and a dismounting with a speed buff, in the official order: 0x13/0x02,
/// 0x11 of the buff, 0x33; then 0x33, 0x13/0x02 and the buff's 0x23 with the time it has left. The
/// observer gets the 0x33 and the 0x23. Without the buff the 0x33 is alone.
// covers: tcp:0x33:player_change_mount
#[tokio::test]
async fn a_ride_takes_the_speed_buff_off_and_gives_it_back_in_the_official_order() {
    let mut r = Ride::new().await;
    r.register();
    let me = UnitRef::Player(r.h.viewer);
    let kinds = |msgs: Vec<TcpMessage>| -> Vec<&'static str> {
        msgs.iter()
            .filter_map(|m| match m {
                TcpMessage::PlayerChangeMount(_) => Some("0x33"),
                TcpMessage::CharStateAttrDelta(_) => Some("0x13"),
                TcpMessage::BpU8U32U8Update(_) => Some("0x11"),
                TcpMessage::MagicType4Damage(_) => Some("0x23"),
                TcpMessage::PartyMemberStatusUpdate(_) => Some("0x08/0x03"),
                TcpMessage::ActorMaxWalkSpeedSet(_) => Some("0x24"),
                _ => None,
            })
            .collect()
    };
    for buffed in [false, true] {
        let ends_at = r.h.clock.now() + Duration::from_secs(60);
        if buffed {
            let buff = Buff {
                magic: MagicId(rows::DISPEL_ITEM),
                kind: BuffType::SPEED,
                ends_at,
                caster: me,
                applied: AppliedAmounts::default(),
                debuff: false,
                speed_percent: 150,
            };
            r.h.instance
                .apply(&mut vec![Effect::ApplyBuff { to: me, buff }]);
            r.h.ack();
        }
        let _ = (r.h.tcp.drain().await, r.friend.tcp.drain().await);
        r.cast();
        assert_eq!(r.mount(), MOUNT_ITEM, "vacuum guard: rides, {buffed}");
        let on = kinds(r.h.tcp.drain().await);
        let seen = kinds(r.friend.tcp.drain().await);
        r.h.clock.advance(Duration::from_millis(2100));
        r.cast();
        assert_eq!(r.mount(), 0, "vacuum guard: off, {buffed}");
        let own = r.h.tcp.drain().await;
        let left = own.iter().find_map(|m| match m {
            TcpMessage::MagicType4Damage(record) => Some(record.duration),
            _ => None,
        });
        let off = kinds(own);
        let seen_off = kinds(r.friend.tcp.drain().await);
        if buffed {
            assert_eq!(on, ["0x13", "0x11", "0x33"]);
            assert_eq!(off, ["0x33", "0x13", "0x23"]);
            assert_eq!((seen, seen_off), (vec!["0x33"], vec!["0x33", "0x23"]));
            let left = left.unwrap();
            assert!(
                left > 50_000.0 && left <= 57_900.0,
                "its time ran on: {left}"
            );
        } else {
            assert_eq!((on, off), (vec!["0x33"], vec!["0x33"]));
            assert_eq!((seen, seen_off), (vec!["0x33"], vec!["0x33"]));
        }
        r.h.clock.advance(Duration::from_millis(2100));
    }
}

/// s2c 0x33 as the catalog lays it out (`MMOClient_Handle_0x33` 0x14563FF50): the opcode, the mount id
/// (i32) and the actor id (u64), little-endian.
#[test]
fn the_mount_record_bytes_follow_the_handler() {
    let mut out = Vec::new();
    PlayerChangeMount {
        mount_id: MOUNT_ITEM,
        actor_id: 0x0102_0304_0506_0708,
    }
    .encode(&mut out)
    .unwrap();
    let mut expected = vec![0x33];
    expected.extend_from_slice(&MOUNT_ITEM.to_le_bytes());
    expected.extend_from_slice(&0x0102_0304_0506_0708_u64.to_le_bytes());
    assert_eq!(out, expected);
    assert_eq!(out.len(), 13);
}

/// c2s `ServerPlayerAnimalExchange` as the shipped client sent it on our development server
/// (2026-12-21, `logs/wire.log.2026-12-21`): the right-click registration of the mounts Levia in
/// inventory slot 3 and Simba in slot 4, 42 parameter bits each (the send bit and the byte of
/// `itemslot`, the send bit and the `i32` of `ItemNum`). The decode gives the slot and the item
/// number the server checks; the encode reproduces the client's bits. No session secret is in them.
// covers: rpc:MMOPlayerController_C.ServerPlayerAnimalExchange
#[test]
fn the_client_registration_record_decodes_byte_exact() {
    let cases: [(&[u8], u8, i32); 2] = [
        (&[0x07, 0xba, 0x9c, 0xd7, 0xbe, 0x00], 3, 800_450_350),
        (&[0x09, 0xfa, 0x98, 0xd7, 0xbe, 0x00], 4, 800_450_110),
    ];
    for (bytes, slot, item) in cases {
        let bits = ro_net_ue::Bits::from_bytes(bytes, 42);
        let params = crate::ue_client::decode::<pc::ServerPlayerAnimalExchangeParams>(&bits);
        assert_eq!((params.itemslot, params.item_num), (Some(slot), Some(item)));
        let mut w = ro_bitstream::BitWriter::new();
        params
            .write_params(&mut w, &mut crate::ue_client::AnyRefs)
            .unwrap();
        let again = ro_net_ue::Bits::from_writer(w);
        assert_eq!((again.as_bytes(), again.len()), (bytes, 42));
    }
}

/// A mount bought in the web shop (K204 (4), Phase 4 Task 28): the send of its order puts it into the
/// client's P list once its transaction committed, and nothing into the bag.
#[tokio::test]
async fn a_sent_mount_order_reaches_the_client_as_its_p_list() {
    let mut r = Ride::new().await;
    let order = 7;
    let (send, before) = {
        let player = &r.h.instance.player(r.h.viewer).unwrap().player;
        let secret = shop_key()
            .secret(
                &ro_game::cash_shop::WaitingOrder {
                    order,
                    product: ro_content::CashShopProductId(crate::shop::PRODUCT),
                    reward: None,
                },
                player.account,
                player.session.session_key.as_str(),
            )
            .unwrap();
        let send = pc::ServerSendWebShopParams {
            id: Some(7),
            web_shop: Some(ro_protocol::FString::new(&crate::shop::PRODUCT.to_string())),
            crc_web_shop: Some(ro_protocol::FString::new(&secret)),
        };
        (send, player.inventory.all().count())
    };
    let mark = r.h.client.delivered.len();
    r.controller_call(&send);
    let job = r.next_job();
    let early =
        r.h.controller_calls_since::<pc::ClientUpdateAnimalParams>(mark);
    assert!(early.is_empty(), "nothing before the commit: {early:?}");
    let entry = job
        .record
        .animal
        .expect("the entry is written with the order");
    assert_eq!((entry.serial, entry.item_id), (5_000, MOUNT_ITEM));
    assert!(matches!(
        job.record.shop_order.as_deref(),
        Some(ro_db::ShopOrderWrite::Deliver(d)) if d.order == order
    ));
    job.done.send(Ok(())).unwrap();
    r.h.ack();
    let _ = r.added(mark);
    let answers =
        r.h.controller_calls_since::<pc::ClinetSendWebShopParams>(mark);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!((answers[0].id, answers[0].code), (Some(7), None));
    let player = &r.h.instance.player(r.h.viewer).unwrap().player;
    assert_eq!(player.inventory.all().count(), before, "no item in the bag");
}

/// A player that may not act now registers nothing (M-3), and is told so.
#[tokio::test]
async fn a_dead_player_registers_no_mount() {
    let mut r = Ride::new().await;
    let slot = SlotRef::new(Container::Inventory, 5).unwrap();
    let viewer = r.h.viewer;
    let alive = r.h.instance.player(viewer).unwrap().player.activity.posture;
    let ask = pc::ServerPlayerAnimalExchangeParams {
        itemslot: Some(5),
        item_num: Some(MOUNT_ITEM),
    };
    let dead = ro_protocol::enums::PlayerResHpType::PlayerUserDead;
    r.h.instance.player_mut(viewer).unwrap().activity.posture = dead;
    r.controller_call(&ask);
    assert!(r.jobs.try_recv().is_err(), "nothing is written");
    let told = r.h.tcp.drain().await;
    assert!(
        told.iter()
            .any(|m| matches!(m, TcpMessage::WriteLogFromServer(_))),
        "{told:?}"
    );
    let player = r.h.instance.player_mut(viewer).unwrap();
    assert!(player.inventory.get(slot).is_some());
    player.activity.posture = alive;
    r.controller_call(&ask);
    r.next_job();
}

/// The same state flag again and again (M-6): the players around hear it at a limited pace, the sender's
/// client every time; a changed flag reaches everyone.
#[tokio::test]
async fn a_repeated_flag_reaches_the_players_around_at_a_limited_pace() {
    use ro_protocol::tcp::{ActorStateFlag00, ActorStateFlag01};

    const ASKED: usize = 100;
    let mut r = Ride::new().await;
    let echoes = |msgs: &[TcpMessage]| {
        msgs.iter()
            .filter(|m| matches!(m, TcpMessage::ActorStateFlagBroadcast(_)))
            .count()
    };
    for _ in 0..ASKED {
        r.h.send_tcp(TcpMessage::ActorStateFlag00(ActorStateFlag00 {}));
    }
    let burst = usize::try_from(ro_game::pace::REPEATED_FLAGS.burst.get()).unwrap();
    assert_eq!(echoes(&r.h.tcp.drain().await), ASKED);
    // The first one is no repeat.
    assert_eq!(echoes(&r.friend.tcp.drain().await), burst + 1);
    for _ in 0..3 {
        r.h.send_tcp(TcpMessage::ActorStateFlag01(ActorStateFlag01 {}));
        r.h.send_tcp(TcpMessage::ActorStateFlag00(ActorStateFlag00 {}));
    }
    assert_eq!(echoes(&r.friend.tcp.drain().await), 6, "changes");
}
