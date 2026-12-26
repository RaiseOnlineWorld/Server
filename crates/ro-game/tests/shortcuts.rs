//! The skill-bar save (Phase 2 Task 11, UDP RPC 304 `ServerSaveShortCut`, G-P1-34): the checks of
//! [`decode_shortcuts`], and the save through the instance's tick with a simulated engine client on
//! a real `UeConnection` (the UDP join of `udp_join.rs`): a checked bar replaces the player's and
//! is in the next save, a refused one changes nothing and is a `MalformedPacket` violation.
//!
//! Golden: no capture carries RPC 304 (the official session did not edit the bar), so the codec is
//! proven by round trip and malformed input (R-PROTO-8); the live save is Task 36's.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use bytes::Bytes;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_db::CharacterShortcut;
use ro_game::instance::{Instance, InstanceInput, UdpAttach};
use ro_game::player::SkillShortcut;
use ro_game::player::shortcuts::{ShortcutError, decode_shortcuts};
use ro_game::world::AdmissionId;
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::{InitialSequences, NetGuidCache, UeConnection};
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::FieldMask;
use ro_protocol::rpcs::modular_player_character_c::ServerSaveShortCutParams;
use ro_protocol::structs::Skillshotcut;
use ro_protocol::udp::{self, SocialGameStateCRep};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::sync::mpsc;
use ue_client::{Client, call};

const CLIENT_ID: u8 = 4;
const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
const LINK: UdpLinkId = UdpLinkId(77);
const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
const SKILL_A: i32 = common::MAGIC_IDS[0];
const SKILL_B: i32 = common::MAGIC_IDS[1];

fn entry(colum: u8, slot: u8, skill_no: i32) -> Skillshotcut {
    Skillshotcut {
        colum,
        slot,
        skill_no,
    }
}

fn save(entries: Vec<Skillshotcut>) -> ServerSaveShortCutParams {
    ServerSaveShortCutParams {
        skill_short_cut: Some(entries),
    }
}

fn shortcut(column: u8, slot: u8, skill: i32) -> SkillShortcut {
    SkillShortcut {
        column,
        slot,
        fill: [0, 0],
        skill,
    }
}

/// The 80 entries of a full bar in bar-major order, every slot empty (`SkillNo` 0) but `filled`.
fn full_bar(filled: &[(u8, u8, i32)]) -> Vec<Skillshotcut> {
    (0..8u8)
        .flat_map(|bar| (0..10u8).map(move |slot| (bar, slot)))
        .map(|(bar, slot)| {
            let skill = filled
                .iter()
                .find(|(b, s, _)| (*b, *s) == (bar, slot))
                .map_or(0, |f| f.2);
            entry(bar, slot, skill)
        })
        .collect()
}

// ---------------------------------------------------------------- the checks

#[test]
fn a_full_bar_keeps_only_the_filled_slots_in_order() {
    let magic = common::content().magic;
    let bar =
        decode_shortcuts(&save(full_bar(&[(7, 9, SKILL_B), (0, 0, SKILL_A)])), &magic).unwrap();
    assert_eq!(bar, [shortcut(0, 0, SKILL_A), shortcut(7, 9, SKILL_B)]);
    // Unreal sends no zero parameter: an absent array is the empty bar.
    let none = ServerSaveShortCutParams {
        skill_short_cut: None,
    };
    assert_eq!(decode_shortcuts(&none, &magic).unwrap(), []);
}

#[test]
fn eighty_one_entries_are_refused() {
    let magic = common::content().magic;
    let mut entries = full_bar(&[]);
    // Vacuum guard: 80 entries pass.
    assert_eq!(
        decode_shortcuts(&save(entries.clone()), &magic).unwrap(),
        []
    );
    entries.push(entry(0, 0, 0));
    assert_eq!(
        decode_shortcuts(&save(entries), &magic),
        Err(ShortcutError::TooMany(81))
    );
}

