//! GM and admin commands of Phase 3 (plan Task 32, `ro_game::gm`; spec 14, K94 P4, K113 Q11,
//! spec 11.4, D-1, K133): the GM panel's Phase 3 calls, gated by the full-GM authority, and the
//! commands the admin API builds, carried out through World by the instance of their target. The
//! GM is the harness's viewer (a zone TCP login joined over UDP), one monster of the combat world
//! stands 3 m east of it; the persistence handle has no writer, so a test reads the queued jobs and
//! answers them. No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[allow(
    dead_code,
    reason = "the combat tests' world; these tests use its content only"
)]
#[path = "combat/world.rs"]
mod world;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, VIEWER, tuning};
use ro_bitstream::BitWriter;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    BoxMode, CharacterClass, ClassStart, Content, DropRate, DropReward, DropSlotDef, Item,
    ItemBase, ItemDef, Nation, NpcStat, PlayerClass, Race, RuneLayout, Stat, ValueStatus,
};
use ro_db::{AccountRepo, CharacterRepo, NewCharacter};
use ro_db::{EconomyLogEntry, LogCounterpart};
use ro_game::gm::character::{IdentityRefusal, is_female, nation_mapping, plan_class};
use ro_game::gm::{
    GmCall, GmCommand, GmContext, GmError, GmForward, GmOutcome, GmRefusal, GmTarget, Identity,
    NotOffered, decode_gm_call, execute, execute_call,
};
use ro_game::instance::ActorIdRange;
use ro_game::item::{Container, CountingSerials, ItemInstance, SlotRef, TxnError};
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::{AbnormalType, Authority};
use ro_game::progression::points;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::Bits;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EconomyCounterpartKind};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ItemRuinSlot;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::{CharacterId, ClientBuild, Gold, ItemId, ItemSerial, NpcId, ZoneId};
use tokio::sync::mpsc;
use ue_client::call;

#[path = "gm_phase3/calls.rs"]
mod calls;
#[path = "gm_phase3/captcha.rs"]
mod captcha;
#[path = "gm_phase3/cheat_move.rs"]
mod cheat_move;
#[path = "gm_phase3/commands.rs"]
mod commands;
#[path = "gm_phase3/debug_call.rs"]
mod debug_call;
#[path = "gm_phase3/economy.rs"]
mod economy;
#[path = "gm_phase3/gate.rs"]
mod gate;
#[path = "gm_phase3/identity.rs"]
mod identity;
#[path = "gm_phase3/phase8.rs"]
mod phase8;
#[path = "gm_phase3/quests.rs"]
mod quests;
#[path = "gm_phase3/reward.rs"]
mod reward;
#[path = "gm_phase3/rpcs.rs"]
mod rpcs;
#[path = "gm_phase3/spawn_ids.rs"]
mod spawn_ids;
#[path = "gm_phase3/summon_party.rs"]
mod summon_party;
#[path = "gm_phase3/target_values.rs"]
mod target_values;
#[path = "gm_phase3/window.rs"]
mod window;

use calls::every_phase3_call;

/// A stack the GM gives (test values in the official shape).
const POTION: ItemId = ItemId(389_010_000);
/// A single (not stackable) item the GM gives (test value; Task 29).
const ARMOUR: ItemId = ItemId(800_450_000);
/// `GoldCarryCap` (2,100,000,000, the client's own bound).
const CAP: Gold = Gold(2_100_000_000);
/// The spawned NPCs' actor ids of the test zone (K148).
const SPAWNED_IDS: ActorIdRange = ActorIdRange {
    first: 1024,
    last: 4095,
};

