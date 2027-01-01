//! The seats of the world fights in the instance: punishment kind 27 (`PunishmentCastleDefenseWar`) keeps a player out
//! of the castle war and kind 28 (`PunishmentTitanWar`) out of the Five Clan fight (P9-523); a player whose clan has a
//! base is told its team's crystal class once per fight (RE FC-CLASS, K394); kind 29 (`PunishmentSevenFold`) keeps a
//! player out of the Sevenfold zone (P11-098).

use std::collections::{BTreeMap, BTreeSet};

use ro_game::event::castle_war::war::{CastleWarView, WarStatus};
use ro_game::event::five_clan::{CRYSTAL_CLASS, FiveClanView};
use ro_game::event::sevenfold::{SevenfoldStatus, SevenfoldView};
use ro_game::social::{Asker, Projection, Receipt, SocialDelivery, SocialInput, SocialUpdate};
use ro_protocol::enums::ECastleDefenseWarStatement;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{ClanId, Clock, NpcId};

use super::*;

const WOLVES: ClanId = ClanId(41);

/// A scene whose viewer is a member of [`WOLVES`], the first clan of the ranking, punished by `kind` (none for
/// `None`), and whose instance reports to the returned service end.
async fn member(kind: Option<Kind>) -> (Scene, mpsc::UnboundedReceiver<EventReport>) {
    let mut s = scene(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
    )
    .await;
    let viewer = s.h.viewer;
    let now = Timestamp::from_millisecond(s.h.clock.unix_millis()).unwrap();
    let character = s.h.character;
    let rows: Vec<PunishmentRow> = kind
        .into_iter()
        .map(|kind| PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: Some(now + Duration::from_secs(60)),
        })
        .collect();
    let player = s.h.instance.player_mut(viewer).unwrap();
    player.punishments = Arc::new(Punishments::from_rows(&rows));
    player.clan = Some(Arc::new(ro_game::social::ClanTag {
        id: WOLVES,
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    }));
    player.ranks.knights = 1;
    let (service, heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    (s, heard)
}

/// The zone of the scene's instance.
fn here() -> ZoneId {
    empty_setup().zone
}

/// P9-523, kind 27: the seat the castle war is asked for carries the punishment; kind 28 and no punishment do not,
/// `PunishmentAll` does (the vacuum guard: both answers occur).
#[tokio::test]
async fn a_castle_war_punishment_goes_with_the_seat_request() {
    let cases = [
        (None, false),
        (Some(Kind::PunishmentTitanWar), false),
        (Some(Kind::PunishmentCastleDefenseWar), true),
        (Some(Kind::PunishmentAll), true),
    ];
    for (kind, punished) in cases {
        let (mut s, mut heard) = member(kind).await;
        let view = CastleWarView {
            status: WarStatus {
                statement: ECastleDefenseWarStatement::Running,
                next_change: None,
                holder: None,
            },
            owner_clan_name: String::new(),
            zone: Some(here()),
            level_path: Some(empty_setup().level_path),
            holder_alliance: None,
        };
        s.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
        let asked: Vec<bool> = std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::WarEntry {
                    clan, is_punished, ..
                } => {
                    assert_eq!(clan.map(|(clan, _)| clan.id), Some(WOLVES));
                    Some(is_punished)
                }
                _ => None,
            })
            .collect();
        assert_eq!(asked, [punished], "{kind:?}");
    }
}

/// K399 (1): the castle war runs on its own level of its zone (zone 5000's event level `L_CastleDefenceWar`); an instance
/// of the same zone on another level (Narungard's channels) asks no seat for its players. Vacuum guard: on the instance's
/// own level the seat is asked.
#[tokio::test]
async fn a_war_on_another_level_of_the_zone_asks_no_seat() {
    for (level, asks) in [
        (
            "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar".to_owned(),
            false,
        ),
        (empty_setup().level_path, true),
    ] {
        let (mut s, mut heard) = member(None).await;
        let view = CastleWarView {
            status: WarStatus {
                statement: ECastleDefenseWarStatement::Running,
                next_change: None,
                holder: None,
            },
            owner_clan_name: String::new(),
            zone: Some(here()),
            level_path: Some(level.clone()),
            holder_alliance: None,
        };
        s.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
        let seats = std::iter::from_fn(|| heard.try_recv().ok())
            .filter(|report| matches!(report, EventReport::WarEntry { .. }))
            .count();
        assert_eq!(seats, usize::from(asks), "{level}");
    }
}

