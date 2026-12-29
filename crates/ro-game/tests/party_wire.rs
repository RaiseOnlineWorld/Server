//! The parties in an instance and on the wire (plan Phase 5 Tasks 7a and 7b): World's inputs as the
//! viewer's client sees them (`common/remote.rs`), the client's requests as World gets them, and what the
//! instance reports. World is a recorder: the tests write its inputs themselves. The other players are
//! players of the instance without a connection, or members that play elsewhere.
//!
//! The official exchange the records were checked against is the capture named in
//! `ro_game::party::wire`; its players' ids stay out of the repository, so the values here are made up.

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
#[path = "common/never_sent.rs"]
mod unsent;
#[path = "common/zone_join.rs"]
mod zone_join;

#[path = "party_wire/durations.rs"]
mod durations;

use glam::Vec3;
use metrics_exporter_prometheus::PrometheusBuilder;
use remote::{Harness, VIEWER, empty_setup, tuning};
use ro_content::MagicId;
use ro_game::buff::{AppliedAmounts, Buff, BuffEnd, BuffType};
use ro_game::effect::Effect;
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::party::{
    PartyCause, PartyCommand, PartyEnd, PartyId, PartyInput, PartyInvite, PartyMember, PartyPort,
    PartyRefusal, PartyState, PartyUpdate, PartyView, PartyVitals,
};
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::world::{TransferPort, TransferRequest};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EPlayerStateMessageType;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::tcp::{
    PartyChangeLeader, PartyDisband, PartyInviteAccept, PartyInviteDecline, PartyKickMember,
    PartyLeave, PartyMembershipSet,
};
use ro_protocol::udp;
use ro_util::{CharacterId, Clock, ZoneId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PARTY: PartyId = PartyId(77);
const NO_PARTY: i32 = -1;

/// World as the instance sees it: every command is kept; while `full` none is taken.
#[derive(Debug, Default)]
struct Recorder {
    commands: Mutex<Vec<(PartyMember, PartyCommand)>>,
    full: AtomicBool,
}

impl PartyPort for Recorder {
    fn send(&self, by: PartyMember, command: PartyCommand) -> bool {
        if self.full.load(Ordering::Relaxed) {
            return false;
        }
        self.commands.lock().unwrap().push((by, command));
        true
    }
}

impl TransferPort for Recorder {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, _request: TransferRequest) {}

    fn parties(&self) -> Option<&dyn PartyPort> {
        Some(self)
    }
}

struct Wire {
    h: Harness,
    world: Arc<Recorder>,
    /// The channel of the viewer's PlayerState.
    state: u32,
}

async fn wire() -> Wire {
    wire_recorded(None).await
}

async fn wire_recorded(recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>) -> Wire {
    let world = Arc::new(Recorder::default());
    let port = world.clone();
    let mut h = Harness::new_using(empty_setup(), &tuning(128, 0), recorder, move |deps| {
        deps.session.transfers = port;
    })
    .await;
    let state = h.channel_of(h.session().actor_ids().unwrap().state);
    h.tcp.drain().await;
    Wire { h, world, state }
}

impl Wire {
    /// A player beside the viewer, without a connection; the viewer sees it.
    fn beside(&mut self, name: &str) -> PlayerId {
        let (id, _) = self.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
        self.h.instance.player_mut(id).unwrap().name = name.to_owned();
        self.h.update();
        id
    }

    fn member(&self, id: PlayerId) -> PartyMember {
        PartyMember::of(&self.h.instance.player(id).unwrap().player).unwrap()
    }

    fn viewer(&self) -> PartyMember {
        self.member(self.h.viewer)
    }

    fn actor(&self, id: PlayerId) -> u64 {
        self.h.instance.player(id).unwrap().player.actor_id.get()
    }

    fn party(&mut self, input: PartyInput) {
        self.h.input(InstanceInput::Party(input));
        self.h.ack();
    }

