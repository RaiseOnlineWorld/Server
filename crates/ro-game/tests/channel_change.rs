//! The channel change in the instance (plan Phase 2 Task 28; K113 Q2, K121 U-8; R-06):
//! c2s 0x05/0x04 `channel_change_request` names the destination by its wire zone number. The
//! instance refuses an unknown channel or the player's own one (one Low `UnexpectedMessage`, no
//! message to the client) and asks World for the change of an open other channel: the zone
//! transfer of Task 27 with the strict channel (no fill-first) to the player's own zone. World's
//! refusal (full, cooldown, or its own same/unknown check) is only logged: no message to the client
//! is known. The admin route `channel` takes the same path through a GM order.
//!
//! World's side (the strict pick, the cooldown kept with the login session) is in `transfer.rs`;
//! the handoff with `TeleportUserSucces` and the final save at the kept position in
//! `udp_join.rs`; the channels' separate visibility in `visibility.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_game::gm::{GmAction, GmOrder, GmReply, GmTarget};
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::world::channel_change::ChannelChangeRefusal;
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelRules, TransferAnswer,
    TransferKind, TransferPort, TransferRefusal, TransferRequest,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::ChannelChangeRequest;
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Clock, ZoneId};
use std::sync::{Arc, Mutex};

/// A transfer port that records the requests (it serves nothing: a channel change does not ask).
#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<TransferRequest>>);

impl TransferPort for Recorder {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, request: TransferRequest) {
        self.0.lock().unwrap().push(request);
    }
}
use std::time::Duration;
use tokio::sync::oneshot;
use zone_join::Zone;

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: common::DORION_LEVEL.to_owned(),
        world_settings: None,
        level_actors: Vec::new(),
        npc_actor_ids: ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    }
}

fn ch(n: u16) -> ChannelNo {
    ChannelNo::new(n).unwrap()
}

/// The zone's channel list World sends: Dorion channels 1 to `n`.
fn channel_list(n: u16) -> InstanceInput {
    let list = (1..=n)
        .map(|c| {
            ChannelEntry::new(
                ChannelKey::new(ZoneId(common::DORION), ch(c)),
                "Dorion",
                ChannelRules::default(),
            )
            .unwrap()
        })
        .collect();
    InstanceInput::ChannelList(ChannelListUpdate {
        generation: 1,
        list,
    })
}

/// A thread-local log capture (the tick runs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    fn lines(&self, msg: &str) -> Vec<String> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter(|l| l.contains(msg))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const ACCEPTED: &str = "channel change accepted by the instance";

struct Channels {
    z: Zone,
    port: Arc<Recorder>,
    metrics: PrometheusHandle,
    logs: Captured,
    _guard: tracing::subscriber::DefaultGuard,
}

impl Channels {
    /// The first player on Dorion channel 1; World's list names `open` channels (none sent for 0).
    async fn new(open: u16) -> Self {
        let logs = Captured::default();
        let guard = logs.install();
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let port = Arc::new(Recorder::default());
        let edit_port = port.clone();
        let mut z = zone_join::zone_with_player_using(
            setup(),
            FIRST_ACTOR_ID,
            START_MS,
            Some(&recorder),
            move |deps| deps.session.transfers = edit_port,
        )
        .await;
        if open > 0 {
            z.inbound.try_send(channel_list(open)).unwrap();
            z.instance.tick(z.clock.now());
        }
        Self {
            z,
            port,
            metrics,
            logs,
            _guard: guard,
        }
    }

    /// What the instance asked World.
    fn requests(&self) -> Vec<TransferRequest> {
        self.port.0.lock().unwrap().clone()
    }

    /// The strict-channel request of a change to Dorion channel `n`.
    fn strict(&self, n: u16) -> TransferRequest {
        TransferRequest {
            character: self.z.character,
            admission: self.z.admission,
            zone: ZoneId(common::DORION),
            channel: Some(ch(n)),
            kind: TransferKind::ChannelChange,
        }
    }

    fn pending(&self) -> bool {
        let id = self.z.instance.player_id(self.z.character).unwrap();
        self.z.instance.player(id).unwrap().transfer_pending()
    }

    /// World's refusal of the change and one tick.
    fn refused_by_world(&mut self, refusal: ChannelChangeRefusal) {
        self.refused_for(TransferRefusal::ChannelChange(refusal));
    }

