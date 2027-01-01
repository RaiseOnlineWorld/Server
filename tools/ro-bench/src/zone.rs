//! One simulated instance with its players: the real [`Instance`], ticked by hand on a hand-moved
//! clock, a World with accounts and characters in memory, and the other end of every queue the
//! instance writes. The tick is timed; what the tool does between two ticks is not.

use crate::character::{new_character, warrior};
use crate::clock::PartClock;
use crate::content::{ZONE, content};
use crate::memory::heap_blocks;
use crate::player::{SimPlayer, Surroundings};
use crate::report::{Happened, ZoneReport, nanos};
use crate::scenario::{MOST_MONSTERS, Place, Rates, ZonePlan, player_home, walk};
use crate::tally::Tally;
use anyhow::{Context, Result, anyhow, bail};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use ro_db::{AccountRepo, CharacterRepo, MemAccountRepo, MemCharacterRepo, PasswordHash};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle, InstanceId,
    InstanceInput, ItemDeps, OpenBudget, PlayerJoin, WorldNotifier,
};
use ro_game::interest::InterestConfig;
use ro_game::item::CountingSerials;
use ro_game::movement::{MovementConfig, SpeedCheckConfig};
use ro_game::nav::AlwaysWalkable;
use ro_game::npc::NpcConfig;
use ro_game::persist::{JobKind, PersistHandle, PersistJob};
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{Life, PlayerId};
use ro_game::world::{
    ChannelKey, ChannelNo, ChannelOpen, EndpointId, NoTransfers, SaveCommitted, SessionAccount,
    WorldConfig, WorldDeps, WorldHandle, spawn_world,
};
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, TcpSessionDeps, UdpLinkId};
use ro_net_tcp::{
    FRAME_OVERHEAD, Framing, OutboundTcp, TcpLimits, TcpSender, should_compress, wrap_compressed,
};
use ro_protocol::matrix;
use ro_protocol::wire_dump::WireDump;
use ro_util::{Clock, Gold, ManualClock};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// The tick rate of the server (`tick_hz`, `config/production.toml`).
pub const TICK_HZ: u32 = 30;
/// The tick period, also the budget of a tick.
pub const PERIOD: Duration = Duration::from_nanos(1_000_000_000 / TICK_HZ as u64);
/// `[instance] inbound_capacity`, `config/production.toml`.
const INBOUND: usize = 4096;
/// The outbound UDP queue holds any crowd's tick: production's is 4,096 for a whole endpoint, whose
/// socket task empties it at the same time; here it is emptied after the tick, and the report tells how
/// far it filled.
const UDP_OUT: usize = 1 << 18;
/// `[persistence] queue_capacity`, `config/production.toml`.
const PERSIST: usize = 4096;
/// `[persistence] save_interval_s`, `config/production.toml`.
const SAVE_INTERVAL: Duration = Duration::from_secs(60);
/// `[instance] npc_actor_ids`, `config/production.toml`.
const LEVEL_NPC_IDS: ActorIdRange = ActorIdRange {
    first: 257,
    last: 1023,
};
/// `[instance] spawned_actor_ids`, `config/production.toml`.
const SPAWNED_IDS: ActorIdRange = ActorIdRange {
    first: 1024,
    last: 4095,
};
/// `[instance] player_actor_ids`, `config/production.toml`.
const PLAYER_IDS: ActorIdRange = ActorIdRange {
    first: 4096,
    last: 2_147_483_647,
};
/// The one endpoint of the zone's World.
const ENDPOINT: EndpointId = EndpointId(1);
/// The wall clock at the start, Unix milliseconds (any fixed time serves).
pub const START_UNIX_MS: i64 = 1_796_000_000_000;
/// The first item serial a pick-up takes.
const FIRST_SERIAL: i64 = 1_000_000;
/// A well-formed Argon2id string that hashes nothing: nobody logs in with a password here.
const NO_PASSWORD: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU";

fn non_zero(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap_or(NonZeroUsize::MIN)
}

/// `[interest]` of `config/production.toml`; the simulated level has no chat area, whose classes the
/// file also names.
fn interest() -> InterestTuning {
    InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: 6,
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms: 5000,
        join_classes: Vec::new(),
    }
}