/// K399 (1): the castle war is fought in a room; a player it puts out (here one without a clan) goes home as one that
/// leaves the room, and the leave does not count as its own. Vacuum guard: nothing leaves before the war runs.
#[tokio::test]
async fn a_player_put_out_of_the_war_room_goes_home() {
    let mut s = scene(
        Script::default(),
        true,
        festival(None, RunMemory::default()),
    )
    .await;
    let character = s.h.character;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    let left = |heard: &mut mpsc::UnboundedReceiver<EventReport>| -> Vec<(i64, bool, bool)> {
        std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::Left {
                    room,
                    character: who,
                    is_inside,
                    counts,
                } if who == character => Some((room.0, is_inside, counts)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(left(&mut heard), [], "vacuum guard: no war yet");
    let view = CastleWarView {
        status: WarStatus {
            statement: ECastleDefenseWarStatement::Running,
            next_change: None,
            holder: None,
        },
        owner_clan_name: String::new(),
        zone: Some(here()),
        level_path: Some(empty_setup().level_path),
        holder_alliance: None,
    };
    s.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
    assert_eq!(left(&mut heard), [(7, true, false)]);
}

/// Review event-3: the director tells every instance the clans the castle war takes no part of any more; their players
/// with a seat go home from the war's room as ones put out. Vacuum guard: the word about another clan moves nobody.
#[tokio::test]
async fn the_players_of_a_clan_the_war_put_out_go_home() {
    let mut s = scene(
        Script::default(),
        true,
        festival(None, RunMemory::default()),
    )
    .await;
    let viewer = s.h.viewer;
    let character = s.h.character;
    let player = s.h.instance.player_mut(viewer).unwrap();
    player.clan = Some(Arc::new(ro_game::social::ClanTag {
        id: WOLVES,
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    }));
    player.ranks.knights = 1;
    let (service, mut heard) = EventReporter::channel();
    s.h.input(InstanceInput::Event(EventInput::Connect(service)));
    // The viewer's seat requests, and its leaves as (room, is inside, counts).
    let reports =
        |heard: &mut mpsc::UnboundedReceiver<EventReport>| -> (usize, Vec<(i64, bool, bool)>) {
            let mut seats = 0;
            let mut left = Vec::new();
            while let Ok(report) = heard.try_recv() {
                match report {
                    EventReport::WarEntry { character: who, .. } if who == character => seats += 1,
                    EventReport::Left {
                        room,
                        character: who,
                        is_inside,
                        counts,
                    } if who == character => left.push((room.0, is_inside, counts)),
                    _ => {}
                }
            }
            (seats, left)
        };
    let view = CastleWarView {
        status: WarStatus {
            statement: ECastleDefenseWarStatement::Running,
            next_change: None,
            holder: None,
        },
        owner_clan_name: String::new(),
        zone: Some(here()),
        level_path: Some(empty_setup().level_path),
        holder_alliance: None,
    };
    s.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
    assert_eq!(
        reports(&mut heard),
        (1, Vec::new()),
        "vacuum guard: seated, inside"
    );
    s.h.input(InstanceInput::Event(EventInput::PutOutClans {
        clans: vec![ClanId(7)],
    }));
    assert_eq!(reports(&mut heard), (0, Vec::new()), "another clan");
    s.h.input(InstanceInput::Event(EventInput::PutOutClans {
        clans: vec![WOLVES],
    }));
    assert_eq!(reports(&mut heard), (0, vec![(7, true, false)]));
}

/// A running Five Clan fight in this zone, with `bases`.
fn fight(bases: BTreeMap<u8, ClanId>) -> FiveClanView {
    FiveClanView {
        is_running: true,
        is_fighting: true,
        boss_due: false,
        zone: Some(here()),
        crystal_npc: NpcId(4317),
        boss_npc: NpcId(21005),
        dead_out: Duration::from_secs(120),
        bases,
        out: BTreeSet::new(),
        out_characters: BTreeSet::new(),
    }
}

/// P9-523, kind 28: the base the Five Clan fight is asked for carries the Titan War punishment; kind 27 does not.
#[tokio::test]
async fn a_titan_war_punishment_goes_with_the_base_request() {
    let cases = [
        (None, false),
        (Some(Kind::PunishmentCastleDefenseWar), false),
        (Some(Kind::PunishmentTitanWar), true),
    ];
    for (kind, punished) in cases {
        let (mut s, mut heard) = member(kind).await;
        s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight(
            BTreeMap::new(),
        )))));
        let asked: Vec<bool> = std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::FiveClanEntry {
                    clan, is_punished, ..
                } => {
                    assert_eq!(
                        clan.map(|clan| (clan.id, clan.place)),
                        Some((WOLVES, Some(1)))
                    );
                    Some(is_punished)
                }
                _ => None,
            })
            .collect();
        assert_eq!(asked, [punished], "{kind:?}");
    }
}

