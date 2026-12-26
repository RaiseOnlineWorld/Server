//! One character in one instance, with World, the writer and the repositories of `ro-db` in memory: the
//! character enters as the zone endpoint delivers it, and a relog goes through the final save, World's
//! barrier and a new load. The instance is ticked by hand; time is a `ManualClock`.

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use jiff::Timestamp;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::{
    CharacterClass, Content, ItemDef, LevelActor, Nation, Placement, PlayerClass, Quest, Race,
    Rotation,
};
use ro_db::{
    AccountPremium, AccountPremiumSave, AccountRepo, AccountRow, Appearance, CharacterRepo,
    MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter, PasswordHash, QuestRow,
    SKILL_POINT_COLUMNS, StartGrant, StartItem,
};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle, InstanceId,
    InstanceInput, ItemDeps, LeaveReason, PlayerJoin, WorldNotifier,
};
use ro_game::item::CountingSerials;
use ro_game::movement::{MovementConfig, SpeedCheckConfig};
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::{PersistConfig, spawn_writer};
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::PlayerId;
use ro_game::world::{
    AdmissionId, ChannelKey, ChannelNo, ChannelOpen, EndpointId, SessionAccount, WorldConfig,
    WorldDeps, WorldHandle, spawn_world,
};
use ro_game::zone::TcpSessionDeps;
use ro_game::zone::level_actors::LevelActorSetup;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_tcp::{CipherKey, Frame, FrameCodec, FrameType, TcpConn, TcpLimits, TcpSender};
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_script::ScriptDesk;
use ro_util::{CharacterId, Clock, ItemId, ManualClock, NpcId, ZoneId};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;
use tokio_util::codec::{Decoder, Encoder};

use crate::content::{GIVER, RECEIVER};

const DORION: ZoneId = ZoneId(7000);
const ENDPOINT: EndpointId = EndpointId(1);
const QUEUE: usize = 64;
/// The character stands here, 3 m from each of the two NPCs.
const PLACE: Vec3 = Vec3::ZERO;
const GIVER_NAME: &str = "TestGiver";
const RECEIVER_NAME: &str = "TestReceiver";
/// `ELogTimingProcessSourceType` Inventory and Equipment.
const INVENTORY: i16 = 2;
const EQUIPMENT: i16 = 3;
/// Ticks within which whatever was asked must have happened; the writer and World run between them.
const TICKS: usize = 400;

/// Who the character is.
pub struct Who<'a> {
    pub nation: Nation,
    pub family: CharacterClass,
    /// It gets the level, points, premium and equipment this quest asks for.
    pub quest: &'a Quest,
    /// Items in the bag, each with its amount.
    pub items: &'a [(ItemId, u32)],
    /// Finished quests.
    pub finished: &'a [QuestRow],
    pub zone: ZoneId,
    pub start_ms: i64,
}

pub struct Stay {
    pub instance: Instance,
    pub clock: Arc<ManualClock>,
    pub characters: Arc<MemCharacterRepo>,
    pub character: CharacterId,
    account: AccountRow,
    world: WorldHandle,
    inbound: mpsc::Sender<InstanceInput>,
    now: Option<(AdmissionId, PlayerId)>,
    /// The client end of the connection, which must stay open.
    client: Option<DuplexStream>,
}

fn race_and_class(nation: Nation, family: CharacterClass) -> (Race, PlayerClass) {
    match (nation, family) {
        (Nation::Elmorad, CharacterClass::Rogue) => {
            (Race::HumanRogueMale, PlayerClass::ProteanBountyHunter)
        }
        (Nation::Elmorad, CharacterClass::Mage) => {
            (Race::HumanMageMale, PlayerClass::ProteanArchmage)
        }
        (Nation::Elmorad, CharacterClass::Priest) => {
            (Race::HumanPriestMale, PlayerClass::ProteanPaladin)
        }
        (Nation::Elmorad, _) => (Race::HumanWarriorMale, PlayerClass::ProteanKnight),
        (_, CharacterClass::Rogue) => (Race::OrcRogueMale, PlayerClass::BountyHunter),
        (_, CharacterClass::Mage) => (Race::OrcMageMale, PlayerClass::Archmage),
        (_, CharacterClass::Priest) => (Race::OrcPriestMale, PlayerClass::Paladin),
        (_, _) => (Race::OrcWarriorMale, PlayerClass::Warlord),
    }
}