fn content() -> ContentBuilder {
    let potion = ItemDef {
        buy_price: Gold(200),
        ..ItemDef::from_item(Item {
            item_id: POTION,
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 2,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable: 1,
        })
    };
    let armour = ItemDef::from_item(Item {
        item_id: ARMOUR,
        kind: 1,
        weight: 10,
        duration: 100,
        countable: 0,
        ..potion.item.clone()
    });
    let start = |race, family, class, nation| ClassStart {
        nation,
        ..common::start(
            race,
            family,
            class,
            [70, 70, 60, 50, 40],
            (41, 21),
            ValueStatus::Guessed,
        )
    };
    common::content_builder(common::dorion())
        .spawn_point(world::slot(VIEWER + Vec3::X * 300.0))
        .spawn_point(spawn_ids::event_slot())
        // The monster gives experience, gold and a sure potion in a shared box, so a kill's
        // credit shows (review m-3, re-review m-B).
        .npc_stat(NpcStat {
            // The GM's level: a monster far below it would pay only a part (the level difference).
            level: Some(Stat {
                value: 82,
                status: ValueStatus::Guessed,
            }),
            experience: Some(Stat {
                value: MONSTER_EXP,
                status: ValueStatus::Guessed,
            }),
            money: Some(Stat {
                value: MONSTER_MONEY,
                status: ValueStatus::Guessed,
            }),
            box_mode: Some(Stat {
                value: BoxMode::Shared,
                status: ValueStatus::Guessed,
            }),
            ..world::stat(world::MAX_HEALTH)
        })
        .npc(world::template())
        .quest(quests::hunt(quests::WOLVES))
        .quest(quests::hunt(quests::BEARS))
        .drop_link(world::MONSTER, world::MONSTER.0)
        .drop_slot(
            world::MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(POTION),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        )
        .item_base(ItemBase {
            item_base_id: POTION,
            extension_number: 0,
        })
        .item_def(potion)
        .item_base(ItemBase {
            item_base_id: ARMOUR,
            extension_number: 0,
        })
        .item_def(armour)
        // The rows of the identity changes (K163; the real table's values for these races): a Karus
        // warrior woman, and the Elmorad warriors and mage man; the builder already holds the Karus
        // warrior and mage men.
        .class_start(start(
            Race::OrcWarriorFemale,
            CharacterClass::Warrior,
            PlayerClass::Warlord,
            Nation::Karus,
        ))
        .class_start(start(
            Race::HumanWarriorFemale,
            CharacterClass::Warrior,
            PlayerClass::ProteanKnight,
            Nation::Elmorad,
        ))
        .class_start(start(
            Race::HumanWarriorBarbar,
            CharacterClass::Warrior,
            PlayerClass::ProteanKnight,
            Nation::Elmorad,
        ))
        .class_start(start(
            Race::HumanMageMale,
            CharacterClass::Mage,
            PlayerClass::ProteanArchmage,
            Nation::Elmorad,
        ))
        .class_coefficient(common::coefficient(
            PlayerClass::ProteanKnight,
            0.0026,
            0.0,
            0.003,
        ))
        .class_coefficient(common::coefficient(
            PlayerClass::ProteanArchmage,
            0.0010,
            0.0018,
            0.0,
        ))
}

/// The experience the monster gives (test value).
const MONSTER_EXP: f32 = 500.0;
/// The monster's `money` (test value).
const MONSTER_MONEY: f32 = 100.0;

/// The GM's harness: the viewer of `authority` at level 82 with 1000 gold and room for items, the
/// monster spawned and in view; the GM panel's World calls come out of `forwards`.
struct Gm {
    h: Harness,
    npc: NpcKey,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    forwards: mpsc::Receiver<GmForward>,
    authorized: bool,
}

async fn gm(authority: Authority) -> Gm {
    gm_with(authority, content().build().unwrap()).await
}

/// [`gm`] in a world of `content`.
async fn gm_with(authority: Authority, content: Content) -> Gm {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1023,
        },
        SPAWNED_IDS,
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_entering(
        setup,
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = content;
            deps.persist = persist;
            deps.items.serials = Some(Box::new(CountingSerials::starting_at(7_000)));
            deps.items.gold_carry_cap = CAP;
        },
        None,
    )
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(world::FIRST_DELAY);
    h.update();
    let (tx, forwards) = mpsc::channel(16);
    h.instance.set_gm_forward(tx);
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.authority = authority;
        viewer.abnormal_type = AbnormalType::Normal;
        viewer.level = 82;
        viewer.gold = Gold(1000);
        viewer.weight.maximum = 5000;
    }
    let npc = h.instance.npcs().iter().next().map(|(k, _)| k).unwrap();
    let _ = h.tcp.drain().await;
    Gm {
        h,
        npc,
        jobs,
        metrics,
        forwards,
        authorized: false,
    }
}

impl Gm {
    fn name(&self) -> String {
        self.h
            .instance
            .player(self.h.viewer)
            .unwrap()
            .player
            .name
            .clone()
    }

    fn player(&self) -> &ro_game::player::Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    /// The client's object reference of the spawned NPC `key` (its dynamic NetGUID).
    fn object(&self, key: NpcKey) -> ObjectRef {
        ObjectRef::new(self.h.instance.npc(key).unwrap().net.net_guid.0)
    }