    /// World's refusal `refusal` of the change and one tick.
    fn refused_for(&mut self, refusal: TransferRefusal) {
        self.z
            .inbound
            .try_send(InstanceInput::Transfer(Box::new(TransferAnswer {
                character: self.z.character,
                admission: self.z.admission,
                zone: ZoneId(common::DORION),
                outcome: Err(refusal),
            })))
            .unwrap();
        self.z.clock.advance(Duration::from_millis(33));
        self.z.instance.tick(self.z.clock.now());
    }

    /// The client asks for the channel of wire zone number `destination` and a tick runs.
    fn ask(&mut self, destination: u32) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.z.character,
                admission: self.z.admission,
                msg: TcpMessage::ChannelChangeRequest(ChannelChangeRequest {
                    destination_zone: destination,
                }),
            })
            .unwrap();
        self.z.clock.advance(Duration::from_millis(33));
        self.z.instance.tick(self.z.clock.now());
    }

    /// A GM order to move the player to channel `n`, and the instance's answer of that tick.
    fn gm(&mut self, n: u16) -> GmReply {
        let mut answer = self.order(GmAction::ChangeChannel {
            character: self.z.character,
            channel: ch(n),
        });
        answer.try_recv().unwrap()
    }

    /// A GM order and one tick; the answer's receiver (an asked change is answered when World
    /// answers it).
    fn order(&mut self, action: GmAction) -> oneshot::Receiver<GmReply> {
        let [answer] = self.orders([action]);
        answer
    }

    /// GM orders queued for one tick, in order, and that tick; their answers' receivers.
    fn orders<const N: usize>(
        &mut self,
        actions: [GmAction; N],
    ) -> [oneshot::Receiver<GmReply>; N] {
        let answers = actions.map(|action| {
            let (reply, answer) = oneshot::channel();
            self.z
                .inbound
                .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
                .unwrap();
            answer
        });
        self.z.clock.advance(Duration::from_millis(33));
        self.z.instance.tick(self.z.clock.now());
        answers
    }

    /// A GM's kill of the player (Task 26's death funnel).
    fn kill(&self) -> GmAction {
        GmAction::Kill {
            target: GmTarget::Player(self.z.character),
        }
    }

    fn dead(&self) -> bool {
        let id = self.z.instance.player_id(self.z.character).unwrap();
        self.z.instance.player(id).unwrap().player.is_dead()
    }

    fn unexpected(&self) -> f64 {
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
}

// covers: tcp:0x05:channel_change_request
#[tokio::test]
async fn an_open_other_channel_is_accepted() {
    let mut c = Channels::new(2).await;
    c.ask(7001);
    let accepted = c.logs.lines(ACCEPTED);
    assert_eq!(accepted.len(), 1, "{accepted:?}");
    assert!(
        accepted[0].contains("from_channel=1") && accepted[0].contains("to_channel=2"),
        "{accepted:?}"
    );
    assert_eq!(c.unexpected(), 0.0);
    // World is asked for the change: the strict channel of the player's own zone.
    assert_eq!(c.requests(), [c.strict(2)]);
    assert!(c.pending());
    // nothing goes to the client before World's answer
    assert!(c.z.tcp.drain().await.is_empty());
    // A second request while the change is under way asks nothing more and is no violation.
    c.ask(7001);
    assert_eq!(c.requests().len(), 1);
    assert_eq!(c.unexpected(), 0.0);
}

/// World's refusal of a change (full, cooldown, or its own check of same and unknown) is only
/// logged (registered: no refusal message is known): nothing to the client, no violation, and the
/// player may ask again.
#[tokio::test]
async fn a_refusal_by_world_is_only_logged() {
    let mut c = Channels::new(2).await;
    for (i, refusal) in [
        ChannelChangeRefusal::Full,
        ChannelChangeRefusal::Cooldown { elapsed_ms: 1_234 },
        ChannelChangeRefusal::SameChannel,
    ]
    .into_iter()
    .enumerate()
    {
        c.ask(7001);
        assert_eq!(c.requests().len(), i + 1);
        c.refused_by_world(refusal);
        assert!(!c.pending(), "{refusal:?}");
        let logged = c.logs.lines("channel change refused by World");
        assert_eq!(logged.len(), i + 1, "{logged:?}");
        assert!(
            logged[i].contains(&format!("refusal=\"{}\"", refusal.as_str())),
            "{logged:?}"
        );
    }
    assert!(c.z.tcp.drain().await.is_empty(), "no message to the client");
    assert_eq!(c.unexpected(), 0.0);
}