/// One simulated instance.
pub struct Zone {
    plan: ZonePlan,
    /// How many players it is laid out for.
    seats: usize,
    clock: Arc<ManualClock>,
    began: Instant,
    rates: Rates,
    rng: StdRng,
    world: WorldHandle,
    accounts: Arc<MemAccountRepo>,
    characters: Arc<MemCharacterRepo>,
    instance: Instance,
    probe: Arc<PartClock>,
    inbound: mpsc::Sender<InstanceInput>,
    jobs: mpsc::Receiver<PersistJob>,
    udp_out: mpsc::Sender<OutboundDatagram>,
    udp_in: mpsc::Receiver<OutboundDatagram>,
    players: Vec<SimPlayer>,
    /// Datagrams each player got in this tick (kept for its allocation).
    got: Vec<usize>,
    acting: bool,
    measuring: bool,
    tally: Tally,
}

impl Zone {
    /// An instance laid out for `seats` players, without any yet. `clock` is moved by the caller.
    ///
    /// # Errors
    /// Content, zone or interest management the server refuses.
    pub async fn new(
        plan: ZonePlan,
        seats: usize,
        number: u32,
        seed: u64,
        rates: Rates,
        clock: Arc<ManualClock>,
    ) -> Result<Self> {
        let mut rng = StdRng::seed_from_u64(seed);
        let content = Arc::new(content(&plan, seats)?);
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let world = spawn_world(
            WorldConfig {
                credential_ttl_ms: 60_000,
                session_ttl_s: 7_200,
                instance_capacity: u32::try_from(seats)?,
                queue_capacity: non_zero(1024),
            },
            WorldDeps {
                clock: clock.clone() as Arc<dyn Clock>,
                rng: Box::new(StdRng::seed_from_u64(rng.next_u64())),
                characters: characters.clone(),
            },
        )
        .handle;
        let (persist, jobs) = PersistHandle::unattached(non_zero(PERSIST));
        let (inbound, rx) = mpsc::channel(INBOUND);
        // The supervisor's channel: nobody supervises an instance ticked by hand.
        let (closed, _) = mpsc::channel(1);
        let mut items = ItemDeps::new(Gold(2_100_000_000));
        items.serials = Some(Box::new(CountingSerials::starting_at(FIRST_SERIAL)));
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(TICK_HZ).unwrap_or(NonZeroU32::MIN),
                inbound_capacity: non_zero(INBOUND),
                player_actor_ids: PLAYER_IDS,
            },
            clock: clock.clone() as Arc<dyn Clock>,
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(closed),
            session: TcpSessionDeps {
                content: Arc::clone(&content),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: MovementConfig::default(),
                wire: WireDump::off(),
                transfers: Arc::new(NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: SAVE_INTERVAL,
            rng: Box::new(StdRng::seed_from_u64(rng.next_u64())),
            items,
        };
        let channel = ChannelNo::FIRST;
        let def = InstanceDef {
            name: format!("{} {number}", plan.name),
            zone: ZONE,
            channel: channel.get(),
        };
        let setup = ZoneSetup::from_content(
            &content,
            ZONE,
            u32::from(channel.get()),
            None,
            LEVEL_NPC_IDS,
            SPAWNED_IDS,
        )?;
        let radii = interest().setup(setup.level_classes())?;
        let began = clock.now();
        let mut instance = Instance::new(InstanceId(number), def, deps, rx);
        instance.set_zone(setup)?;
        instance.set_interest(radii)?;
        if plan.monsters(seats) > 0 {
            let most = u32::try_from(MOST_MONSTERS)?;
            instance.populate_zone_npcs(NpcConfig {
                max_per_instance: NonZeroU32::new(most).unwrap_or(NonZeroU32::MIN),
            });
        }
        let probe = Arc::new(PartClock::default());
        instance.set_tick_probe(probe.clone());
        let open = ChannelOpen::new(
            ChannelKey::new(ZONE, channel),
            plan.name,
            ENDPOINT,
            InstanceHandle {
                id: InstanceId(number),
                tx: inbound.clone(),
            },
        )
        .context("the zone has no wire number")?;
        world.open_channel(open).await?;
        let (udp_out, udp_in) = mpsc::channel(UDP_OUT);
        Ok(Self {
            plan,
            seats,
            clock,
            began,
            rates,
            rng,
            world,
            accounts,
            characters,
            instance,
            probe,
            inbound,
            jobs,
            udp_out,
            udp_in,
            players: Vec::with_capacity(seats),
            got: Vec::new(),
            acting: false,
            measuring: false,
            tally: Tally::default(),
        })
    }