    fn violations(&self, kind: &str) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\""))
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    /// The client calls `fields` on its controller's `SocialSystemComponent` (one tick), once the
    /// entry is authorised (the sub-object the answers go to exists then).
    fn panel(&mut self, fields: &[BitWriter]) {
        let pc_channel = self.h.pc_channel();
        if !self.authorized {
            self.authorized = true;
            let bunch = self.h.client.actor_calls(
                pc_channel,
                true,
                &[call(
                    &pc::AuthorizeEnterGameParams {},
                    &udp::MMO_PLAYER_CONTROLLER_C,
                )],
            );
            self.h.send(&[bunch]);
        }
        let controller = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new("SocialSystemComponent"),
                    network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
                }),
            })),
        });
        let bunch = self.h.client.object_calls(pc_channel, &target, fields);
        self.h.send(&[bunch]);
    }

    /// The client calls the pawn RPCs `fields` (one tick).
    fn pawn_calls(&mut self, fields: &[BitWriter]) {
        let channel = self.h.pawn_channel();
        let bunch = self.h.client.actor_calls(channel, true, fields);
        self.h.send(&[bunch]);
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` on the GM's pawn after `mark`.
    fn pawn_rpcs<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.h.pawn_channel())
    }

    /// The calls `R` on the GM's `SocialSystemComponent` after `mark`.
    fn social_rpcs<R: Rpc>(&self, mark: usize) -> Vec<R> {
        let pc_channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == pc_channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::SubRpc(_, name, params) if name == R::INFO.name => {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// Runs the GM command `command` through World (`execute`) while the instance ticks.
    async fn execute(&mut self, command: GmCommand) -> Result<GmOutcome, GmError> {
        let ctx = self.h.gm_context();
        let task = tokio::spawn(async move { execute(&ctx, command).await });
        self.h.run_until(task).await
    }

    /// Carries out the next GM panel call the instance handed to World (`execute_call`).
    async fn forwarded(&mut self) -> Result<GmOutcome, GmError> {
        let forward = self.forwards.try_recv().expect("a call handed to World");
        let ctx: GmContext = self.h.gm_context();
        let task = tokio::spawn(async move { execute_call(&ctx, forward).await });
        let outcome = self.h.run_until(task).await;
        // The answer the GM's client hears (`GmAction::Tell`) is written in the next tick.
        self.h.ack();
        outcome
    }

    fn next_job(&mut self) -> ItemTxnJob {
        loop {
            match self.jobs.try_recv() {
                Ok(PersistJob::ItemTxn(job)) => return job,
                Ok(_) => {}
                Err(_) => panic!("no item transaction job is queued"),
            }
        }
    }

    fn no_item_job(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            assert!(
                !matches!(job, PersistJob::ItemTxn(_)),
                "no item transaction is queued: {job:?}"
            );
        }
    }

    /// The player's identity in memory and in the repository are both `(nation, race, class)`.
    async fn identity_is(&self, nation: Nation, race: Race, class: PlayerClass) {
        let player = self.player();
        assert_eq!(
            (player.nation, player.race, player.class),
            (nation, race, class)
        );
        let stored = self
            .h
            .characters
            .load(self.h.character)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (stored.nation, stored.race, stored.class),
            (
                i32::from(u8::from(nation)),
                i32::from(u8::from(race)),
                i32::from(u8::from(class)),
            ),
            "persisted"
        );
    }

    /// The character was resynced: s2c 0x03/0x01 with `class` and s2c 0x31/0x01 again.
    async fn resynced(&mut self, class: PlayerClass) {
        let msgs = drain(&mut self.h.tcp).await;
        let full = msgs
            .iter()
            .find_map(|m| match m {
                TcpMessage::ActorSpawnSelfFull(s) => Some(s),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the self state again: {msgs:?}"));
        assert_eq!(full.character.player_class, class);
        assert!(
            msgs.iter()
                .any(|m| matches!(m, TcpMessage::InventoryFullSync(_))),
            "the inventory again: {msgs:?}"
        );
    }

    fn potions(&self) -> u32 {
        self.player()
            .inventory
            .iter(Container::Inventory)
            .filter(|(_, held)| held.item == POTION)
            .map(|(_, held)| held.amount)
            .sum()
    }
}

/// The zone TCP messages read on `tcp` (a zlib envelope opened).
async fn drain(tcp: &mut zone_join::TcpClient) -> Vec<TcpMessage> {
    tcp.drain()
        .await
        .into_iter()
        .map(|msg| match msg {
            TcpMessage::ZlibEnvelopeS2c(e) => *e.compressed_block,
            other => other,
        })
        .collect()
}

fn name(text: &str) -> Option<FString> {
    Some(FString::new(text))
}

fn component() -> &'static ClassInfo {
    &udp::SOCIAL_SYSTEM_COMPONENT_C
}

/// The rune slots of a plain item, as the client sends them.
fn no_runes() -> ItemRuinSlot {
    ro_game::item::wire::slot_info(&ro_game::player::ItemSlot::default()).ruin
}

/// A second character `name` of `account` (a creation's values; only the identity matters here).
fn second_character(
    account: ro_util::AccountId,
    name: &str,
    race: Race,
    class: PlayerClass,
    nation: Nation,
) -> NewCharacter {
    NewCharacter {
        account,
        name: name.to_owned(),
        nation: i32::from(u8::from(nation)),
        race: i32::from(u8::from(race)),
        class: i32::from(u8::from(class)),
        level: 1,
        experience: 0,
        health: 41,
        mana: 21,
        strength: 70,
        stamina: 70,
        dexterity: 60,
        intelligence: 50,
        charisma: 40,
        stat_points: 0,
        skill_points: [0; 11],
        zone_id: common::DORION,
        position: VIEWER,
        rotation_yaw: 0.0,
        appearance: ro_db::Appearance {
            skin_color_index: 0,
            eye_index: 0,
            hair_index: 0,
            hair_color: 0,
            eye_color: 0,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 0,
            tattoo_color: 0,
            mask_scalar: 0,
            fade_distance: 0,
            morph_array: vec![0; ro_db::MORPH_ARRAY_LEN],
        },
        start: ro_db::StartGrant::default(),
        guessed_fields: vec![],
    }
}