/// RE FC-CLASS and the level export v10: once its clan has a base, the player's pawn is told the class of the arena's
/// crystals (`ATeam_Kristal_C`, a class reference) whatever its base; once per fight, and not before the base.
// covers: rpc:ModularPlayerCharacter_C.SetFiveClanCrystalClass
#[tokio::test]
async fn the_pawn_is_told_the_crystal_class_once() {
    for base in [1, 2] {
        let (mut s, _heard) = member(None).await;
        let pawn_channel = s.h.pawn_channel();
        let mark = s.h.client.delivered.len();
        s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight(
            BTreeMap::new(),
        )))));
        s.h.ack();
        assert!(
            s.h.calls_since::<pawn::SetFiveClanCrystalClassParams>(mark, pawn_channel)
                .is_empty(),
            "no base yet"
        );
        for _ in 0..2 {
            s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight(
                [(base, WOLVES)].into(),
            )))));
            s.h.ack();
        }
        let told =
            s.h.calls_since::<pawn::SetFiveClanCrystalClassParams>(mark, pawn_channel);
        assert_eq!(told.len(), 1, "base {base}: {told:?}");
        let path = ro_game::craft::fishing::asset_object(CRYSTAL_CLASS).unwrap();
        let guid =
            s.h.instance
                .zone()
                .unwrap()
                .netguids()
                .find_static(&path)
                .unwrap();
        assert_eq!(
            told[0].crystal_class.as_ref().map(|class| class.net_guid),
            Some(ro_protocol::ue::ObjectRef::new(guid.0).net_guid),
            "base {base}"
        );
    }
}

/// The official rules: a death on the Titan's Arena map costs a death right, so it goes to the director with the
/// instance; a death while no fight runs here goes nowhere (the vacuum guard).
#[tokio::test]
async fn a_death_in_the_arena_goes_to_the_director() {
    use ro_game::effect::Effect;
    use ro_game::unit::UnitRef;
    for running in [false, true] {
        let (mut s, mut heard) = member(None).await;
        let view = FiveClanView {
            is_running: running,
            ..fight(BTreeMap::new())
        };
        s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(view))));
        let viewer = s.h.viewer;
        s.h.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Player(viewer),
            killer: None,
        }]);
        s.h.ack();
        let deaths: Vec<CharacterId> = std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::FiveClanDeath { character, .. } => Some(character),
                _ => None,
            })
            .collect();
        let expected: Vec<CharacterId> = if running {
            vec![s.h.character]
        } else {
            Vec::new()
        };
        assert_eq!(deaths, expected, "running {running}");
    }
}

/// The official rules switch teleports off in Titan's Arena: while the fight runs in the zone the player's teleports
/// are refused as under a teleport punishment, so its client hears `Client_TeleportBlockStatusRep(true)` within the
/// instance's look of a second, and `(false)` once the fight is over (RE-TA-4: a server-side refusal). Vacuum guard: nothing
/// before the fight.
#[tokio::test]
async fn teleports_are_off_while_the_arena_fight_runs() {
    let (mut s, _heard) = member(None).await;
    let pawn_channel = s.h.pawn_channel();
    let mark = s.h.client.delivered.len();
    let pushes = |s: &Scene| -> Vec<bool> {
        s.h.calls_since::<pawn::ClientTeleportBlockStatusRepParams>(mark, pawn_channel)
            .into_iter()
            .map(|call| call.b_status)
            .collect()
    };
    s.h.clock.advance(Duration::from_secs(2));
    s.h.ack();
    assert_eq!(pushes(&s), Vec::<bool>::new(), "vacuum guard: no fight");
    s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(fight(
        BTreeMap::new(),
    )))));
    s.h.clock.advance(Duration::from_secs(2));
    s.h.ack();
    assert_eq!(pushes(&s), [true], "the fight runs");
    let over = FiveClanView {
        is_running: false,
        ..fight(BTreeMap::new())
    };
    s.h.input(InstanceInput::Event(EventInput::FiveClan(Some(over))));
    s.h.clock.advance(Duration::from_secs(2));
    s.h.ack();
    assert_eq!(pushes(&s), [true, false], "the fight is over");
}