/// G-P8-29: World's refusal during a database outage ends the change like its other refusals: the
/// player stays in its channel, nothing goes to the client (World sends the outage's banner over the
/// clan socket), and the player may ask again.
#[tokio::test]
async fn a_refusal_for_a_database_outage_ends_the_change() {
    let mut c = Channels::new(2).await;
    c.ask(7001);
    assert!(c.pending(), "vacuum guard: World was asked");
    c.refused_for(TransferRefusal::DatabaseOutage);
    assert!(!c.pending());
    let logged = c.logs.lines("channel change refused by World");
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(
        logged[0].contains("refusal=\"database_outage\""),
        "{logged:?}"
    );
    assert!(c.z.tcp.drain().await.is_empty(), "no message to the client");
    assert_eq!(c.unexpected(), 0.0);
    c.ask(7001);
    assert_eq!(c.requests(), [c.strict(2), c.strict(2)]);
}

/// K364 (2): a teleport punishment (kind 9, the jail's, without an end) does not stop a channel change: the
/// change is asked of World exactly as without it, with no violation. The gates and the town return of a
/// punished player stay refused with s2c 0x38 reason 14 (`gate/punished.rs`).
#[tokio::test]
async fn a_teleport_punished_player_changes_channel() {
    use jiff::Timestamp;
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    use ro_game::moderation::punishment::Punishments;
    use ro_game::punished_action::PunishedAction;
    use ro_protocol::enums::EPunishmentTypes as Kind;

    let mut c = Channels::new(2).await;
    let id = c.z.instance.player_id(c.z.character).unwrap();
    let rows = [PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(c.z.character),
        kind: i16::from(u8::from(Kind::TeleportPunishment)),
        starts_at: Timestamp::UNIX_EPOCH,
        ends_at: None,
    }];
    c.z.instance.player_mut(id).unwrap().punishments = Arc::new(Punishments::from_rows(&rows));
    assert!(
        c.z.instance
            .view()
            .forbids_action(id, PunishedAction::Teleport),
        "vacuum guard: the punishment stops a teleport"
    );
    c.ask(7001);
    assert_eq!(c.requests(), [c.strict(2)]);
    assert!(c.pending());
    assert_eq!(c.logs.lines(ACCEPTED).len(), 1);
    assert_eq!(c.unexpected(), 0.0);
}

#[tokio::test]
async fn same_channel_is_refused() {
    let mut c = Channels::new(2).await;
    c.ask(7000);
    assert!(c.logs.lines(ACCEPTED).is_empty());
    assert_eq!(c.unexpected(), 1.0);
    assert!(c.z.tcp.drain().await.is_empty(), "no message to the client");
    // vacuum guard: the other channel is accepted
    c.ask(7001);
    assert_eq!(c.logs.lines(ACCEPTED).len(), 1);
}

/// An unknown channel: not open (channel 3 of a two-channel zone), below the zone, another zone's
/// number, or before World's first list (only the own channel is known then).
#[tokio::test]
async fn unknown_channel_is_refused() {
    let mut c = Channels::new(2).await;
    for destination in [7002, 6999, 2000, u32::MAX] {
        c.ask(destination);
    }
    assert!(c.logs.lines(ACCEPTED).is_empty());
    assert_eq!(c.unexpected(), 4.0);
    let refused = c.logs.lines("channel change refused");
    assert_eq!(refused.len(), 4);
    assert!(
        refused
            .iter()
            .all(|l| l.contains("refusal=\"unknown_channel\""))
    );

    // Before World's first list (G-Q-73, Task 28 review N-3): another channel is unknown, the
    // player's own one is the same, each refused by its name.
    let mut before = Channels::new(0).await;
    before.ask(7001);
    before.ask(7000);
    assert!(before.logs.lines(ACCEPTED).is_empty());
    assert_eq!(before.unexpected(), 2.0);
    let refused = before.logs.lines("channel change refused");
    assert_eq!(refused.len(), 2);
    assert!(
        refused[0].contains("refusal=\"unknown_channel\""),
        "{}",
        refused[0]
    );
    assert!(
        refused[1].contains("refusal=\"same_channel\""),
        "{}",
        refused[1]
    );
    assert!(before.requests().is_empty());
}

