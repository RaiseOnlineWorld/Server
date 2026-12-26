//! One simulated player: it enters as a client does, then walks, fights, casts, loots and asks for the
//! actors it sees. It decides from the state of the instance between two ticks, not from the packets
//! it got: what it wants to do is cheap to know that way, and the server's work is the same. What it
//! sends goes through the instance's inbound queue only.

use crate::action::{Target, cast, due, movement};
use crate::client::UeClient;
use crate::content::{BOLT_COOLDOWN, BOLT_RANGE_M, SWEEP_COOLDOWN, Skill};
use crate::scenario::Behaviour;
use anyhow::Result;
use bytes::Bytes;
use glam::Vec3;
use ro_content::PlayerClass;
use ro_game::instance::{Instance, InstanceInput, InstancePlayer, UdpAttach};
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_tcp::OutboundTcp;
use ro_net_ue::{InitialSequences, UeConnection, WireBunch};
use ro_protocol::TcpMessage;
use ro_protocol::enums::ReplicationType;
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rpcs::mmo_player_controller_c as controller;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSelfCompactRequest, ActorSelfFullRequest,
    ActorSelfSetupComplete, BasicAttackRequest, PingKeepalive,
};
use ro_protocol::udp::{MMO_PLAYER_CONTROLLER_C, MODULAR_PLAYER_CHARACTER_C};
use ro_protocol::ue::ObjectRef;
use ro_util::CharacterId;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// The packet sequences both sides start at; a real handshake draws them.
const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
/// The client's connection id in the packet header.
const CLIENT_ID: u8 = 4;
/// The transfer rate a client asks for, bytes per second.
const NETSPEED: i32 = 100_000;
/// The swing interval of an unarmed character (`fad` section 6).
const SWING: Duration = Duration::from_secs(2);
/// The time between two steps at a loot box (guessed: a fast hand).
const LOOT_STEP: Duration = Duration::from_millis(200);
/// The time between two keepalive pings (guessed).
const PING: Duration = Duration::from_secs(5);
/// The reach of an unarmed swing, a little less than the server's 10 m, so that a step between the
/// decision and the tick does not make it miss.
const SWING_REACH_CM: f32 = 900.0;
/// The range of a bolt, a little less than it has, for the same reason.
const BOLT_REACH_CM: f32 = BOLT_RANGE_M * 100.0 - 200.0;
/// Actors one request may name: what the server answers in one tick.
const ASK_AT_ONCE: usize = 64;

/// How far a player has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Its zone login is on its way.
    Entering,
    /// Its UDP connection was handed over.
    Attached,
    /// It sent `NMT_Join`.
    Loading,
    /// It is in the world.
    Playing,
}

/// The box a player is emptying.
#[derive(Debug, Clone, Copy)]
struct Looting {
    net_guid: u64,
    step: u8,
}

/// What a player decides from.
pub struct Surroundings<'a> {
    /// The instance between two ticks.
    pub instance: &'a Instance,
    /// The simulated time of the next tick.
    pub now: Instant,
    /// The simulated time since the zone began.
    pub elapsed: Duration,
    /// Whether the players that are in walk and fight by now.
    pub acting: bool,
    /// What the zone's players do.
    pub behaviour: &'a Behaviour,
    /// The time between two movement states.
    pub move_interval: Duration,
    /// The loot boxes by their owner.
    pub boxes: &'a HashMap<PlayerId, Vec<u64>>,
    /// The instance's outbound UDP queue.
    pub udp_out: &'a mpsc::Sender<OutboundDatagram>,
    /// The first actor id of the placed NPCs, which take theirs in the order of their names.
    pub first_level_npc: u64,
}

/// One simulated player.
pub struct SimPlayer {
    /// Its character.
    pub character: CharacterId,
    /// Its zone login.
    pub admission: AdmissionId,
    /// Its UDP link, which is also its number in the zone.
    pub link: UdpLinkId,
    /// The middle of its circle.
    pub home: Vec3,
    /// Its class, whose copies of the skills it casts.
    pub class: PlayerClass,
    /// Whether it walks.
    pub walks: bool,
    /// The enemy it fights in a war.
    pub enemy: Option<CharacterId>,
    /// The client's end of its TCP queue.
    pub tcp: mpsc::Receiver<OutboundTcp>,
    /// Its UDP connection.
    pub client: UeClient,
    /// Whether an actor channel opened since it last looked around.
    pub looks: bool,
    /// Bytes it got on TCP and UDP since the measurement began.
    pub received_bytes: u64,
    /// Every byte it ever got.
    pub hash: DefaultHasher,
    stage: Stage,
    pawn_channel: u32,
    known: HashSet<UnitRef>,
    asks: Vec<u64>,
    looting: Option<Looting>,
    looted: HashSet<u64>,
    /// Since when it acts; its deadlines count from then.
    acting: Option<Duration>,
    next_move: Duration,
    next_swing: Duration,
    next_bolt: Duration,
    next_sweep: Duration,
    next_loot: Duration,
    next_ping: Duration,
}