/// The items as full stacks from the first slot on, and the first item of each equipment requirement worn.
fn start_items(who: &Who<'_>, content: &Content) -> Result<Vec<StartItem>, String> {
    let mut places: Vec<(ItemId, i16, i32, u32)> = Vec::new();
    let mut slot = 0;
    for (item, amount) in who.items {
        let most = content.items.get(*item).and_then(ItemDef::stack_limit);
        let most = most.unwrap_or(1);
        let mut left = *amount;
        while left > 0 {
            let count = left.min(most);
            places.push((*item, INVENTORY, slot, count));
            slot += 1;
            left -= count;
        }
    }
    for requirement in &who.quest.conditions.equipment {
        let (slot, item) = requirement.any_of.first().ok_or("an empty requirement")?;
        places.push((*item, EQUIPMENT, i32::from(*slot), 1));
    }
    (1_i64..)
        .zip(places)
        .map(|(serial, (item, container, slot_number, amount))| {
            let def = content.items.get(item);
            let def = def.ok_or(format!("item {} does not exist", item.0))?;
            Ok(StartItem {
                serial,
                item_id: item.0,
                container,
                slot_number,
                amount: i32::try_from(amount).unwrap(),
                duration: def.item.duration,
                item_flag: 0,
                expiration_hours: None,
            })
        })
        .collect()
}

/// A level with the two NPCs alone, as the zone `zone`: its own default level, whose quest areas the instance reads
/// (Phase 4 audit C-7: the level the instance runs), with Dorion's other parts. Which level the character stands in
/// changes nothing else for a quest.
fn setup(content: &Content, zone: ZoneId) -> ZoneSetup {
    let ids = |first, last| ActorIdRange { first, last };
    let (placed, spawned) = (ids(1, 999), ids(20_000, 29_999));
    let base = ZoneSetup::from_content(content, DORION, 1, None, placed, spawned).unwrap();
    let npc = |name: &str, npc: NpcId, at: Vec3| LevelActorSetup {
        is_spawned: false,
        presentation: None,
        blueprint_class: None,
        actor: LevelActor {
            actor_name: name.to_owned(),
            actor_class: udp::NPC_C.name.to_owned(),
            npc_id: Some(npc),
            placement: Some(Placement {
                location_cm: at,
                rotation: Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: 0.0,
                    roll_deg: 0.0,
                },
            }),
        },
        seed: Some(content.npcs.init_seed(npc).unwrap().clone()),
    };
    let level_path = content
        .zones
        .default_level(zone)
        .map_or_else(|| base.level_path.clone(), |level| level.level_path.clone());
    ZoneSetup {
        zone,
        level_path,
        level_actors: vec![
            npc(GIVER_NAME, GIVER, PLACE + Vec3::X * 300.0),
            npc(RECEIVER_NAME, RECEIVER, PLACE - Vec3::X * 300.0),
        ],
        ..base
    }
}

/// The object `names`, the package first, as a client writes it before the server has named it.
fn by_names(names: &[&str]) -> ObjectRef {
    let inside = |outer, name: &&str| ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH,
            path: Some(ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum: None,
            }),
        })),
    };
    names.iter().fold(ObjectRef::new(0), inside)
}

/// A server-side zone TCP connection after the cipher handshake, and its client end.
async fn connection(clock: Arc<ManualClock>) -> (TcpSender, DuplexStream) {
    let (server, mut client) = tokio::io::duplex(1 << 16);
    let conn = TcpConn::new(CipherKey::from_facts(), TcpLimits::default(), clock);
    let mut rng = StdRng::seed_from_u64(3);
    let accept = conn.accept(server, &mut rng);
    let handshake = async {
        let mut codec = FrameCodec::new(u16::MAX);
        let mut push = Vec::new();
        TcpMessage::LoginPush(ro_protocol::tcp::LoginPush {})
            .encode(&mut push)
            .unwrap();
        let mut wire = bytes::BytesMut::new();
        let frame = Frame {
            frame_type: FrameType::Cipher,
            payload: bytes::Bytes::from(push),
        };
        codec.encode(frame, &mut wire).unwrap();
        client.write_all(&wire).await.unwrap();
        let mut buf = bytes::BytesMut::new();
        while codec.decode(&mut buf).unwrap().is_none() {
            assert_ne!(client.read_buf(&mut buf).await.unwrap(), 0, "nonce frame");
        }
    };
    let ((), accepted) = tokio::join!(handshake, accept);
    let (_reader, writer) = accepted.unwrap();
    let sender = writer.sender();
    tokio::spawn(writer.run());
    (sender, client)
}