/// The admin route `channel` (a GM order through World) takes the same checks and the same
/// effect as the client's request, and is answered with World's answer (fix round 1, review
/// M-3): a change World refuses as full reaches the admin.
#[tokio::test]
async fn admin_channel_command_uses_the_same_flow() {
    let mut c = Channels::new(2).await;
    let mut asked = c.order(GmAction::ChangeChannel {
        character: c.z.character,
        channel: ch(2),
    });
    assert_eq!(c.logs.lines(ACCEPTED).len(), 1);
    assert_eq!(c.requests(), [c.strict(2)], "the client's request");
    assert!(asked.try_recv().is_err(), "answered with World's answer");
    c.refused_by_world(ChannelChangeRefusal::Full);
    assert_eq!(
        asked.try_recv().unwrap(),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::Full)
    );
    assert_eq!(
        c.gm(1),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::SameChannel)
    );
    assert_eq!(
        c.gm(3),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::UnknownChannel)
    );
    assert_eq!(c.logs.lines(ACCEPTED).len(), 1);
    // a GM's refusal is the GM's answer, not a violation of the player
    assert_eq!(c.unexpected(), 0.0);
}

/// G-Q-73 (Task 28 review N-1): the player's own change and a GM's change in one tick, the
/// player's first: the player's change stands and the GM is told at once that a transfer is under
/// way, not later with the answer to the player's change.
#[tokio::test]
async fn a_gm_change_behind_the_players_own_in_one_tick_is_told_the_transfer_is_under_way() {
    let mut c = Channels::new(3).await;
    c.z.inbound
        .try_send(InstanceInput::Tcp {
            character: c.z.character,
            admission: c.z.admission,
            msg: TcpMessage::ChannelChangeRequest(ChannelChangeRequest {
                destination_zone: 7001,
            }),
        })
        .unwrap();
    let mut asked = c.order(GmAction::ChangeChannel {
        character: c.z.character,
        channel: ch(3),
    });
    assert_eq!(c.requests(), [c.strict(2)], "the player's own change alone");
    assert_eq!(asked.try_recv().unwrap(), GmReply::TransferUnderWay);
    // World's answer to the player's change reaches no GM.
    c.refused_by_world(ChannelChangeRefusal::Full);
    assert!(!c.pending());
    // Control: a GM's change alone waits for World's answer.
    let mut alone = c.order(GmAction::ChangeChannel {
        character: c.z.character,
        channel: ch(3),
    });
    assert!(alone.try_recv().is_err(), "waits for World");
    c.refused_by_world(ChannelChangeRefusal::Full);
    assert_eq!(
        alone.try_recv().unwrap(),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::Full)
    );
}

/// G-Q-73 (Task 28 review N-2): a GM's change waiting for World's answer is answered `NotHere`
/// when the player leaves first, not dropped (which the admin would read as an ended instance).
#[tokio::test]
async fn a_parked_gm_change_is_answered_when_the_player_leaves() {
    let mut c = Channels::new(2).await;
    let mut asked = c.order(GmAction::ChangeChannel {
        character: c.z.character,
        channel: ch(2),
    });
    assert_eq!(
        asked.try_recv(),
        Err(oneshot::error::TryRecvError::Empty),
        "vacuum guard: parked"
    );
    let mut kicked = c.order(GmAction::Disconnect {
        character: c.z.character,
    });
    assert_eq!(kicked.try_recv().unwrap(), GmReply::Done);
    assert_eq!(c.z.instance.player_id(c.z.character), None, "left");
    assert_eq!(asked.try_recv().unwrap(), GmReply::NotHere);
}

/// A GM's move into another channel of the zone (a summon, a go-to, a position update; fix round
/// 1): the channel change's transfer with the GM's arrival spot and without the cooldown
/// (`TransferKind::GmChannelMove`), answered with World's answer; a second order while it is under
/// way is answered at once.
#[tokio::test]
async fn a_gm_channel_move_asks_without_the_cooldown_and_waits_for_world() {
    let mut c = Channels::new(2).await;
    let spot = glam::Vec3::new(1_000.0, 2_000.0, 300.0);
    let mut asked = c.order(GmAction::ChannelMove {
        character: c.z.character,
        channel: ch(2),
        position: spot,
    });
    assert_eq!(
        c.requests(),
        [TransferRequest {
            kind: TransferKind::GmChannelMove,
            ..c.strict(2)
        }]
    );
    assert!(c.pending());
    assert!(asked.try_recv().is_err(), "answered with World's answer");
    let mut again = c.order(GmAction::ChannelMove {
        character: c.z.character,
        channel: ch(2),
        position: spot,
    });
    assert_eq!(again.try_recv().unwrap(), GmReply::TransferUnderWay);
    assert_eq!(c.requests().len(), 1);
    c.refused_by_world(ChannelChangeRefusal::Full);
    assert_eq!(
        asked.try_recv().unwrap(),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::Full)
    );
    assert!(!c.pending());
    // The instance's own refusal is answered at once: the player's own channel.
    let mut own = c.order(GmAction::ChannelMove {
        character: c.z.character,
        channel: ch(1),
        position: spot,
    });
    assert_eq!(
        own.try_recv().unwrap(),
        GmReply::ChannelChangeRefused(ChannelChangeRefusal::SameChannel)
    );
    assert!(c.z.tcp.drain().await.is_empty(), "no message to the client");
    assert_eq!(c.unexpected(), 0.0);
}