    /// The simulated time since the zone began.
    pub fn elapsed(&self) -> Duration {
        self.clock.now().saturating_duration_since(self.began)
    }

    /// Players that logged in so far.
    pub fn logged_in(&self) -> usize {
        self.players.len()
    }

    /// Whether everybody that logged in is in the world and sees what is around it, and the monsters
    /// have spawned.
    pub fn is_settled(&self) -> bool {
        self.players.iter().all(SimPlayer::is_playing)
            && self
                .instance
                .players()
                .all(|(_, placed)| placed.is_view_ready() && placed.pending_appears().is_empty())
            && self.instance.npcs().len() >= self.plan.monsters(self.seats)
    }

    /// From now on the players walk, fight and loot.
    pub fn start_acting(&mut self) {
        self.acting = true;
    }

    /// From now on everything is counted.
    pub fn start_measuring(&mut self) {
        self.measuring = true;
        self.tally = Tally::default();
        for player in &mut self.players {
            player.received_bytes = 0;
        }
    }

    /// Logs one more player in the way the login service and the zone's TCP endpoint do: an account, a
    /// character, World's session, selection and admission, then the join with the connection's queue.
    ///
    /// # Errors
    /// A login World refuses, or a full inbound queue.
    pub async fn log_in(&mut self) -> Result<()> {
        let n = self.players.len();
        if n >= self.seats {
            bail!("the zone is laid out for {} players", self.seats);
        }
        let home = player_home(&self.plan, n, self.seats);
        let second_nation = self.plan.place == Place::War && !n.is_multiple_of(2);
        let hash = PasswordHash::new(NO_PASSWORD).map_err(|e| anyhow!("password hash: {e}"))?;
        let account = self.accounts.create(&format!("bench{n:05}"), &hash).await?;
        // It starts where its circle begins, so its first step is no jump.
        let mut new = new_character(n, second_nation);
        new.account = account.id;
        new.position = walk(home, Duration::ZERO);
        let character = self.characters.create(&new).await?.id;
        let key = self
            .world
            .open_session(SessionAccount::from(&account))
            .await?;
        self.world.select(account.id, &key, character).await?;
        let admission = self
            .world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character)
            .await?;
        let admission_id = admission.admission;
        // The queue of a real connection, with its configured length; the tool is its reader.
        let (tcp_out, tcp) = TcpSender::unattached(TcpLimits::default().outbound_queue);
        self.inbound
            .try_send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
                admission,
                session_key: key,
                tcp_out,
            })))
            .map_err(|_| anyhow!("the inbound queue refused a join"))?;
        // Every player's deadlines fall somewhere into their first period.
        let shares: [u32; 5] = std::array::from_fn(|_| self.rng.next_u32());
        let mut shares = shares.into_iter();
        let within = |period: Duration| {
            let share = shares.next().unwrap_or(0) % 1000;
            (period / 1000).saturating_mul(share)
        };
        let link = UdpLinkId(u64::try_from(n)?);
        let (_, _, class) = warrior(second_nation);
        let mut player = SimPlayer::new(character, admission_id, link, home, class, tcp, within);
        let standing = self.plan.behaviour.standing_every;
        player.walks = standing == 0 || !n.is_multiple_of(standing);
        if self.plan.place == Place::War {
            self.pair_up(n, &mut player);
        }
        self.players.push(player);
        Ok(())
    }

    /// The two of a pair are each other's enemy; the second one makes them so.
    fn pair_up(&mut self, n: usize, player: &mut SimPlayer) {
        if n.is_multiple_of(2) {
            return;
        }
        if let Some(first) = self.players.last_mut() {
            first.enemy = Some(player.character);
            player.enemy = Some(first.character);
        }
    }

    /// The players act, the instance ticks once, and everything it wrote is taken and acknowledged.
    /// The caller moved the clock before.
    ///
    /// # Errors
    /// A packet either side cannot read or write.
    pub fn tick(&mut self) -> Result<()> {
        self.act()?;
        let waiting = INBOUND.saturating_sub(self.inbound.capacity());
        let now = self.clock.now();
        let blocks = heap_blocks();
        self.probe.begin();
        self.instance.tick(now);
        let times = self.probe.end();
        let blocks = blocks
            .zip(heap_blocks())
            .map(|(before, after)| after.saturating_sub(before));
        if self.measuring {
            self.tally.tick(&times, waiting, blocks);
        }
        self.take_datagrams()?;
        self.take_messages()?;
        self.answer_jobs();
        Ok(())
    }

    fn act(&mut self) -> Result<()> {
        let mut boxes: HashMap<PlayerId, Vec<u64>> = HashMap::new();
        if self.plan.behaviour.loots {
            for (_, bx) in self.instance.loot_boxes() {
                if let Some(owner) = bx.owner {
                    boxes.entry(owner).or_default().push(bx.net_guid.0);
                }
            }
        }
        let around = Surroundings {
            instance: &self.instance,
            now: self.clock.now(),
            elapsed: self.clock.now().saturating_duration_since(self.began),
            acting: self.acting,
            behaviour: &self.plan.behaviour,
            move_interval: self.rates.move_interval(),
            boxes: &boxes,
            udp_out: &self.udp_out,
            first_level_npc: LEVEL_NPC_IDS.first,
        };
        let mut inputs = Vec::new();
        for player in &mut self.players {
            player.act(&around, &mut inputs)?;
        }
        for input in inputs {
            if self.inbound.try_send(input).is_err() {
                self.tally.refused_inputs = self.tally.refused_inputs.saturating_add(1);
            }
        }
        Ok(())
    }

    /// Takes the UDP queue. Afterwards no connection may have more in flight than it was just sent: the
    /// acknowledgement of everything older went in before the tick.
    fn take_datagrams(&mut self) -> Result<()> {
        self.got.clear();
        self.got.resize(self.players.len(), 0);
        let mut queued = 0_usize;
        while let Ok(outbound) = self.udp_in.try_recv() {
            let (link, bytes) = match outbound {
                OutboundDatagram::Send { link, bytes } => (link, bytes),
                OutboundDatagram::Close { .. } => {
                    self.tally.closed = self.tally.closed.saturating_add(1);
                    continue;
                }
                // The tool sends no latency marks: it times the ticks itself.
                OutboundDatagram::ShortTimeout { .. } | OutboundDatagram::LatencyMark { .. } => {
                    continue;
                }
            };
            queued = queued.saturating_add(1);
            let at = usize::try_from(link.0)?;
            let Some(player) = self.players.get_mut(at) else {
                bail!("a datagram for link {at}, which nobody has");
            };
            if let Some(got) = self.got.get_mut(at) {
                *got = got.saturating_add(1);
            }
            player.received(&bytes);
            let (kinds, measuring) = (&mut self.tally.udp, self.measuring);
            let mut opened = false;
            player.client.receive(&bytes, |kind, bits| {
                opened |= kind == crate::client::BunchKind::Open;
                if measuring {
                    let sum = kinds.entry(kind.as_str()).or_default();
                    sum.bunches = sum.bunches.saturating_add(1);
                    let bits = u64::try_from(bits).unwrap_or(u64::MAX);
                    sum.bits = sum.bits.saturating_add(bits);
                }
            })?;
            player.looks |= opened;
            if self.measuring {
                self.tally.datagrams = self.tally.datagrams.saturating_add(1);
                let len = u64::try_from(bytes.len())?;
                self.tally.datagram_bytes = self.tally.datagram_bytes.saturating_add(len);
            }
        }
        if !self.measuring {
            return Ok(());
        }
        self.tally.peaks.udp_queue = self.tally.peaks.udp_queue.max(queued);
        for (player, &got) in self.players.iter().zip(&self.got) {
            let in_flight = self
                .instance
                .player_id(player.character)
                .and_then(|id| self.instance.udp_session(id))
                .map_or(0, |session| session.packets_in_flight());
            self.tally.peaks.packets_in_flight = self.tally.peaks.packets_in_flight.max(in_flight);
            if in_flight > got {
                self.tally.stalls = self.tally.stalls.saturating_add(1);
            }
        }
        Ok(())
    }

    /// Takes the TCP queues and does the encoding a connection's writer task does, timed per kind.
    fn take_messages(&mut self) -> Result<()> {
        let mut payload = Vec::new();
        for player in &mut self.players {
            let queued = player.tcp.len();
            while let Ok(item) = player.tcp.try_recv() {
                let (msg, framing) = match item {
                    OutboundTcp::Message { msg, framing } => (msg, framing),
                    OutboundTcp::Close => {
                        self.tally.closed = self.tally.closed.saturating_add(1);
                        continue;
                    }
                };
                let started = Instant::now();
                payload.clear();
                msg.encode(&mut payload)?;
                let compressed = if framing == Framing::Compressed && should_compress(payload.len())
                {
                    Some(wrap_compressed(&payload)?)
                } else {
                    None
                };
                let took = started.elapsed();
                let body: &[u8] = match &compressed {
                    Some(frame) => &frame.payload,
                    None => &payload,
                };
                player.received(body);
                if self.measuring {
                    let kind = matrix::tcp_record(&msg)
                        .map_or("tcp message without a matrix record", |r| r.id);
                    let sum = self.tally.tcp.entry(kind).or_default();
                    sum.messages = sum.messages.saturating_add(1);
                    let bytes = u64::try_from(body.len().saturating_add(FRAME_OVERHEAD))?;
                    sum.bytes = sum.bytes.saturating_add(bytes);
                    sum.encode_ns = sum.encode_ns.saturating_add(nanos(took));
                }
            }
            if self.measuring {
                self.tally.peaks.tcp_queue = self.tally.peaks.tcp_queue.max(queued);
            }
        }
        Ok(())
    }

    /// Answers what the instance wants written as a database that commits at once would. The time of
    /// the writes is `save_storm`'s.
    fn answer_jobs(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            match job.kind() {
                // A social payment is an item transaction with the change of a service (Phase 6 Task 4).
                JobKind::ItemTxn | JobKind::Social => {
                    self.tally.item_transactions = self.tally.item_transactions.saturating_add(1);
                }
                JobKind::Snapshot | JobKind::FinalSave => {
                    self.tally.saves = self.tally.saves.saturating_add(1);
                }
                JobKind::Quest | JobKind::Barrier => {}
            }
            // An answer nobody waits for any more is dropped.
            match job {
                PersistJob::Snapshot(_) => {}
                PersistJob::NoticedSnapshot { committed, .. } => {
                    let _ = committed.send(ro_db::SaveReport::default());
                }
                PersistJob::FinalSave { done, .. } => {
                    let _ = done.send(SaveCommitted::Saved);
                }
                PersistJob::ItemTxn(job) => {
                    let _ = job.done.send(Ok(()));
                }
                PersistJob::Trade(job) => {
                    let _ = job.done.send(Ok(()));
                }
                PersistJob::Quest(job) => {
                    let _ = job.done.send(Ok(()));
                }
                PersistJob::Social(job) => {
                    let _ = job.done.send(Ok(()));
                }
                PersistJob::Barrier { done, .. } => {
                    let _ = done.send(());
                }
                PersistJob::DetachedPoints { done, .. } => {
                    let _ = done.send(SaveCommitted::Saved);
                }
            }
        }
    }

    /// What was measured, under the name `zone`.
    pub fn report(self, zone: String) -> ZoneReport {
        let happened = self.happened();
        let mut hash = DefaultHasher::new();
        let mut received = 0_u64;
        for player in &self.players {
            player.hash.finish().hash(&mut hash);
            received = received.saturating_add(player.received_bytes);
        }
        self.tally.report(zone, happened, received, hash.finish())
    }

    fn happened(&self) -> Happened {
        let players = self.instance.player_count();
        let (mut seen, mut hurt_players, mut dead_players) = (0_usize, 0_usize, 0_usize);
        for (_, placed) in self.instance.players() {
            seen = seen.saturating_add(placed.visible().len());
            let unit = &placed.player.unit;
            if unit.health < unit.max_health {
                hurt_players = hurt_players.saturating_add(1);
            }
            if matches!(unit.life, Life::Dead { .. }) {
                dead_players = dead_players.saturating_add(1);
            }
        }
        Happened {
            players,
            monsters: self
                .instance
                .npcs()
                .iter()
                .filter(|(_, npc)| npc.is_alive())
                .count(),
            mean_visible: u64::try_from(seen / players.max(1)).unwrap_or(u64::MAX),
            hurt_players,
            dead_players,
            item_transactions: self.tally.item_transactions,
            saves: self.tally.saves,
            players_without_output: self
                .players
                .iter()
                .filter(|p| p.received_bytes == 0)
                .count(),
            reliable_stalls: self.tally.stalls,
            refused_inputs: self.tally.refused_inputs,
            closed_connections: self.tally.closed,
        }
    }
}