/// PN 12.0.0 and PN 12.0.1: in the war's room a player stands on its clan's side: with the holder (Team 1) when its clan
/// holds the castle, else with every other clan (Team 2, friends of each other); while nobody holds it, every clan is a
/// friend of every other.
#[tokio::test]
async fn a_player_of_the_war_stands_on_the_side_of_its_clan() {
    use ro_game::event::castle_war::war::{ATTACKERS, DEFENDERS};
    use ro_game::event::side::EventSide;

    let cases = [
        (Some(WOLVES), EventSide::Team(DEFENDERS)),
        (Some(ClanId(7)), EventSide::Team(ATTACKERS)),
        (None, EventSide::Team(ATTACKERS)),
    ];
    for (holder, side) in cases {
        let (mut s, _heard) = member(None).await;
        let viewer = s.h.viewer;
        assert_eq!(
            s.h.instance
                .player(viewer)
                .unwrap()
                .player
                .unit
                .combat
                .event_side,
            None,
            "vacuum guard: no war, no side"
        );
        let view = CastleWarView {
            status: WarStatus {
                statement: ECastleDefenseWarStatement::Running,
                next_change: None,
                holder,
            },
            owner_clan_name: String::new(),
            zone: Some(here()),
            level_path: Some(empty_setup().level_path),
            holder_alliance: None,
        };
        s.h.input(InstanceInput::Event(EventInput::CastleWar(Some(view))));
        s.h.tick();
        assert_eq!(
            s.h.instance
                .player(viewer)
                .unwrap()
                .player
                .unit
                .combat
                .event_side,
            Some(side),
            "{holder:?}"
        );
    }
}

/// The Sevenfold level of the scene: its own level, as `ro-import level-spawner` names `L_SevenFold` for event −11.
fn sevenfold_here(state: ro_protocol::enums::ESevenFoldState, level: String) -> SevenfoldView {
    SevenfoldView {
        status: SevenfoldStatus {
            state,
            next_change: None,
            owner: None,
        },
        owner_clan_name: String::new(),
        level_path: Some(level),
    }
}

/// The clans' owner answers the viewer's entry with [`WOLVES`]: from then on the instance knows its clan.
fn wolves_known(s: &mut Scene) {
    let character = s.h.character;
    let (lost, _lost) = mpsc::unbounded_channel();
    let tag = Arc::new(ro_game::social::ClanTag {
        id: WOLVES,
        name: "Wolves".to_owned(),
        authority: ro_db::clan::ClanAuthority::Leader,
        grade: 1,
        cape: None,
        alliance: None,
        bonuses: Vec::new(),
    });
    let input = SocialInput::Update(Projection::new(
        1,
        SocialUpdate::Clan(Some(tag)),
        Receipt::new(character, lost),
    ));
    let to = Asker {
        character,
        admission: s.h.admission,
    };
    let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
    s.h.inbound.try_send(delivery).unwrap();
    s.h.tick();
}

/// The Sevenfold place requests the instance sent: (clan, nation, punished).
fn sevenfold_asks(
    heard: &mut mpsc::UnboundedReceiver<EventReport>,
) -> Vec<(Option<ClanId>, ro_content::Nation, bool)> {
    std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            EventReport::SevenfoldEntry {
                clan,
                nation,
                is_punished,
                ..
            } => Some((clan, nation, is_punished)),
            _ => None,
        })
        .collect()
}

/// P11-098, kind 29: in the zone of a running Sevenfold the place the player asks for carries the Sevenfold punishment
/// (`PunishmentSevenFold`), with its clan and nation; kind 27 does not, `PunishmentAll` does. The request waits for the
/// clan: before the clans' owner answers, nothing is asked (a clan member would else lose the clan's minutes).
#[tokio::test]
async fn a_sevenfold_punishment_goes_with_the_place_request() {
    use ro_protocol::enums::ESevenFoldState;
    let cases = [
        (None, false),
        (Some(Kind::PunishmentCastleDefenseWar), false),
        (Some(Kind::PunishmentSevenFold), true),
        (Some(Kind::PunishmentAll), true),
    ];
    for (kind, punished) in cases {
        let (mut s, mut heard) = member(kind).await;
        let nation = s.h.instance.player(s.h.viewer).unwrap().player.nation;
        let view = sevenfold_here(
            ESevenFoldState::JoinableAllPlayers,
            empty_setup().level_path,
        );
        s.h.input(InstanceInput::Event(EventInput::Sevenfold(Some(view))));
        assert_eq!(
            sevenfold_asks(&mut heard),
            [],
            "{kind:?}: the clan is not known yet"
        );
        wolves_known(&mut s);
        assert_eq!(
            sevenfold_asks(&mut heard),
            [(Some(WOLVES), nation, punished)],
            "{kind:?}"
        );
        wolves_known(&mut s);
        assert_eq!(sevenfold_asks(&mut heard), [], "{kind:?}: asked once");
    }
}