fn new_character(
    who: &Who<'_>,
    account: &AccountRow,
    content: &Content,
) -> Result<NewCharacter, String> {
    let (race, class) = race_and_class(who.nation, who.family);
    let conditions = &who.quest.conditions;
    let monthly = conditions.monthly_battle_points.minimum.unwrap_or(0);
    Ok(NewCharacter {
        account: account.id,
        name: "Runner".to_owned(),
        nation: i32::from(u8::from(who.nation)),
        race: i32::from(u8::from(race)),
        class: i32::from(u8::from(class)),
        level: level_for(who.quest),
        experience: 0,
        health: 100,
        mana: 100,
        // The load gives the points of the class and level where these do not fit (K184 (1)).
        strength: 50,
        stamina: 50,
        dexterity: 50,
        intelligence: 50,
        charisma: 50,
        stat_points: 0,
        skill_points: [0; SKILL_POINT_COLUMNS],
        zone_id: who.zone.0,
        position: PLACE,
        rotation_yaw: 0.0,
        appearance: Appearance {
            skin_color_index: 0,
            eye_index: 0,
            hair_index: 0,
            hair_color: 0,
            eye_color: 0,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 255,
            tattoo_color: 0,
            mask_scalar: 0,
            fade_distance: 0,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        start: StartGrant {
            loyalty: monthly,
            loyalty_monthly: monthly,
            action_points: conditions.action_points.minimum.unwrap_or(0),
            items: start_items(who, content)?,
            ..StartGrant::default()
        },
        guessed_fields: Vec::new(),
    })
}

fn level_for(quest: &Quest) -> i32 {
    quest.conditions.level.minimum.unwrap_or(1).max(1)
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Stay {
    /// The character of `who`, entered.
    pub async fn new(
        content: &Arc<Content>,
        scripts: &ScriptDesk,
        who: &Who<'_>,
    ) -> Result<Self, String> {
        let clock = Arc::new(ManualClock::new(who.start_ms));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let queue = NonZeroUsize::new(QUEUE).unwrap();
        let world = spawn_world(
            WorldConfig {
                credential_ttl_ms: 60_000,
                session_ttl_s: 7_200,
                instance_capacity: 10,
                queue_capacity: queue,
            },
            WorldDeps {
                clock: clock.clone() as Arc<dyn Clock>,
                rng: Box::new(StdRng::seed_from_u64(29)),
                characters: characters.clone(),
            },
        )
        .handle;
        let (persist, _writer) = spawn_writer(
            characters.clone(),
            characters.clone(),
            PersistConfig::default(),
            clock.clone() as Arc<dyn Clock>,
        );
        let (inbound, rx) = mpsc::channel(QUEUE);
        let (closed, _) = mpsc::channel(1);
        let mut items = ItemDeps::new(content.mechanics.gold_carry_cap());
        items.serials = Some(Box::new(CountingSerials::starting_at(1_000_000)));
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: queue,
                player_actor_ids: ActorIdRange {
                    first: 9_000,
                    last: 9_999,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(closed),
            session: TcpSessionDeps {
                content: Arc::clone(content),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: Arc::new(ro_game::world::NoTransfers),
                // The official server's zone, the default of `server_utc_offset_hours`.
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: Duration::from_secs(60),
            rng: Box::new(StdRng::seed_from_u64(25)),
            items,
        };
        let def = InstanceDef {
            name: "Quests 1".to_owned(),
            zone: who.zone,
            channel: 1,
        };
        let setup = setup(content, who.zone);
        let mut instance = Instance::new(InstanceId(1), def, deps, rx);
        instance.set_zone(setup).unwrap();
        instance.follow_quest_scripts(scripts.host().map_err(text)?);
        let handle = InstanceHandle {
            id: InstanceId(1),
            tx: inbound.clone(),
        };
        let channel = ChannelKey::new(who.zone, ChannelNo::FIRST);
        let open = ChannelOpen::new(channel, "Quests", ENDPOINT, handle).unwrap();
        world.open_channel(open).await.unwrap();

        let hash = PasswordHash::new(
            "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU",
        )
        .unwrap();
        let account = accounts.create("runner", &hash).await.unwrap();
        let new = new_character(who, &account, content)?;
        let character = characters.create(&new).await.map_err(text)?.id;
        for row in who.finished {
            characters.set_quest(character, row.clone());
        }
        if let Some(premium) = who.quest.conditions.premiums.first() {
            const YEAR_S: i64 = 365 * 86_400;
            let ends = Timestamp::from_second(who.start_ms / 1_000 + YEAR_S).unwrap();
            let save = AccountPremiumSave {
                rows: vec![AccountPremium {
                    premium_type: i16::from(u8::from(*premium)),
                    active_server: 0,
                    expires_at: ends,
                    is_active: true,
                }],
                removed: Vec::new(),
            };
            characters.set_premiums(account.id, &save);
        }
        let mut stay = Self {
            instance,
            clock,
            characters,
            character,
            account,
            world,
            inbound,
            now: None,
            client: None,
        };
        stay.enter().await?;
        Ok(stay)
    }

    pub async fn enter(&mut self) -> Result<(), String> {
        let session = SessionAccount::from(&self.account);
        let key = self.world.open_session(session).await.unwrap();
        let (account, character) = (self.account.id, self.character);
        self.world
            .select(account, &key, character)
            .await
            .map_err(text)?;
        // The final save opens World's barrier; a login that stays behind it fails here.
        let login = self
            .world
            .resolve_tcp_login(ENDPOINT, key.as_str(), character);
        let admission = tokio::time::timeout(Duration::from_secs(30), login)
            .await
            .map_err(|_| "the login stayed behind the barrier")?
            .map_err(text)?;
        let admitted = admission.admission;
        let (tcp_out, client) = connection(self.clock.clone()).await;
        self.client = Some(client);
        let join = PlayerJoin {
            admission,
            session_key: key,
            tcp_out,
        };
        let join = InstanceInput::PlayerJoin(Box::new(join));
        self.inbound.send(join).await.unwrap();
        self.instance.tick(self.clock.now());
        let id = self.instance.player_id(character);
        self.now = Some((
            admitted,
            id.ok_or("the instance did not take the character")?,
        ));
        Ok(())
    }

    pub async fn leave(&mut self) -> Result<(), String> {
        let (admission, _) = self.now.take().ok_or("nobody is in")?;
        let leave = InstanceInput::PlayerLeave {
            character: self.character,
            admission,
            reason: LeaveReason::Logout,
        };
        self.inbound.send(leave).await.unwrap();
        for _ in 0..TICKS {
            self.tick().await;
            if self.instance.player_count() == 0 {
                return Ok(());
            }
        }
        Err("the character never left".to_owned())
    }

    /// What World or the endpoint tells the instance, and the tick that takes it.
    pub async fn input(&mut self, input: InstanceInput) {
        self.inbound.send(input).await.unwrap();
        self.tick().await;
    }

    /// One tick, and a turn for the writer and World.
    pub async fn tick(&mut self) {
        self.instance.tick(self.clock.now());
        tokio::task::yield_now().await;
    }

    /// Ticks until `done` holds; `false` when it never did.
    pub async fn until(&mut self, done: impl Fn(&Player) -> bool) -> bool {
        for _ in 0..TICKS {
            if done(self.player()) {
                return true;
            }
            self.tick().await;
        }
        false
    }

    /// Ticks enough for a request to have its effect, if it has one.
    pub async fn settle(&mut self) {
        const ENOUGH: usize = 30;
        for _ in 0..ENOUGH {
            self.tick().await;
        }
    }

    pub fn id(&self) -> PlayerId {
        self.now.expect("the character is in").1
    }

    pub fn player(&self) -> &Player {
        &self.instance.player(self.id()).unwrap().player
    }

    pub fn player_mut(&mut self) -> &mut Player {
        let id = self.id();
        self.instance.player_mut(id).unwrap()
    }

    /// Ready to deal with an NPC: at its place, with the level and gear score `quest` asks for, and able to
    /// carry everything. How much a character can carry is not the question of these runs.
    pub fn prepare(&mut self, quest: &Quest) {
        let player = self.player_mut();
        player.unit.position = PLACE;
        player.level = level_for(quest);
        player.weight.maximum = 1_000_000_000;
        if let Some(score) = quest.conditions.gear_score.minimum {
            player.derived.gear.gear_score = score;
        }
    }

    /// The asset of `quest` as the client names it.
    pub fn asset(quest: &Quest) -> ObjectRef {
        let (package, name) = quest.asset_path.rsplit_once('.').unwrap();
        by_names(&[package, name])
    }

    /// The NPC [`GIVER`] or [`RECEIVER`] as the client names it: by its NetGUID, which is a dynamic one where the
    /// build spawns its NPCs (client 17.0.0, the served build since K272 (2)), so no path names it.
    pub fn npc(&self, npc: NpcId) -> ObjectRef {
        let name = if npc == GIVER {
            GIVER_NAME
        } else {
            RECEIVER_NAME
        };
        let guid = self
            .instance
            .zone()
            .and_then(|zone| zone.level_actor_guid(name))
            .expect("the NPC stands in the level");
        ObjectRef::new(guid.0)
    }

    /// The stored row of `quest`.
    pub fn row(&self, quest: &Quest) -> Option<QuestRow> {
        let mut rows = self.characters.quests(self.character).into_iter();
        rows.find(|row| row.quest == quest.id)
    }
}