#[test]
fn bar_or_slot_out_of_range_is_refused() {
    let magic = common::content().magic;
    assert_eq!(
        decode_shortcuts(&save(vec![entry(7, 9, SKILL_A)]), &magic).unwrap(),
        [shortcut(7, 9, SKILL_A)]
    );
    for (bar, slot) in [(8, 0), (0, 10), (255, 255)] {
        assert_eq!(
            decode_shortcuts(&save(vec![entry(bar, slot, 0)]), &magic),
            Err(ShortcutError::OutOfRange { column: bar, slot }),
            "{bar} {slot}"
        );
    }
}

#[test]
fn duplicate_slot_is_refused() {
    let magic = common::content().magic;
    // A duplicate is refused even when one of the two is empty.
    for second in [SKILL_B, 0] {
        assert_eq!(
            decode_shortcuts(
                &save(vec![entry(3, 4, SKILL_A), entry(3, 4, second)]),
                &magic
            ),
            Err(ShortcutError::Duplicate { column: 3, slot: 4 })
        );
    }
}

#[test]
fn unknown_magic_id_is_refused() {
    let magic = common::content().magic;
    for skill in [SKILL_A + 7, -1, i32::MAX] {
        assert_eq!(
            decode_shortcuts(&save(vec![entry(1, 2, skill)]), &magic),
            Err(ShortcutError::UnknownMagic {
                column: 1,
                slot: 2,
                skill
            })
        );
    }
}

#[test]
fn rpc_304_round_trips_and_malformed_parameters_are_refused() {
    let params = save(full_bar(&[(0, 0, SKILL_A), (2, 5, SKILL_B)]));
    let mut w = ro_bitstream::BitWriter::new();
    params.encode(&mut w).unwrap();
    let bits = w.num_bits();
    assert_eq!(
        bits,
        1 + 16 + 80 * 48,
        "send bit, u16 count, 80 x (u8, u8, i32)"
    );
    let bytes = w.finish(false);
    let mut r = ro_bitstream::BitReader::new(&bytes, bits);
    assert_eq!(ServerSaveShortCutParams::decode(&mut r).unwrap(), params);
    assert_eq!(r.remaining(), 0);
    // Cut inside the last entry, and a count that promises more entries than the bits hold.
    let mut cut = ro_bitstream::BitReader::new(&bytes, bits - 1);
    assert!(ServerSaveShortCutParams::decode(&mut cut).is_err());
    let mut liar = ro_bitstream::BitWriter::new();
    liar.write_bit(true);
    liar.write_u16_le(81);
    let liar_bits = liar.num_bits();
    let liar_bytes = liar.finish(false);
    let mut r = ro_bitstream::BitReader::new(&liar_bytes, liar_bits);
    assert!(ServerSaveShortCutParams::decode(&mut r).is_err());
}