/// P11-098: only the occurrence's own level asks, from the monument's wait (the zone is closed, PN 11.0.0) to the last
/// door; a completed occurrence and another level ask nothing. Vacuum guard: the own level while it runs asks once.
#[tokio::test]
async fn sevenfold_asks_on_its_own_level_while_it_runs() {
    use ro_protocol::enums::ESevenFoldState;
    let own = empty_setup().level_path;
    let elsewhere = "/Game/Maps/SevenFold/L_SevenFold".to_owned();
    let cases = [
        (ESevenFoldState::JoinableAllPlayers, elsewhere, 0),
        (ESevenFoldState::Completed, own.clone(), 0),
        (ESevenFoldState::Cancelled, own.clone(), 0),
        (ESevenFoldState::WaitingDestroy, own.clone(), 1),
        (ESevenFoldState::JoinableOnlyOwnerClan, own, 1),
    ];
    for (state, level, asks) in cases {
        let (mut s, mut heard) = member(None).await;
        wolves_known(&mut s);
        assert_eq!(sevenfold_asks(&mut heard), [], "no occurrence yet");
        let view = sevenfold_here(state, level.clone());
        s.h.input(InstanceInput::Event(EventInput::Sevenfold(Some(view))));
        assert_eq!(
            sevenfold_asks(&mut heard).len(),
            asks,
            "{state:?} on {level}"
        );
    }
}

/// P11-098: a player with a place that leaves the instance frees it at the director; one the director put out leaves
/// without a word (it never had a place there). Vacuum guard: the request was made.
#[tokio::test]
async fn a_sevenfold_place_is_freed_when_its_player_leaves() {
    use ro_game::instance::LeaveReason;
    use ro_protocol::enums::ESevenFoldState;
    for is_put_out in [false, true] {
        let (mut s, mut heard) = member(None).await;
        wolves_known(&mut s);
        let view = sevenfold_here(
            ESevenFoldState::JoinableAllPlayers,
            empty_setup().level_path,
        );
        s.h.input(InstanceInput::Event(EventInput::Sevenfold(Some(view))));
        assert_eq!(sevenfold_asks(&mut heard).len(), 1, "vacuum guard");
        let character = s.h.character;
        if is_put_out {
            s.h.input(InstanceInput::Event(EventInput::PutOut { character }));
        }
        s.h.input(InstanceInput::PlayerLeave {
            character,
            admission: s.h.admission,
            reason: LeaveReason::Disconnected,
        });
        s.h.ack();
        let freed: Vec<CharacterId> = std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::SevenfoldLeft { character } => Some(character),
                _ => None,
            })
            .collect();
        let expected: Vec<CharacterId> = if is_put_out {
            Vec::new()
        } else {
            vec![character]
        };
        assert_eq!(freed, expected, "put out {is_put_out}");
    }
}

/// The Sevenfold travel requests the instance sent: (clan, nation, punished).
fn travel_asks(
    heard: &mut mpsc::UnboundedReceiver<EventReport>,
) -> Vec<(Option<ClanId>, ro_content::Nation, bool)> {
    std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            EventReport::SevenfoldTravel {
                clan,
                nation,
                is_punished,
                ..
            } => Some((clan, nation, is_punished)),
            _ => None,
        })
        .collect()
}