impl SimPlayer {
    /// A player whose zone login was just queued. `within` picks a moment within a period, another one
    /// for every action and player: real players are not in step, and a crowd that swings in one tick
    /// would measure something else.
    pub fn new(
        character: CharacterId,
        admission: AdmissionId,
        link: UdpLinkId,
        home: Vec3,
        class: PlayerClass,
        tcp: mpsc::Receiver<OutboundTcp>,
        mut within: impl FnMut(Duration) -> Duration,
    ) -> Self {
        Self {
            character,
            admission,
            link,
            home,
            class,
            walks: false,
            enemy: None,
            tcp,
            client: UeClient::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client),
            looks: false,
            received_bytes: 0,
            hash: DefaultHasher::new(),
            stage: Stage::Entering,
            pawn_channel: 0,
            known: HashSet::new(),
            asks: Vec::new(),
            looting: None,
            looted: HashSet::new(),
            acting: None,
            next_move: within(Duration::from_secs(1)),
            next_swing: within(SWING),
            next_bolt: within(BOLT_COOLDOWN),
            next_sweep: within(SWEEP_COOLDOWN),
            next_loot: Duration::ZERO,
            next_ping: within(PING),
        }
    }

    /// Whether it is in the world.
    pub fn is_playing(&self) -> bool {
        self.stage == Stage::Playing
    }

    /// Notes bytes it received.
    pub fn received(&mut self, bytes: &[u8]) {
        bytes.hash(&mut self.hash);
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.received_bytes = self.received_bytes.saturating_add(len);
    }

    /// What it sends before the next tick.
    ///
    /// # Errors
    /// A packet that cannot be written.
    pub fn act(&mut self, around: &Surroundings<'_>, out: &mut Vec<InstanceInput>) -> Result<()> {
        let Some(id) = around.instance.player_id(self.character) else {
            // Its login waits in the queue.
            return Ok(());
        };
        let Some(placed) = around.instance.player(id) else {
            return Ok(());
        };
        let mut bunches = Vec::new();
        match self.stage {
            Stage::Entering => {
                self.attach(around, out)?;
                return Ok(());
            }
            Stage::Attached => {
                if around.instance.udp_session(id).is_none() {
                    return Ok(());
                }
                bunches.push(self.client.control(&[
                    NmtMessage::Netspeed(Netspeed { rate: NETSPEED }),
                    NmtMessage::Join(Join {}),
                ])?);
                self.stage = Stage::Loading;
            }
            Stage::Loading => self.finish_loading(around, id, placed, &mut bunches, out)?,
            Stage::Playing => self.play(around, id, placed, &mut bunches, out)?,
        }
        if self.client.owes_acknowledgement() || !bunches.is_empty() {
            let datagram = Bytes::from(self.client.packet(&bunches)?);
            out.push(InstanceInput::Udp {
                character: self.character,
                link: self.link,
                client_id: CLIENT_ID,
                datagram,
            });
        }
        Ok(())
    }

    /// The UDP connection as the endpoint hands it over: its control channel is open.
    fn attach(&mut self, around: &Surroundings<'_>, out: &mut Vec<InstanceInput>) -> Result<()> {
        let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, around.now);
        let first = self
            .client
            .control(&[NmtMessage::Netspeed(Netspeed { rate: NETSPEED })])?;
        let _incoming = conn.on_datagram(&self.client.packet(&[first])?, around.now)?;
        out.push(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character: self.character,
            admission: self.admission,
            link: self.link,
            // Only for the log; nothing is sent there.
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            conn: Box::new(conn),
            out: around.udp_out.clone(),
        })));
        self.stage = Stage::Attached;
        Ok(())
    }

    /// Once the join is written and its own actors have channels: what a client sends then.
    fn finish_loading(
        &mut self,
        around: &Surroundings<'_>,
        id: PlayerId,
        placed: &InstancePlayer,
        bunches: &mut Vec<WireBunch>,
        out: &mut Vec<InstanceInput>,
    ) -> Result<()> {
        let Some(ids) = around
            .instance
            .udp_session(id)
            .filter(|session| session.is_joined())
            .and_then(|session| session.actor_ids())
        else {
            return Ok(());
        };
        let (Some(controller_channel), Some(pawn_channel)) = (
            self.client.channel_of(ids.controller.0),
            self.client.channel_of(ids.pawn.0),
        ) else {
            return Ok(());
        };
        self.pawn_channel = pawn_channel;
        bunches.push(self.client.call(
            controller_channel,
            &MMO_PLAYER_CONTROLLER_C,
            &controller::ServerAcknowledgePossessionParams {
                p: Some(ObjectRef::new(ids.pawn.0)),
            },
        )?);
        bunches.push(self.client.call(
            controller_channel,
            &MMO_PLAYER_CONTROLLER_C,
            &controller::AuthorizeEnterGameParams {},
        )?);
        let actor_id = placed.player.actor_id.get();
        let selector = 0;
        self.send(
            out,
            TcpMessage::ActorSelfCompactRequest(ActorSelfCompactRequest { selector, actor_id }),
        );
        self.send(
            out,
            TcpMessage::ActorSelfFullRequest(ActorSelfFullRequest { selector, actor_id }),
        );
        self.send(
            out,
            TcpMessage::ActorSelfSetupComplete(ActorSelfSetupComplete { selector, actor_id }),
        );
        self.stage = Stage::Playing;
        self.looks = true;
        Ok(())
    }

    fn play(
        &mut self,
        around: &Surroundings<'_>,
        id: PlayerId,
        placed: &InstancePlayer,
        bunches: &mut Vec<WireBunch>,
        out: &mut Vec<InstanceInput>,
    ) -> Result<()> {
        self.look_around(around, placed, out);
        if due(&mut self.next_ping, PING, around.elapsed) {
            self.send(
                out,
                TcpMessage::PingKeepalive(PingKeepalive {
                    qpc_ticks: u64::try_from(around.elapsed.as_micros()).unwrap_or(u64::MAX),
                }),
            );
        }
        if !around.acting {
            return Ok(());
        }
        let since = *self.acting.get_or_insert_with(|| {
            for next in [
                &mut self.next_move,
                &mut self.next_swing,
                &mut self.next_bolt,
                &mut self.next_sweep,
            ] {
                *next = next.saturating_add(around.elapsed);
            }
            around.elapsed
        });
        if matches!(placed.player.unit.life, Life::Dead { .. }) {
            return Ok(());
        }
        let walking = around.elapsed.saturating_sub(since);
        if self.walks && due(&mut self.next_move, around.move_interval, around.elapsed) {
            let state = movement(self.home, walking, around.elapsed);
            self.send(out, TcpMessage::PositionSmoothsyncState(state));
        }
        self.fight(around, placed, out);
        if around.behaviour.loots {
            self.loot(around, id, bunches)?;
        }
        Ok(())
    }

    /// Asks for the records of the actors that came into view, as the client does when their channels
    /// open.
    fn look_around(
        &mut self,
        around: &Surroundings<'_>,
        placed: &InstancePlayer,
        out: &mut Vec<InstanceInput>,
    ) {
        if std::mem::take(&mut self.looks) {
            let visible: HashSet<UnitRef> = placed.visible().iter().collect();
            // In the order of the visible set, so that two runs ask alike.
            for unit in placed.visible().iter() {
                if !self.known.contains(&unit)
                    && let Some(actor_id) = actor_id_of(around, unit)
                {
                    self.asks.push(actor_id);
                }
            }
            self.known = visible;
        }
        if self.asks.is_empty() {
            return;
        }
        let count = self.asks.len().min(ASK_AT_ONCE);
        let entries = self
            .asks
            .drain(..count)
            .map(|actor_id| ActorListRequestEntries {
                // The client's own pointer, which the server ignores.
                cached_actor_ptr: 0,
                actor_id,
            })
            .collect();
        self.send(
            out,
            TcpMessage::ActorListRequest(ActorListRequest { entries }),
        );
    }

    fn fight(
        &mut self,
        around: &Surroundings<'_>,
        placed: &InstancePlayer,
        out: &mut Vec<InstanceInput>,
    ) {
        let what = around.behaviour;
        let elapsed = around.elapsed;
        let swings = what.attacks && elapsed >= self.next_swing;
        let bolts = what.bolt.filter(|_| elapsed >= self.next_bolt);
        let sweeps = what.sweeps && elapsed >= self.next_sweep;
        if !swings && bolts.is_none() && !sweeps {
            return;
        }
        let Some(target) = self.target(around, placed) else {
            return;
        };
        if swings && target.distance_cm <= SWING_REACH_CM {
            self.next_swing = elapsed.saturating_add(SWING);
            self.send(
                out,
                TcpMessage::BasicAttackRequest(BasicAttackRequest {
                    // As every captured request has it.
                    request_flag: 1,
                    target_registry: target.registry,
                    target_actor_id: target.actor_id,
                }),
            );
        }
        if let Some(skill) = bolts
            && target.distance_cm <= BOLT_REACH_CM
        {
            self.next_bolt = elapsed.saturating_add(BOLT_COOLDOWN);
            self.send(out, cast(skill.id(self.class), &target));
        }
        if sweeps && target.distance_cm <= SWING_REACH_CM {
            self.next_sweep = elapsed.saturating_add(SWEEP_COOLDOWN);
            self.send(out, cast(Skill::Sweep.id(self.class), &target));
        }
    }

    /// Its enemy in a war, else the nearest living monster in view.
    fn target(&self, around: &Surroundings<'_>, placed: &InstancePlayer) -> Option<Target> {
        let here = placed.player.unit.position;
        if let Some(enemy) = self.enemy {
            let id = around.instance.player_id(enemy)?;
            let other = around.instance.player(id)?;
            if !placed.visible().contains(UnitRef::Player(id))
                || matches!(other.player.unit.life, Life::Dead { .. })
            {
                return None;
            }
            return Some(Target {
                registry: ReplicationType::PlayerRep,
                actor_id: other.player.actor_id.get(),
                distance_cm: here.distance(other.player.unit.position),
            });
        }
        placed
            .visible()
            .iter()
            .filter_map(|unit| match unit {
                UnitRef::Npc(key) => around.instance.npc(key).filter(|npc| npc.is_alive()),
                _ => None,
            })
            .map(|npc| Target {
                registry: ReplicationType::AiRep,
                actor_id: npc.actor_id.get(),
                distance_cm: here.distance(npc.unit.position),
            })
            .min_by(|a, b| {
                a.distance_cm
                    .total_cmp(&b.distance_cm)
                    .then(a.actor_id.cmp(&b.actor_id))
            })
    }

    /// Opens the oldest box it owns, takes the gold, then the item.
    fn loot(
        &mut self,
        around: &Surroundings<'_>,
        id: PlayerId,
        bunches: &mut Vec<WireBunch>,
    ) -> Result<()> {
        if around.elapsed < self.next_loot {
            return Ok(());
        }
        let looting = match self.looting {
            Some(looting) => looting,
            None => {
                let owned = around.boxes.get(&id).map_or(&[][..], Vec::as_slice);
                // A box that is gone is forgotten, so the set stays small.
                self.looted.retain(|guid| owned.contains(guid));
                let Some(&net_guid) = owned.iter().find(|guid| !self.looted.contains(guid)) else {
                    return Ok(());
                };
                Looting { net_guid, step: 0 }
            }
        };
        let class = &MODULAR_PLAYER_CHARACTER_C;
        let take = |slot| pawn::LootItemParams { slot: Some(slot) };
        bunches.push(match looting.step {
            0 => self.client.call(
                self.pawn_channel,
                class,
                &pawn::TryToLootBoxParams {
                    target_box: Some(ObjectRef::new(looting.net_guid)),
                },
            )?,
            1 => self.client.call(self.pawn_channel, class, &take(0))?,
            _ => self.client.call(self.pawn_channel, class, &take(1))?,
        });
        self.looting = if looting.step < 2 {
            Some(Looting {
                step: looting.step.saturating_add(1),
                ..looting
            })
        } else {
            self.looted.insert(looting.net_guid);
            None
        };
        self.next_loot = around.elapsed.saturating_add(LOOT_STEP);
        Ok(())
    }

    fn send(&self, out: &mut Vec<InstanceInput>, msg: TcpMessage) {
        out.push(InstanceInput::Tcp {
            character: self.character,
            admission: self.admission,
            msg,
        });
    }
}

/// The actor id a client asks for when `unit` comes into view.
fn actor_id_of(around: &Surroundings<'_>, unit: UnitRef) -> Option<u64> {
    match unit {
        UnitRef::Player(id) => around.instance.player(id).map(|p| p.player.actor_id.get()),
        UnitRef::Npc(key) => around.instance.npc(key).map(|npc| npc.actor_id.get()),
        UnitRef::Level(index) => {
            let index = u64::try_from(index.get()).ok()?;
            around.first_level_npc.checked_add(index)
        }
        // A box has no record of its own on TCP.
        UnitRef::LootBox(_) => None,
        // Nor a pet: it comes as an actor of its own (Phase 4 Task 13).
        UnitRef::Pet(_) => None,
        // Nor a hired merchant: an actor of its own too (Phase 6 Task 17).
        UnitRef::Merchant(_) => None,
    }
}