/// Final re-review N-1 (guessed, registered: a dead player is not moved): a GM's channel change
/// or channel move of a dead player is answered with the refusal `Dead` (the admin API's "channel
/// change refused: the player is dead") and World is asked nothing. A player dead before the order
/// is refused by compute; one killed earlier in the same pass (a GM's kill queued before the
/// order) is dropped by the apply guard and answered with the same refusal, never as a transfer
/// under way. (The client's own request of a dead player is dropped silently: `death/player.rs`.)
#[tokio::test]
async fn a_gm_cannot_move_a_dead_player_into_another_channel() {
    let spot = glam::Vec3::new(1_000.0, 2_000.0, 300.0);
    let moves = |c: &Channels| {
        [
            GmAction::ChangeChannel {
                character: c.z.character,
                channel: ch(2),
            },
            GmAction::ChannelMove {
                character: c.z.character,
                channel: ch(2),
                position: spot,
            },
        ]
    };
    for which in 0..2 {
        // Vacuum guard: alive, the order is asked of World.
        let mut c = Channels::new(2).await;
        let action = moves(&c)[which].clone();
        let mut asked = c.order(action);
        assert_eq!(c.requests().len(), 1, "vacuum guard: order {which} asks");
        assert!(asked.try_recv().is_err(), "answered with World's answer");

        // Dead before the order.
        let mut c = Channels::new(2).await;
        let kill = c.kill();
        assert_eq!(c.order(kill).try_recv().unwrap(), GmReply::Done);
        assert!(c.dead(), "vacuum guard: the kill killed");
        let action = moves(&c)[which].clone();
        assert_eq!(
            c.order(action).try_recv().unwrap(),
            GmReply::ChannelChangeRefused(ChannelChangeRefusal::Dead),
            "order {which}: dead before"
        );
        assert!(c.requests().is_empty() && !c.pending(), "order {which}");

        // Killed earlier in the same pass.
        let mut c = Channels::new(2).await;
        let action = moves(&c)[which].clone();
        let [mut killed, mut moved] = c.orders([c.kill(), action]);
        assert_eq!(killed.try_recv().unwrap(), GmReply::Done);
        assert!(c.dead(), "vacuum guard: the kill killed");
        assert_eq!(
            moved.try_recv().unwrap(),
            GmReply::ChannelChangeRefused(ChannelChangeRefusal::Dead),
            "order {which}: killed in the same pass"
        );
        assert!(c.requests().is_empty() && !c.pending(), "order {which}");
        assert_eq!(c.unexpected(), 0.0, "a GM's refusal is no violation");
    }
}

/// c2s 0x05/0x04 is `[0x05][0x04][u32 destination wire zone]`, 6 bytes (official session 2:
/// 7001); it round trips and a frame one byte short or long is refused.
#[test]
fn the_request_round_trips_and_refuses_malformed_frames() {
    let bytes = [0x05, 0x04, 0x59, 0x1b, 0x00, 0x00];
    let msg = decode_tcp(Dir::C2S, &bytes).unwrap();
    assert_eq!(
        msg,
        TcpMessage::ChannelChangeRequest(ChannelChangeRequest {
            destination_zone: 7001
        })
    );
    let mut back = Vec::new();
    msg.encode(&mut back).unwrap();
    assert_eq!(back, bytes);
    assert!(decode_tcp(Dir::C2S, &bytes[..5]).is_err());
    let mut long = bytes.to_vec();
    long.push(0);
    assert!(decode_tcp(Dir::C2S, &long).is_err());
}