/// BATCH18-G (RE 15cb255dc): the gate window's `travel_request` reaches the instance, which asks the director with the
/// player's clan, nation and Sevenfold punishment, at most once a second; the director's no is a line of the system
/// channel, its yes a zone change as through a gate.
#[tokio::test]
async fn the_sevenfold_gate_travel_asks_the_director_and_goes() {
    let (mut s, mut heard) = member(Some(Kind::PunishmentSevenFold)).await;
    let viewer = s.h.viewer;
    let character = s.h.character;
    let nation = s.h.instance.player(viewer).unwrap().player.nation;
    let travel = InstanceInput::Event(EventInput::SevenfoldTravel { character });
    s.h.input(travel);
    assert_eq!(
        travel_asks(&mut heard),
        [(Some(WOLVES), nation, true)],
        "vacuum guard: the request carries kind 29"
    );
    s.h.input(InstanceInput::Event(EventInput::SevenfoldTravel {
        character,
    }));
    assert_eq!(travel_asks(&mut heard), [], "within a second");
    s.later(Duration::from_millis(1_100));
    s.h.input(InstanceInput::Event(EventInput::SevenfoldTravel {
        character,
    }));
    assert_eq!(travel_asks(&mut heard).len(), 1, "a second later");
    // The director's no.
    let _ = s.h.tcp.drain().await;
    s.h.input(InstanceInput::Event(EventInput::SevenfoldRefused {
        character,
        refusal: ro_game::event::sevenfold::EntryRefusal::Punished,
    }));
    s.h.ack();
    let lines =
        s.h.tcp
            .drain()
            .await
            .into_iter()
            .filter(|m| matches!(m, TcpMessage::WriteLogFromServer(_)))
            .count();
    assert_eq!(lines, 1, "the refusal is one line");
    assert!(!s.h.instance.player(viewer).unwrap().transfer_pending());
    // The director's yes: the player goes, here to the harness's own zone and its nation's town points.
    s.h.input(InstanceInput::Event(EventInput::SevenfoldGo {
        character,
        zone: here(),
    }));
    s.h.ack();
    assert!(s.h.instance.player(viewer).unwrap().transfer_pending());
}

/// RE 9ec40555f: the gate window's `get_info` is answered from the status the instance was told last, with the doors
/// of the Sevenfold event's definition; without a Sevenfold event there is no answer.
#[tokio::test]
async fn the_sevenfold_gate_window_is_answered_from_the_last_status() {
    use ro_content::event::config::EventConfig;
    use ro_game::event::sevenfold::{GateInfo, Owner};
    use ro_protocol::enums::ESevenFoldState;

    // The harness's content has no Sevenfold event: no answer.
    let (mut s, _heard) = member(None).await;
    let (reply, mut answer) = oneshot::channel();
    s.h.input(InstanceInput::Event(EventInput::SevenfoldInfo { reply }));
    assert!(answer.try_recv().is_err(), "no Sevenfold event, no answer");

    let config = r#"{"monument_minutes": 30, "owner_clan_minutes": 5, "owner_nation_minutes": 5,
        "nation_excess_percent": 20}"#;
    let content = common::content_builder(common::dorion())
        .events(EventRows {
            definitions: vec![
                definition(FESTIVAL, "festival", "seasonal", "attach"),
                EventDefinitionRow {
                    duration_minutes: Some(120),
                    configuration: config.to_owned(),
                    ..definition(EventId(-11), "sevenfold", "sevenfold", "attach")
                },
            ],
            ..EventRows::default()
        })
        .build()
        .unwrap();
    assert!(
        content
            .events
            .definitions()
            .any(|d| matches!(d.config, EventConfig::Sevenfold(_))),
        "vacuum guard: the Sevenfold event is in the content"
    );
    let stage = Stage {
        content: Some(content),
        ..Stage::default()
    };
    let mut s = scene_with(
        Script::default(),
        false,
        festival(None, RunMemory::default()),
        stage,
    )
    .await;
    let mut view = sevenfold_here(ESevenFoldState::JoinableOnlyOwnerClan, String::new());
    view.status.owner = Some(Owner {
        clan: Some(WOLVES),
        nation: ro_content::Nation::Elmorad,
    });
    view.owner_clan_name = "Wolves".to_owned();
    view.level_path = None;
    s.h.input(InstanceInput::Event(EventInput::Sevenfold(Some(view))));
    let (reply, mut answer) = oneshot::channel();
    s.h.input(InstanceInput::Event(EventInput::SevenfoldInfo { reply }));
    assert_eq!(
        answer.try_recv().unwrap(),
        GateInfo {
            clan_name: "Wolves".to_owned(),
            faction_name: "Protean".to_owned(),
            faction_color_tag: "<Blue>".to_owned(),
            intervals: ["0-5 min", "5-10 min", "10-120 min"].map(str::to_owned),
        }
    );
}