// ---------------------------------------------------------------- through the instance

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        level_actors: Vec::new(),
        npc_actor_ids: ro_game::instance::ActorIdRange {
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

/// A joined player of the zone TCP login with its UDP session, and the instance's metrics.
struct Harness {
    instance: Instance,
    inbound: mpsc::Sender<InstanceInput>,
    out: mpsc::Receiver<OutboundDatagram>,
    clock: Arc<ManualClock>,
    client: Client,
    character: CharacterId,
    /// Actor channels in the order the client saw them open (controller, state, pawn, ...).
    opens: Vec<u32>,
    /// Links the instance closed.
    closed: Vec<UdpLinkId>,
    metrics: PrometheusHandle,
}

impl Harness {
    async fn new() -> Self {
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let zone =
            zone_join::zone_with_player_recorded(setup(), FIRST_ACTOR_ID, START_MS, &recorder)
                .await;
        let (out_tx, out) = mpsc::channel(4096);
        let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
        let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, zone.clock.now());
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
        conn.on_datagram(&client.packet(&[hello]), zone.clock.now())
            .unwrap();
        let admission: AdmissionId = zone.admission;
        let mut h = Self {
            instance: zone.instance,
            inbound: zone.inbound,
            out,
            clock: zone.clock,
            client,
            character: zone.character,
            opens: Vec::new(),
            closed: Vec::new(),
            metrics,
        };
        h.input(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character: h.character,
            admission,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000)),
            conn: Box::new(conn),
            out: out_tx,
        })));
        let join = h.client.control(&[
            NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
            NmtMessage::Join(Join {}),
        ]);
        h.send(&[join]);
        h
    }

    fn input(&mut self, input: InstanceInput) {
        self.inbound.try_send(input).unwrap();
        self.instance.tick(self.clock.now());
        while let Ok(out) = self.out.try_recv() {
            match out {
                OutboundDatagram::Send { bytes, .. } => {
                    let before = self.client.delivered.len();
                    self.client.receive(&bytes);
                    for d in &self.client.delivered[before..] {
                        if d.open {
                            self.opens.push(d.channel);
                        }
                    }
                }
                OutboundDatagram::Close { link } => self.closed.push(link),
                OutboundDatagram::ShortTimeout { .. } | OutboundDatagram::LatencyMark { .. } => {}
            }
        }
    }

    fn send(&mut self, bunches: &[ro_net_ue::WireBunch]) {
        let datagram = self.client.packet(bunches);
        self.input(InstanceInput::Udp {
            character: self.character,
            link: LINK,
            client_id: CLIENT_ID,
            datagram: Bytes::from(datagram),
        });
    }

    /// A call of the client on its pawn (`ModularPlayerCharacter_C`).
    fn pawn_call(&mut self, field: ro_bitstream::BitWriter) {
        let channel = self.opens[2];
        let bunch = self.client.actor_calls(channel, true, &[field]);
        self.send(&[bunch]);
    }

    fn save(&mut self, params: &ServerSaveShortCutParams) {
        self.pawn_call(call(params, &udp::MODULAR_PLAYER_CHARACTER_C));
    }

    fn bar(&self) -> Vec<SkillShortcut> {
        let id = self.instance.player_id(self.character).unwrap();
        self.instance.player(id).unwrap().player.skill_bar.clone()
    }

    fn saved_rows(&self) -> Option<Vec<CharacterShortcut>> {
        let id = self.instance.player_id(self.character).unwrap();
        self.instance
            .player(id)
            .unwrap()
            .player
            .snapshot()
            .shortcuts
    }

    fn malformed(&self) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains("kind=\"malformed_packet\"")
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }
}

// covers: rpc:ModularPlayerCharacter_C.ServerSaveShortCut
#[tokio::test]
async fn valid_bar_is_applied_and_saved() {
    let mut h = Harness::new().await;
    // Vacuum guard: the joined player has the pawn channel and no bar yet.
    assert!(h.opens.len() >= 3, "{:?}", h.opens);
    assert_eq!(h.bar(), []);
    h.save(&save(full_bar(&[(0, 0, SKILL_A), (4, 7, SKILL_B)])));
    assert_eq!(h.bar(), [shortcut(0, 0, SKILL_A), shortcut(4, 7, SKILL_B)]);
    assert_eq!(
        h.saved_rows(),
        Some(vec![
            CharacterShortcut {
                bar: 0,
                slot: 0,
                magic_id: SKILL_A
            },
            CharacterShortcut {
                bar: 4,
                slot: 7,
                magic_id: SKILL_B
            },
        ])
    );
    assert_eq!(h.malformed(), 0.0);
}

#[tokio::test]
async fn refused_message_keeps_the_old_bar() {
    let mut h = Harness::new().await;
    h.save(&save(vec![entry(1, 1, SKILL_A)]));
    let old = vec![shortcut(1, 1, SKILL_A)];
    assert_eq!(h.bar(), old);
    let refused = [
        save(vec![entry(1, 1, SKILL_A + 7)]),
        save(vec![entry(8, 0, SKILL_A)]),
        save(vec![entry(2, 2, SKILL_A), entry(2, 2, SKILL_B)]),
        save(full_bar(&[]).into_iter().chain([entry(0, 0, 0)]).collect()),
    ];
    for (n, params) in refused.iter().enumerate() {
        h.save(params);
        assert_eq!(h.bar(), old, "refused save {n}");
        assert_eq!(
            h.malformed(),
            (n + 1) as f64,
            "one violation per refused save"
        );
    }
    assert!(h.closed.is_empty(), "a refused save keeps the link");
    // The link still takes a valid save.
    h.save(&save(vec![entry(5, 5, SKILL_B)]));
    assert_eq!(h.bar(), [shortcut(5, 5, SKILL_B)]);
}