    fn changed(&mut self, view: &PartyView, cause: PartyCause, who: &PartyMember) {
        self.party(PartyInput::Update(PartyUpdate::Changed {
            view: view.clone(),
            cause,
            who: who.character,
        }));
    }

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` on the viewer's PlayerState since `mark`.
    fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == self.state && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_STATE_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The commands World got since the last look.
    fn commands(&self) -> Vec<(PartyMember, PartyCommand)> {
        std::mem::take(&mut *self.world.commands.lock().unwrap())
    }

    /// The 0x08 and 0x27 records the viewer's client got since the last look.
    async fn records(&mut self) -> Vec<TcpMessage> {
        self.h
            .tcp
            .drain()
            .await
            .into_iter()
            .filter(|msg| {
                matches!(
                    msg,
                    TcpMessage::PartyMemberHpUpdate(_)
                        | TcpMessage::PartyMemberMpUpdate(_)
                        | TcpMessage::PartyMemberStatusUpdate(_)
                        | TcpMessage::PartyMembershipSet(_)
                        | TcpMessage::WriteLogFromServer(_)
                )
            })
            .collect()
    }
}

/// A member that plays in another instance.
fn elsewhere(n: i32, name: &str) -> PartyMember {
    PartyMember {
        character: CharacterId(i64::from(n)),
        player_id: n,
        name: name.to_owned(),
        class: 106,
        level: 85,
        awake_level: 7,
        channel: None,
        vitals: vitals(8000),
    }
}

fn vitals(hp: i32) -> PartyVitals {
    PartyVitals {
        max_hp: 8400,
        hp,
        max_mp: 3300,
        mp: 3200,
        needs_equipment_repair: true,
        needs_weapon_repair: false,
    }
}

/// The party 77 led by its first member.
fn view(version: u64, members: &[&PartyMember]) -> PartyView {
    PartyView {
        id: PARTY,
        leader: members[0].character,
        members: members.iter().map(|m| (*m).clone()).collect(),
        version,
    }
}

fn membership(actor_id: u64, party_id: i32, is_party_leader: bool) -> TcpMessage {
    TcpMessage::PartyMembershipSet(PartyMembershipSet {
        actor_id,
        party_id,
        is_party_leader,
    })
}

/// The type and text of the log lines among `records`.
fn lines(records: &[TcpMessage]) -> Vec<(EPlayerStateMessageType, String)> {
    records
        .iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => Some((
                line.message_type,
                line.log_text.to_str().unwrap().to_owned(),
            )),
            _ => None,
        })
        .collect()
}

fn sorted(mut records: Vec<TcpMessage>) -> Vec<String> {
    records.retain(|msg| matches!(msg, TcpMessage::PartyMembershipSet(_)));
    let mut out: Vec<String> = records.iter().map(|msg| format!("{msg:?}")).collect();
    out.sort();
    out
}

#[tokio::test]
async fn an_entered_player_is_asked_for_until_world_takes_it() {
    let mut w = wire().await;
    let viewer = w.viewer();
    let asked = w.commands();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].0.character, &asked[0].1),
        (viewer.character, &PartyCommand::Resync)
    );
    w.world.full.store(true, Ordering::Relaxed);
    let other = w.beside("Bea");
    assert_eq!(w.commands(), []);
    w.world.full.store(false, Ordering::Relaxed);
    w.h.ack();
    w.h.ack();
    assert_eq!(w.commands(), [(w.member(other), PartyCommand::Resync)]);
}

// covers: rpc:MMOPlayerState_C.ClinetStatePartyInvite
#[tokio::test]
async fn an_invite_opens_the_popup_with_the_party_id() {
    let mut w = wire().await;
    let mark = w.mark();
    let to = w.viewer().character;
    w.party(PartyInput::Update(PartyUpdate::Invited {
        invite: PartyInvite {
            party: PARTY,
            leader_name: "Bea".to_owned(),
        },
        to,
    }));
    let popups = w.calls::<ps::ClinetStatePartyInviteParams>(mark);
    assert_eq!(popups.len(), 1);
    assert_eq!(
        popups[0].leader_name.as_ref().unwrap().to_text().unwrap(),
        "Bea"
    );
    assert_eq!(popups[0].user_id, Some(PARTY.0));
    assert_eq!(w.records().await, [], "the capture has no line with it");
}

/// Built and never sent (R17): the popup of an invite is `ClinetStatePartyInvite`, and when the official
/// server sends this record is not known. It names the inviter and reads back as the client reads it.
// covers: rpc:SocialSystemComponent_C.ClinetPartyInviteUI
#[test]
fn the_invite_window_record_names_the_inviter() {
    let invite = PartyInvite {
        party: PARTY,
        leader_name: "Bea".to_owned(),
    };
    let record = ro_game::party::wire::invite_ui(&invite);
    assert_eq!(record.name.as_ref().unwrap().to_text().unwrap(), "Bea");
    let mut w = ro_bitstream::BitWriter::new();
    record
        .write_params(&mut w, &mut ue_client::AnyRefs)
        .unwrap();
    let bits = ro_net_ue::Bits::from_writer(w);
    let read: ro_protocol::rpcs::social_system_component_c::ClinetPartyInviteUiParams =
        ue_client::decode(&bits);
    assert_eq!(read, record);
}

/// The viewer joins a party of a player beside it and one elsewhere: the whole roster, the replication
/// id only of whom it sees, and the membership of both players it sees.
// covers: rpc:MMOPlayerState_C.ClinetSendPartFrame tcp:0x27:party_membership_set
#[tokio::test]
async fn a_join_brings_the_whole_party() {
    let mut w = wire().await;
    let bea_id = w.beside("Bea");
    w.records().await;
    let (bea, cem, me) = (w.member(bea_id), elsewhere(5001, "Cem"), w.viewer());
    let mark = w.mark();
    w.changed(&view(3, &[&bea, &cem, &me]), PartyCause::Joined, &me);
    let rosters = w.calls::<ps::ClinetSendPartFrameParams>(mark);
    assert_eq!(rosters.len(), 1);
    assert_eq!(rosters[0].party_id, Some(PARTY.0));
    assert_eq!(rosters[0].leader_id, Some(bea.player_id));
    let frames = rosters[0].party_frame.as_ref().unwrap();
    assert_eq!(frames.len(), 3, "vacuum guard");
    let ids: Vec<(i32, i64)> = frames.iter().map(|f| (f.player_id, f.rep_id)).collect();
    let irep = |id| i64::try_from(w.actor(id)).unwrap();
    assert_eq!(
        ids,
        [
            (bea.player_id, irep(bea_id)),
            (cem.player_id, 0),
            (me.player_id, irep(w.h.viewer)),
        ]
    );
    let f = &frames[1];
    assert_eq!(f.player_name.to_text().unwrap(), "Cem");
    assert_eq!(
        (f.player_class, f.player_level, f.player_awake_level),
        (106, 85, 7)
    );
    assert_eq!((f.max_hp, f.hp, f.max_mp, f.mp), (8400, 8000, 3300, 3200));
    assert_eq!((f.need_equip_repair, f.need_weapon_repair), (true, false));
    let records = w.records().await;
    assert_eq!(lines(&records), []);
    assert_eq!(
        sorted(records),
        sorted(vec![
            membership(w.actor(bea_id), PARTY.0, true),
            membership(w.actor(w.h.viewer), PARTY.0, false),
        ])
    );
    assert_eq!(w.h.instance.party_members_here(me.character).len(), 2);
    // The next change is a single record.
    let dan = elsewhere(5002, "Dan");
    let mark = w.mark();
    w.changed(&view(4, &[&bea, &cem, &me, &dan]), PartyCause::Joined, &dan);
    let inserted = w.calls::<ps::ClinetSendInsertPartFrameParams>(mark);
    assert_eq!(inserted.len(), 1);
    assert_eq!(
        inserted[0].party_frame.as_ref().unwrap().player_id,
        dan.player_id
    );
    assert_eq!(w.calls::<ps::ClinetSendPartFrameParams>(mark).len(), 0);
}

/// The party id rides the player's own identity record after the join.
#[tokio::test]
async fn the_spawn_records_carry_the_party() {
    let mut w = wire().await;
    let me = w.viewer();
    let identity = |w: &Wire| {
        let player = &w.h.instance.player(w.h.viewer).unwrap().player;
        let entry = player.remote_spawn_entry().unwrap();
        (entry.player_party_id, entry.is_player_party_leader)
    };
    assert_eq!(identity(&w), (u32::MAX, 0));
    let bea = elsewhere(5001, "Bea");
    w.changed(&view(1, &[&me, &bea]), PartyCause::Joined, &bea);
    assert_eq!(identity(&w), (77, 1));
}

// covers: rpc:MMOPlayerState_C.ClinetSendInsertPartFrame rpc:MMOPlayerState_C.ClinetRemovePartFrame
#[tokio::test]
async fn a_departure_takes_the_frame_and_writes_its_line() {
    let mut w = wire().await;
    let me = w.viewer();
    let others: Vec<PartyMember> = (1..=4)
        .map(|n| elsewhere(5000 + n, &format!("Other{n}")))
        .collect();
    let mut members = vec![&me];
    members.extend(&others);
    w.changed(&view(4, &members), PartyCause::Joined, &others[3]);
    w.records().await;
    let mut version = 4;
    for (cause, line) in [
        (PartyCause::Kicked, EPlayerStateMessageType::PartyKick),
        (PartyCause::Left, EPlayerStateMessageType::PartyLeft),
        (PartyCause::Lost, EPlayerStateMessageType::PartyDisconet),
    ] {
        let gone = members.pop().unwrap();
        version += 1;
        let mark = w.mark();
        w.changed(&view(version, &members), cause, gone);
        let removed = w.calls::<ps::ClinetRemovePartFrameParams>(mark);
        assert_eq!(
            removed,
            [ps::ClinetRemovePartFrameParams {
                id: Some(gone.player_id)
            }]
        );
        assert_eq!(lines(&w.records().await), [(line, gone.name.clone())]);
    }
    assert_eq!(members.len(), 2, "vacuum guard: three departures");
}

/// The viewer itself is kicked: every frame goes, it is in no party any more, and who sees it is told.
#[tokio::test]
async fn a_kicked_player_is_in_no_party() {
    let mut w = wire().await;
    let (me, bea, cem) = (w.viewer(), elsewhere(5001, "Bea"), elsewhere(5002, "Cem"));
    w.changed(&view(2, &[&bea, &cem, &me]), PartyCause::Joined, &me);
    w.records().await;
    let mark = w.mark();
    w.changed(&view(3, &[&bea, &cem]), PartyCause::Kicked, &me);
    let removed: Vec<_> = w
        .calls::<ps::ClinetRemovePartFrameParams>(mark)
        .iter()
        .map(|p| p.id.unwrap())
        .collect();
    assert_eq!(removed, [bea.player_id, cem.player_id, me.player_id]);
    let records = w.records().await;
    assert_eq!(
        lines(&records),
        [(EPlayerStateMessageType::PartyKick, me.name.clone())]
    );
    assert_eq!(
        sorted(records),
        sorted(vec![membership(w.actor(w.h.viewer), NO_PARTY, false)])
    );
    assert_eq!(w.h.instance.party_of(me.character), None);
}

#[tokio::test]
async fn a_new_leader_brings_the_roster_again() {
    let mut w = wire().await;
    let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.records().await;
    let mark = w.mark();
    let mut promoted = view(2, &[&bea, &me]);
    promoted.leader = me.character;
    w.changed(&promoted, PartyCause::Promoted, &me);
    let rosters = w.calls::<ps::ClinetSendPartFrameParams>(mark);
    assert_eq!(rosters.len(), 1);
    assert_eq!(rosters[0].leader_id, Some(me.player_id));
    let records = w.records().await;
    assert_eq!(records, [membership(w.actor(w.h.viewer), PARTY.0, true)]);
}

#[tokio::test]
async fn a_disbanded_party_is_gone_for_its_members() {
    let mut w = wire().await;
    let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.records().await;
    let mark = w.mark();
    w.party(PartyInput::Update(PartyUpdate::Ended {
        id: PARTY,
        members: vec![bea.character, me.character],
        end: PartyEnd::Disbanded,
    }));
    assert_eq!(w.calls::<ps::ClinetRemovePartFrameParams>(mark).len(), 2);
    assert_eq!(
        lines(&w.records().await),
        [(EPlayerStateMessageType::PartyDisband, "Bea".to_owned())]
    );
    assert_eq!(w.h.instance.party_of(me.character), None);
}

#[tokio::test]
async fn an_older_version_is_ignored() {
    let mut w = wire().await;
    let (me, bea, cem) = (w.viewer(), elsewhere(5001, "Bea"), elsewhere(5002, "Cem"));
    let newest = view(5, &[&bea, &cem, &me]);
    w.changed(&newest, PartyCause::Joined, &me);
    w.records().await;
    let mark = w.mark();
    for version in [4, 5] {
        w.changed(&view(version, &[&bea, &me]), PartyCause::Left, &cem);
    }
    let held = w.h.instance.party_of(me.character).unwrap();
    assert_eq!((held.version, held.members.len()), (5, 3));
    assert_eq!(w.calls::<ps::ClinetRemovePartFrameParams>(mark).len(), 0);
    assert_eq!(w.records().await, []);
}

/// What a full queue lost comes back as a state: the frames of the old party go, the new one is shown.
#[tokio::test]
async fn a_state_replaces_what_the_instance_knew() {
    let mut w = wire().await;
    let (me, bea, cem) = (w.viewer(), elsewhere(5001, "Bea"), elsewhere(5002, "Cem"));
    let other_id = w.beside("Dan");
    let dan = w.member(other_id);
    w.changed(&view(2, &[&bea, &me, &dan]), PartyCause::Joined, &dan);
    let mark = w.mark();
    let now = view(6, &[&cem, &me, &dan]);
    let state = |character| PartyState {
        character,
        party: Some(now.clone()),
        invite: None,
    };
    // The viewer is not the first one: the state of the other member must not hide the change.
    w.party(PartyInput::State(vec![
        state(dan.character),
        state(me.character),
    ]));
    assert_eq!(w.calls::<ps::ClinetRemovePartFrameParams>(mark).len(), 3);
    let rosters = w.calls::<ps::ClinetSendPartFrameParams>(mark);
    assert_eq!(rosters.len(), 1);
    assert_eq!(rosters[0].leader_id, Some(cem.player_id));
    // The same state again shows nothing new.
    let mark = w.mark();
    w.party(PartyInput::State(vec![state(me.character)]));
    assert_eq!(w.calls::<ps::ClinetSendPartFrameParams>(mark).len(), 0);
    // And one without a party ends it.
    w.party(PartyInput::State(vec![PartyState {
        character: me.character,
        party: None,
        invite: None,
    }]));
    assert_eq!(w.h.instance.party_of(me.character), None);
    assert!(w.h.instance.party_of(dan.character).is_some());
}

/// The health of a member in another instance: first the roster's, then what World passes on.
#[tokio::test]
async fn the_frame_of_a_member_elsewhere_shows_its_health() {
    let mut w = wire().await;
    let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.records().await;
    w.party(PartyInput::Vitals {
        party: PARTY,
        who: bea.character,
        vitals: vitals(120),
    });
    let records = w.records().await;
    let [TcpMessage::PartyMemberHpUpdate(update)] = records.as_slice() else {
        panic!("{records:?}");
    };
    assert_eq!(
        (update.character_id, update.max_hp, update.hp),
        (5001, 8400, 120)
    );
    let held = w.h.instance.party_of(me.character).unwrap();
    assert_eq!(held.member(bea.character).unwrap().vitals, vitals(120));
}

/// The health and mana of a member here reach the other members at once, and nobody else.
#[tokio::test]
async fn hp_mp_and_status_reach_the_members_only() {
    let mut w = wire().await;
    let (bea_id, dan_id) = (w.beside("Bea"), w.beside("Dan"));
    let (me, bea, dan) = (w.viewer(), w.member(bea_id), w.member(dan_id));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.records().await;
    for id in [bea_id, dan_id] {
        let unit = &mut w.h.instance.player_mut(id).unwrap().unit;
        unit.health -= 5;
        unit.mana -= 3;
    }
    w.h.ack();
    let of = |records: &[TcpMessage], who: &PartyMember| {
        let who = u32::try_from(who.player_id).unwrap();
        records
            .iter()
            .filter(|msg| match msg {
                TcpMessage::PartyMemberHpUpdate(u) => u.character_id == who,
                TcpMessage::PartyMemberMpUpdate(u) => u.character_id == who,
                TcpMessage::PartyMemberStatusUpdate(u) => u.character_id == who,
                _ => false,
            })
            .count()
    };
    let records = w.records().await;
    assert_eq!((of(&records, &bea), of(&records, &dan)), (2, 0));

    // A speed buff of each ends: only the member's s2c 0x08/0x03 comes.
    for id in [bea_id, dan_id] {
        end_speed_buff(&mut w, id);
    }
    let records: Vec<TcpMessage> = w
        .records()
        .await
        .into_iter()
        .filter(|msg| matches!(msg, TcpMessage::PartyMemberStatusUpdate(_)))
        .collect();
    assert_eq!((of(&records, &bea), of(&records, &dan)), (1, 0));
}

/// The player has a running speed buff, and a cure ends it.
fn end_speed_buff(w: &mut Wire, id: PlayerId) {
    let unit = UnitRef::Player(id);
    let (magic, kind) = (MagicId(common::SPRINT), BuffType::SPEED);
    let ends_at = w.h.clock.now() + Duration::from_secs(60);
    w.h.instance.player_mut(id).unwrap().unit.buffs.apply(Buff {
        magic,
        kind,
        ends_at,
        caster: unit,
        applied: AppliedAmounts::default(),
        debuff: false,
        speed_percent: 150,
    });
    w.h.instance.apply(&mut vec![Effect::RemoveBuff {
        unit,
        kind,
        magic,
        reason: BuffEnd::Cured,
    }]);
    w.h.ack();
}

/// World is told at once, then at most every two seconds, and only what changed.
#[tokio::test]
async fn vitals_are_sent_at_most_every_two_seconds() {
    let mut w = wire().await;
    let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.commands();
    let mut sent = Vec::new();
    for step in 0..40 {
        // 40 steps of 100 ms; the health moves in the first 30.
        if step < 30 {
            w.h.instance.player_mut(w.h.viewer).unwrap().unit.health = 40 - step;
        }
        w.h.ack();
        for (by, command) in w.commands() {
            let PartyCommand::Vitals(vitals) = command else {
                panic!("{command:?}");
            };
            assert_eq!(by.character, me.character);
            let health = w.viewer().vitals.hp;
            assert_eq!(vitals.hp, health, "the values of that moment");
            sent.push(step);
        }
        w.h.clock.advance(Duration::from_millis(100));
    }
    assert_eq!(sent, [0, 20]);
}

/// A new level goes to World once, and comes back to the members as their frame's level.
// covers: rpc:MMOPlayerState_C.ClinetSendPlayerLevel
#[tokio::test]
async fn a_level_up_reaches_the_other_members() {
    let mut w = wire().await;
    let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.commands();
    let level = w.h.instance.player(w.h.viewer).unwrap().player.level + 1;
    w.h.instance.player_mut(w.h.viewer).unwrap().level = level;
    w.h.ack();
    w.h.ack();
    let refreshed = w.commands();
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].1, PartyCommand::Refresh);
    assert_eq!(i32::from(refreshed[0].0.level), level);

    w.records().await;
    let mark = w.mark();
    let higher = PartyMember {
        awake_level: 8,
        vitals: PartyVitals {
            max_hp: 9000,
            ..bea.vitals
        },
        ..bea.clone()
    };
    w.changed(&view(2, &[&higher, &me]), PartyCause::Refreshed, &bea);
    assert_eq!(
        w.calls::<ps::ClinetSendPlayerLevelParams>(mark),
        [ps::ClinetSendPlayerLevelParams {
            id: Some(bea.player_id),
            new_player_lvel: Some(85),
            new_player_awake_lvel: Some(8),
        }]
    );
    let records = w.records().await;
    assert!(
        records
            .iter()
            .any(|msg| matches!(msg, TcpMessage::PartyMemberHpUpdate(u) if u.max_hp == 9000)),
        "the higher maximum comes with it: {records:?}"
    );
}

/// Each request of the client goes to World as its command, in order.
// covers: tcp:0x27:party_invite tcp:0x27:party_invite_accept tcp:0x27:party_invite_decline
// covers: tcp:0x27:party_leave tcp:0x27:party_disband tcp:0x27:party_kick_member
// covers: tcp:0x27:party_change_leader
#[tokio::test]
async fn the_requests_of_the_client_reach_world() {
    let mut w = wire().await;
    let me = w.viewer();
    w.commands();
    for msg in [
        TcpMessage::PartyInvite(ro_protocol::tcp::PartyInvite { user_id: 5001 }),
        TcpMessage::PartyInviteAccept(PartyInviteAccept { invite_part_id: 77 }),
        TcpMessage::PartyInviteDecline(PartyInviteDecline { invite_part_id: 78 }),
        TcpMessage::PartyKickMember(PartyKickMember { member_id: 5002 }),
        TcpMessage::PartyChangeLeader(PartyChangeLeader {
            new_leader_id: 5003,
        }),
        TcpMessage::PartyLeave(PartyLeave {}),
        TcpMessage::PartyDisband(PartyDisband {}),
    ] {
        w.h.send_tcp(msg);
    }
    let (by, commands): (Vec<_>, Vec<_>) = w.commands().into_iter().unzip();
    assert_eq!(
        commands,
        [
            PartyCommand::Invite {
                to: CharacterId(5001),
                mixed_nations: false,
            },
            PartyCommand::Accept(PartyId(77)),
            PartyCommand::Decline(PartyId(78)),
            PartyCommand::Kick(CharacterId(5002)),
            PartyCommand::Promote(CharacterId(5003)),
            PartyCommand::Leave,
            PartyCommand::Disband,
        ]
    );
    assert!(by.iter().all(|by| *by == me));
}

/// A player under a party ban neither invites nor joins (Phase 6 Task 19); what ends its membership stays open.
#[tokio::test]
async fn a_player_under_a_party_ban_makes_and_joins_no_party() {
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    let mut w = wire().await;
    w.commands();
    let ban = PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(w.viewer().character),
        kind: 21,
        starts_at: jiff::Timestamp::UNIX_EPOCH,
        ends_at: None,
    };
    let viewer = w.h.viewer;
    let invite = || TcpMessage::PartyInvite(ro_protocol::tcp::PartyInvite { user_id: 5001 });
    let accept = || TcpMessage::PartyInviteAccept(PartyInviteAccept { invite_part_id: 77 });
    w.h.instance.player_mut(viewer).unwrap().punishments =
        Arc::new(ro_game::moderation::punishment::Punishments::from_rows(&[
            ban,
        ]));
    for msg in [invite(), accept(), TcpMessage::PartyLeave(PartyLeave {})] {
        w.h.send_tcp(msg);
    }
    let commands: Vec<_> = w
        .commands()
        .into_iter()
        .map(|(_, command)| command)
        .collect();
    assert_eq!(commands, [PartyCommand::Leave]);
    // Without it both go to World.
    w.h.instance.player_mut(viewer).unwrap().punishments = Arc::default();
    for msg in [invite(), accept()] {
        w.h.send_tcp(msg);
    }
    assert_eq!(w.commands().len(), 2);
}

#[tokio::test]
async fn a_refusal_and_a_decline_are_told_to_the_player() {
    let mut w = wire().await;
    let me = w.viewer().character;
    w.party(PartyInput::Refused {
        by: me,
        reason: PartyRefusal::PartyFull,
    });
    w.party(PartyInput::Update(PartyUpdate::Declined {
        by: CharacterId(5001),
        name: "Bea".to_owned(),
        to: me,
    }));
    w.world.full.store(true, Ordering::Relaxed);
    w.h.send_tcp(TcpMessage::PartyLeave(PartyLeave {}));
    assert_eq!(
        lines(&w.records().await),
        [
            (
                EPlayerStateMessageType::ErrorMsg,
                PartyRefusal::PartyFull.text().to_owned()
            ),
            (EPlayerStateMessageType::PartyDecline, "Bea".to_owned()),
            (
                EPlayerStateMessageType::ErrorMsg,
                PartyRefusal::Busy.text().to_owned()
            ),
        ]
    );
}

/// Ten requests in a second are served, the rest is one violation; the next second starts anew.
#[tokio::test]
async fn a_flood_of_requests_stays_in_the_instance() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let mut w = wire_recorded(Some(&recorder)).await;
    w.commands();
    for _ in 0..25 {
        w.h.send_tcp(TcpMessage::PartyLeave(PartyLeave {}));
    }
    assert_eq!(w.commands().len(), 10);
    let counted = handle
        .render()
        .lines()
        .find(|line| line.starts_with("ro_violations_total") && line.contains("flood_rate"))
        .and_then(|line| line.rsplit(' ').next()?.parse::<f64>().ok());
    assert_eq!(counted, Some(1.0));
    w.h.clock.advance(Duration::from_secs(1));
    w.h.send_tcp(TcpMessage::PartyLeave(PartyLeave {}));
    assert_eq!(w.commands().len(), 1);
}

/// A logout gives the place up; a lost connection leaves it to World's time.
#[tokio::test]
async fn only_a_logout_leaves_the_party() {
    for (reason, leaves) in [(LeaveReason::Disconnected, 0), (LeaveReason::Logout, 1)] {
        let mut w = wire().await;
        let (me, bea) = (w.viewer(), elsewhere(5001, "Bea"));
        w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
        w.commands();
        let (character, admission) = (w.h.character, w.h.admission);
        w.h.input(InstanceInput::PlayerLeave {
            character,
            admission,
            reason,
        });
        let sent: Vec<PartyCommand> = w.commands().into_iter().map(|(_, c)| c).collect();
        assert_eq!(sent, vec![PartyCommand::Leave; leaves], "{reason:?}");
        assert_eq!(w.h.instance.party_of(me.character), None);
    }
}

/// Phase 6 Task 7: the end of a buff on a member takes its icon off the party list: s2c 0x08/0x04 with the
/// member's id and the skill, to the members here and the member itself (its value source names the own id);
/// a player outside the party, or one without a party, sends none.
// covers: tcp:0x08:party_member_remove_skill
#[tokio::test]
async fn the_end_of_a_buff_takes_its_icon_off_the_party_list() {
    let mut w = wire().await;
    let (bea_id, dan_id) = (w.beside("Bea"), w.beside("Dan"));
    let (me, bea, dan) = (w.viewer(), w.member(bea_id), w.member(dan_id));
    let viewer = w.h.viewer;
    let removed = |records: Vec<TcpMessage>| -> Vec<(u32, u32)> {
        records
            .into_iter()
            .filter_map(|msg| match msg {
                TcpMessage::PartyMemberRemoveSkill(r) => Some((r.character_id, r.skill_num)),
                _ => None,
            })
            .collect()
    };
    // Without a party nothing comes.
    end_speed_buff(&mut w, viewer);
    assert_eq!(removed(w.h.tcp.drain().await), []);

    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.h.tcp.drain().await;
    let sprint = u32::try_from(common::SPRINT).unwrap();
    let id_of = |m: &PartyMember| u32::try_from(m.player_id).unwrap();
    for id in [bea_id, dan_id] {
        end_speed_buff(&mut w, id);
    }
    assert_eq!(
        removed(w.h.tcp.drain().await),
        [(id_of(&bea), sprint)],
        "the member's, not the stranger's ({})",
        dan.name
    );
    end_speed_buff(&mut w, viewer);
    assert_eq!(removed(w.h.tcp.drain().await), [(id_of(&me), sprint)]);
}

/// A running speed buff of `magic` on the player `id` (no record: set directly).
fn speed_buff_on(w: &mut Wire, id: PlayerId, magic: MagicId) {
    let ends_at = w.h.clock.now() + Duration::from_secs(60);
    w.h.instance.player_mut(id).unwrap().unit.buffs.apply(Buff {
        magic,
        kind: BuffType::SPEED,
        ends_at,
        caster: UnitRef::Player(id),
        applied: AppliedAmounts::default(),
        debuff: false,
        speed_percent: 150,
    });
}

/// Phase 6 Task 7, the skill depot of the party list (RE batch 15: `syncPlayerId` the member's character id,
/// `syncIsRemoved` false to add): with the roster the client gets each member's running buffs
/// (`Client_SyncAllPartySkillDepot`, one call per member here that has one), and a buff that lands later on a
/// member comes as `Client_SyncPartySkillDepot`. A player outside the party is not shown.
// covers: rpc:MMOPlayerState_C.Client_SyncAllPartySkillDepot rpc:MMOPlayerState_C.Client_SyncPartySkillDepot
#[tokio::test]
async fn the_party_list_shows_the_buffs_of_the_members() {
    let mut w = wire().await;
    let (bea_id, dan_id) = (w.beside("Bea"), w.beside("Dan"));
    let (me, bea) = (w.viewer(), w.member(bea_id));
    let sprint = MagicId(common::SPRINT);
    speed_buff_on(&mut w, bea_id, sprint);
    speed_buff_on(&mut w, dan_id, sprint);
    let mark = w.mark();
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.h.ack();
    let all = w.calls::<ps::ClientSyncAllPartySkillDepotParams>(mark);
    assert_eq!(all.len(), 1, "the member with a buff, nobody else: {all:?}");
    assert_eq!(all[0].sync_player_id, Some(bea.player_id));
    assert_eq!(all[0].sync_skill_ids, Some(vec![common::SPRINT]));

    let mark = w.mark();
    let buff = |id: PlayerId, magic: MagicId, now: std::time::Instant| Buff {
        magic,
        kind: BuffType::DEFENCE,
        ends_at: now + Duration::from_secs(60),
        caster: UnitRef::Player(id),
        applied: AppliedAmounts::default(),
        debuff: false,
        speed_percent: 100,
    };
    let now = w.h.clock.now();
    w.h.instance.apply(&mut vec![
        Effect::ApplyBuff {
            to: UnitRef::Player(bea_id),
            buff: buff(bea_id, MagicId(7), now),
        },
        Effect::ApplyBuff {
            to: UnitRef::Player(dan_id),
            buff: buff(dan_id, MagicId(7), now),
        },
    ]);
    w.h.ack();
    let one = w.calls::<ps::ClientSyncPartySkillDepotParams>(mark);
    let shown: Vec<_> = one
        .iter()
        .map(|c| (c.sync_player_id, c.sync_skill_id, c.sync_is_removed))
        .collect();
    assert_eq!(shown, [(Some(bea.player_id), Some(7), false)]);
}

impl Wire {
    /// A call of the viewer's controller, then an acknowledged tick.
    fn controller_rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pc_channel();
        let call = ue_client::call(rpc, &udp::MMO_PLAYER_CONTROLLER_C);
        let bunch = self.h.client.actor_calls(channel, true, &[call]);
        self.h.send(&[bunch]);
        self.h.ack();
    }
}

/// Phase 6 Task 7: `autoParty` (no parameters) asks for the group search, whose queue and answer are Phase 7's
/// (`docs/phase-6/re-party.md` P6-R5 (a)). Here it is decoded and counted with the party requests: ten in a
/// second pass, the rest is one flood violation.
// covers: rpc:MMOPlayerController_C.autoParty
#[tokio::test]
async fn the_group_search_request_is_counted_with_the_party_requests() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let mut w = wire_recorded(Some(&recorder)).await;
    for _ in 0..12 {
        w.controller_rpc(&ro_protocol::rpcs::mmo_player_controller_c::AutoPartyParams {});
    }
    let counted = |kind: &str| {
        handle
            .render()
            .lines()
            .find(|line| line.starts_with("ro_violations_total") && line.contains(kind))
            .and_then(|line| line.rsplit(' ').next()?.parse::<f64>().ok())
    };
    assert_eq!(counted("flood_rate"), Some(1.0));
    // A kind that was never counted has no line, or a line of 0.
    assert_eq!(counted("malformed_packet").unwrap_or(0.0), 0.0);
    assert_eq!(counted("unexpected_message").unwrap_or(0.0), 0.0);
}

/// K384 (1), (3): the zone's chat copies (the TCP 0x27 receive records and the four message RPCs of the social
/// component) and the four loot and move messages of the pawn that no recording shows are never sent. A party
/// session with a member beside the viewer and three seconds of ticks: none of them reaches the client.
// covers: tcp:0x27:chat_say_receive tcp:0x27:chat_yell_receive tcp:0x27:chat_general_receive
// covers: tcp:0x27:chat_clan_receive tcp:0x27:chat_private_receive
// covers: rpc:SocialSystemComponent_C.Client_CreateMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceiveLocalMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceiveNetworkMessage
// covers: rpc:SocialSystemComponent_C.Client_ReceivePMMessage
// covers: rpc:ModularPlayerCharacter_C.ReceiveLoot
// covers: rpc:ModularPlayerCharacter_C.MoveItemFailed rpc:ModularPlayerCharacter_C.MultiCastAHPazar
#[tokio::test]
async fn no_zone_chat_copy_or_unsent_loot_message_reaches_the_client() {
    // The group this test proves, read from the generated table (vacuum guard: the 12 rows of K384; K404 (2)
    // took `LootError` out of it).
    let rows = unsent::rows("K384", "");
    assert_eq!(rows.len(), 12, "{rows:?}");

    let mut w = wire().await;
    let bea_id = w.beside("Bea");
    let (bea, me) = (w.member(bea_id), w.viewer());
    w.changed(&view(3, &[&bea, &me]), PartyCause::Joined, &me);
    let tick = Duration::from_millis(1000 / u64::from(zone_join::TICK_HZ));
    for _ in 0..90 {
        w.h.clock.advance(tick);
        w.h.ack();
    }
    let tcp = w.h.tcp.drain().await;

    let seen = unsent::Seen::read(&w.h, &tcp);
    // Vacuum guard: the party's own record arrived.
    assert!(
        seen.has("tcp:0x27:party_membership_set"),
        "{:?}",
        seen.records
    );
    for row in &rows {
        assert!(!seen.has(row), "{row}");
    }
    let checked = seen.assert_none_never_sent();
    assert!(checked >= rows.len(), "{checked}");
}

/// K386: the s2c 0x84 records (HP, MP, rest state, invisibility, merchant state, helper, team, AI HP turn) are never sent: the
/// client reads them only with its console setting `p.SocketReplication` on, and the same fields go as UDP
/// properties. A party session with a member beside the viewer: none of them reaches the client.
// covers: tcp:0x84:actor_hp_update
// covers: tcp:0x84:actor_hp_update_alt
// covers: tcp:0x84:actor_res_hp_type_update
// covers: tcp:0x84:actor_mp_update
// covers: tcp:0x84:actor_mp_update_alt
// covers: tcp:0x84:actor_invisibility_update
// covers: tcp:0x84:actor_player_helper_flag_update
// covers: tcp:0x84:actor_team_id_update
// covers: tcp:0x84:actor_ai_hp_turn_update tcp:0x84:actor_merchant_state_update
#[tokio::test]
async fn no_actor_record_of_0x84_reaches_the_client() {
    // The group this test proves, read from the generated table (vacuum guard: the ten rows of K386).
    let rows = unsent::rows("K386", "tcp:0x84:");
    assert_eq!(rows.len(), 10, "{rows:?}");

    let mut w = wire().await;
    let bea_id = w.beside("Bea");
    let (bea, me) = (w.member(bea_id), w.viewer());
    w.changed(&view(3, &[&bea, &me]), PartyCause::Joined, &me);
    let tick = Duration::from_millis(1000 / u64::from(zone_join::TICK_HZ));
    for _ in 0..90 {
        w.h.clock.advance(tick);
        w.h.ack();
    }
    let tcp = w.h.tcp.drain().await;

    let seen = unsent::Seen::read(&w.h, &tcp);
    // Vacuum guard: the party's own record arrived.
    assert!(
        seen.has("tcp:0x27:party_membership_set"),
        "{:?}",
        seen.records
    );
    for row in &rows {
        assert!(!seen.has(row), "{row}");
    }
    let checked = seen.assert_none_never_sent();
    assert!(checked >= rows.len(), "{checked}");
}

/// K403 (1): the monster location (a client-local call of the quest tracker, R18) and the skill cooldown change
/// (an empty client stub, R16) are never sent. A party session with a member beside the viewer: neither
/// reaches the client.
// covers: rpc:ModularPlayerCharacter_C.ClinetMonsterLocation
// covers: rpc:ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd
#[tokio::test]
async fn no_client_local_record_reaches_the_client() {
    let mine = [
        "rpc:ModularPlayerCharacter_C.ClinetMonsterLocation",
        "rpc:ModularPlayerCharacter_C.Client_UpdateSkillCooldownReduceOrAdd",
    ];
    // Vacuum guard: both are K403 rows of the generated table.
    let rows = unsent::rows("K403", "rpc:");
    for id in mine {
        assert!(rows.contains(&id), "{id} is no K403 row: {rows:?}");
    }

    let mut w = wire().await;
    let bea_id = w.beside("Bea");
    let (bea, me) = (w.member(bea_id), w.viewer());
    w.changed(&view(3, &[&bea, &me]), PartyCause::Joined, &me);
    let tick = Duration::from_millis(1000 / u64::from(zone_join::TICK_HZ));
    for _ in 0..90 {
        w.h.clock.advance(tick);
        w.h.ack();
    }
    let tcp = w.h.tcp.drain().await;

    let seen = unsent::Seen::read(&w.h, &tcp);
    // Vacuum guard: the party's own record arrived.
    assert!(
        seen.has("tcp:0x27:party_membership_set"),
        "{:?}",
        seen.records
    );
    for id in mine {
        assert!(!seen.has(id), "{id}");
    }
    let checked = seen.assert_none_never_sent();
    assert!(checked >= mine.len(), "{checked}");
}

/// K308 (4): the party chat runs over the chat socket (`chatMessage`, type 4), so the zone's s2c 0x27/0x02
/// stays unsent: a second copy would show each line twice. A party with a member beside the viewer and
/// one elsewhere, a member who joins and leaves, then three seconds of ticks: no record of the table
/// reaches the client (`common/never_sent.rs`).
// covers: tcp:0x27:chat_party_message
#[tokio::test]
async fn a_party_gets_no_zone_chat_record() {
    // The group this test proves, read from the generated table (vacuum guard: the K308 row of the
    // zone's party chat).
    let chat = unsent::rows("K308", "tcp:");
    assert_eq!(chat, ["tcp:0x27:chat_party_message"]);

    let mut w = wire().await;
    let bea_id = w.beside("Bea");
    let (bea, cem, me) = (w.member(bea_id), elsewhere(5001, "Cem"), w.viewer());
    w.changed(&view(3, &[&bea, &cem, &me]), PartyCause::Joined, &me);
    let dan = elsewhere(5002, "Dan");
    w.changed(&view(4, &[&bea, &cem, &me, &dan]), PartyCause::Joined, &dan);
    w.changed(&view(5, &[&bea, &cem, &me]), PartyCause::Left, &dan);
    let tick = Duration::from_millis(1000 / u64::from(zone_join::TICK_HZ));
    for _ in 0..90 {
        w.h.clock.advance(tick);
        w.h.ack();
    }
    let tcp = w.h.tcp.drain().await;

    let seen = unsent::Seen::read(&w.h, &tcp);
    // Vacuum guards: the party's records over TCP and on the PlayerState.
    for record in [
        "tcp:0x27:party_membership_set",
        "rpc:MMOPlayerState_C.ClinetSendPartFrame",
        "rpc:MMOPlayerState_C.ClinetSendInsertPartFrame",
        "rpc:MMOPlayerState_C.ClinetRemovePartFrame",
    ] {
        assert!(seen.has(record), "{record}: {:?}", seen.records);
    }
    let checked = seen.assert_none_never_sent();
    assert!(checked >= chat.len(), "{checked}");
}
