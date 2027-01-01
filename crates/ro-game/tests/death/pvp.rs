//! A player's kill by another player (Q1): the zone's PvP loyalty (`content.zone_definition`
//! `loyalty_source` 50, `loyalty_target` −50 in Dorion) with `SendClinetLoyaltyChange`, no
//! experience loss for the victim, the death's multicast to the observers, and the client's
//! same-victim kill limit (`OnDeathNative_Implementation` 0x1457A2840, `SameVictimKillLimit` 50).

use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::{MechanicKey, Nation};
use ro_game::death::pvp::{KillStreak, party_share};
use ro_game::effect::Effect;
use ro_game::event::message::EventInput;
use ro_game::instance::{EventRpc, InstanceInput};
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_game::world::ranking::RankingPeriodId;
use ro_game::world::ranking::message::{RankingInput, RankingReport, RankingReporter, SeasonReset};
use ro_game::zone_ranking::RankingRpc;
use ro_protocol::enums::{AuthorityTypes, EZoneRankWindowType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_util::{CharacterId, Clock, Exp};

use super::{
    apply, content, harness, harness_with, hit, other_player, other_player_with_ids, violations,
};
use crate::remote::{Harness, VIEWER};
use crate::ue_client;

/// The viewer kills `victim` with one hit of its whole HP.
fn kill(h: &mut Harness, victim: PlayerId) {
    let hp = h.instance.player(victim).unwrap().player.unit.health;
    apply(
        h,
        vec![hit(UnitRef::Player(h.viewer), UnitRef::Player(victim), hp)],
    );
}

/// Revives `player` in town (between kills) and ends its spawn protection.
fn revive(h: &mut Harness, player: PlayerId) {
    let at = h.clock.now();
    apply(h, vec![Effect::Revive { player, at }]);
    let p = h.instance.player_mut(player).unwrap();
    assert_eq!(p.unit.life, Life::Alive);
    p.abnormal_type = ro_game::player::AbnormalType::Normal;
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetLoyaltyChange rpc:ModularPlayerCharacter_C.ClinetNativeDeatNotice
#[tokio::test]
async fn pvp_kill_grants_loyalty() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    let (victim, ids) = other_player_with_ids(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    {
        let v = h.instance.player_mut(victim).unwrap();
        v.loyalty = 120;
        v.level = 82;
        v.exp = Exp(super::EXP_BEFORE_DEATH);
    }
    h.update();
    let victim_pawn = h.channel_of(ids.pawn);
    let from = h.client.delivered.len();
    let died_at = h.instance.player(victim).unwrap().player.unit.position;
    kill(&mut h, victim);
    h.ack();
    let dead = h.instance.player(victim).unwrap();
    assert!(matches!(dead.player.unit.life, Life::Dead { .. }));
    assert_eq!(
        dead.death().unwrap().killer,
        Some(UnitRef::Player(h.viewer))
    );
    // No experience loss for a kill by a player (HDKO F15, guessed).
    assert_eq!(dead.death().unwrap().lost_exp, Exp(0));
    assert_eq!(dead.player.loyalty, 70, "the victim loses 50");
    let killer = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(killer.loyalty, 50, "the killer gains 50");
    assert_eq!(killer.loyalty_monthly, 0, "Dorion adds no monthly loyalty");
    assert_eq!(killer.action_points, 8, "`a_player_kill_gives_eight`");
    let points: Vec<pawn::SendClientActionPointsChangeParams> =
        h.calls_since(from, h.pawn_channel());
    let eight = pawn::SendClientActionPointsChangeParams {
        newi_action_points: Some(8),
    };
    assert_eq!(points, vec![eight]);
    let changes: Vec<pawn::SendClinetLoyaltyChangeParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(
        changes,
        vec![pawn::SendClinetLoyaltyChangeParams {
            new_loyalty: Some(50),
            newi_loyalty_monthly: None,
            new_clan_loyalty_amount: None,
        }]
    );
    // The victim's `DeathNotify` reaches the viewer on the victim's pawn channel (the multicast).
    let notify: Vec<pawn::DeathNotifyParams> = h.calls_since(from, victim_pawn);
    assert_eq!(notify, vec![pawn::DeathNotifyParams { new_hp: None }]);
    // The death notice on the viewer's own pawn, as the 14 of Death Valley: `NoticeType` 0
    // (`DeathNoticeCoordinates`, not sent), the names, where the victim died, both nations.
    let notices: Vec<pawn::ClinetNativeDeatNoticeParams> = h.calls_since(from, h.pawn_channel());
    let names =
        |id: PlayerId| ro_protocol::FString::new(&h.instance.player(id).unwrap().player.name);
    assert_eq!(
        notices,
        vec![pawn::ClinetNativeDeatNoticeParams {
            notice_type: None,
            deat_player_name: Some(names(victim)),
            killer_actor: Some(names(h.viewer)),
            location_pf: Some(ro_protocol::ue::Vector {
                x: f64::from(died_at.x),
                y: f64::from(died_at.y),
                z: f64::from(died_at.z),
            }),
            bpp_deat_nation_pf: Some(Nation::Elmorad),
            bpp_killer_nation_pf: Some(Nation::Karus),
        }]
    );
}

/// A death by a monster sends no death notice (the official PvE death, §9).
#[tokio::test]
async fn a_monster_kill_sends_no_death_notice() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let from = h.client.delivered.len();
    super::kill_viewer(&mut h, npc);
    h.ack();
    // Vacuum guard (re-review n-1): the window holds the death, the pawn's one `DeathNotify`.
    assert!(h.instance.player(h.viewer).unwrap().player.is_dead());
    assert_eq!(
        h.calls_since::<pawn::DeathNotifyParams>(from, h.pawn_channel())
            .len(),
        1
    );
    assert!(
        h.calls_since::<pawn::ClinetNativeDeatNoticeParams>(from, h.pawn_channel())
            .is_empty()
    );
    assert!(
        h.calls_since::<pawn::ClinetDeatNoticeParams>(from, h.pawn_channel())
            .is_empty()
    );
}

#[tokio::test]
async fn same_victim_kill_limit_stops_the_reward() {
    let (mut h, _npc, _jobs) =
        harness(content(1500).mechanic_value(MechanicKey::SameVictimKillLimit, "2")).await;
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    let other = other_player(&mut h, VIEWER + Vec3::Y * 200.0, Nation::Elmorad);
    h.instance.player_mut(victim).unwrap().loyalty = 1_000;
    let loyalty = |h: &Harness| h.instance.player(h.viewer).unwrap().player.loyalty;
    for expected in [50, 100, 100] {
        kill(&mut h, victim);
        assert_eq!(loyalty(&h), expected);
        revive(&mut h, victim);
    }
    // The third kill of the same victim was over the limit: neither side changed.
    assert_eq!(h.instance.player(victim).unwrap().player.loyalty, 900);
    let streak = h.instance.player(h.viewer).unwrap().kill_streak().unwrap();
    assert_eq!(streak.count, 3);
    // Another victim starts a new run, rewarded again.
    kill(&mut h, other);
    assert_eq!(loyalty(&h), 150);
    assert_eq!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .kill_streak()
            .unwrap()
            .count,
        1
    );
}

/// The client's gate (`fpl` §2): 1 on a new victim, the count of the same victim after; no reward
/// once it exceeds the limit; 0 is no limit.
#[test]
fn the_streak_counts_the_same_victim_in_a_row() {
    let a = CharacterId(1);
    let b = CharacterId(2);
    let mut streak = KillStreak::after(None, a);
    assert_eq!(streak.count, 1);
    for _ in 1..50 {
        streak = KillStreak::after(Some(streak), a);
    }
    assert_eq!(streak.count, 50);
    assert!(streak.rewarded(50));
    let fifty_one = KillStreak::after(Some(streak), a);
    assert!(!fifty_one.rewarded(50));
    assert!(fifty_one.rewarded(0), "0 is no limit");
    assert_eq!(KillStreak::after(Some(fifty_one), b).count, 1);
}

// covers: rpc:MMOPlayerController_C.Server_GetPlayerRanking rpc:MMOPlayerController_C.Client_GetPlayerRanking
#[tokio::test]
async fn a_kill_stands_in_the_ranking_of_the_zone() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    h.instance.player_mut(victim).unwrap().loyalty = 1_000;
    kill(&mut h, victim);
    h.ack();
    let mut ask = |is_bowl| {
        // Past the shortest time between two questions.
        h.clock.advance(Duration::from_secs(2));
        h.ack();
        let from = h.client.delivered.len();
        let window = EZoneRankWindowType::DefaultRank;
        let viewer = h.viewer;
        h.instance.event_rpc(
            viewer,
            EventRpc::Ranking(RankingRpc::Window { window, is_bowl }),
        );
        h.ack();
        let channel = h.pc_channel();
        let answers: Vec<pc::ClientGetPlayerRankingParams> = h.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params)
                    if name == pc::ClientGetPlayerRankingParams::NAME =>
                {
                    Some(ue_client::decode(&params))
                }
                _ => None,
            })
            .collect();
        let [answer] = answers.as_slice() else {
            panic!("{answers:?}")
        };
        answer.clone()
    };
    let answer = ask(false);
    let rows = answer.lunaskar_ranking.unwrap();
    let [row] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(
        (row.m_i_loyalty_daily, row.m_kill_count, row.m_death_count),
        (50, 1, 0)
    );
    assert_eq!(answer.i_self_ranking_index, Some(1));
    // The victim has a death and no points.
    assert!(answer.protean_ranking.is_none_or(|rows| rows.is_empty()));
    // What counts for the bowl is not known: an empty list, and still an answer.
    let bowl = ask(true);
    assert!(bowl.lunaskar_ranking.is_none_or(|rows| rows.is_empty()));
}

/// The rank window (`Server_GetPlayerRank` on the social component) is answered with `ClinetGetPlayerRank`: the
/// player's own place in the daily ranking of the zone.
// covers: rpc:SocialSystemComponent_C.ClinetGetPlayerRank
#[tokio::test]
async fn the_rank_window_names_the_players_place() {
    use ro_protocol::rpcs::social_system_component_c as social;
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    // The answer goes on the controller's social component, which the server writes once the client entered.
    h.authorize_enter_game();
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    h.instance.player_mut(victim).unwrap().loyalty = 1_000;
    kill(&mut h, victim);
    h.ack();
    h.clock.advance(Duration::from_secs(2));
    h.ack();
    let from = h.client.delivered.len();
    let viewer = h.viewer;
    h.instance
        .event_rpc(viewer, EventRpc::Ranking(RankingRpc::Rank));
    h.ack();
    let answers = h.social_calls_since::<social::ClinetGetPlayerRankParams>(from);
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!(answers[0].rank, Some(1), "the killer leads the day");
}

/// Only a full GM starts the ranking of a zone again: the server asks the account's authority at every call
/// (K240 (5)); anyone else's call is a violation and the ranking stands.
// covers: rpc:SocialSystemComponent_C.Server_RankReset
#[tokio::test]
async fn only_a_full_gm_resets_the_ranking() {
    let (mut h, _npc, _jobs, metrics) = harness_with(content(1500), None).await;
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    h.instance.player_mut(victim).unwrap().loyalty = 1_000;
    kill(&mut h, victim);
    h.ack();
    let viewer = h.viewer;
    let mut refused = 0.0;
    for authority in [
        AuthorityTypes::AuthorityPlayer,
        AuthorityTypes::AuthorityLimitedGameMaster,
    ] {
        h.instance.player_mut(viewer).unwrap().authority = authority;
        h.instance
            .event_rpc(viewer, EventRpc::Ranking(RankingRpc::Reset));
        h.ack();
        refused += 1.0;
        assert_eq!(
            violations(&metrics, "unauthorized_gm"),
            refused,
            "{authority:?}"
        );
        assert_eq!(ranked(&mut h), 1, "{authority:?}: the ranking stands");
    }
    h.instance.player_mut(viewer).unwrap().authority = AuthorityTypes::AuthorityGameMaster;
    h.instance
        .event_rpc(viewer, EventRpc::Ranking(RankingRpc::Reset));
    h.ack();
    assert_eq!(violations(&metrics, "unauthorized_gm"), refused);
    assert_eq!(ranked(&mut h), 0);
}

/// How many of the viewer's nation the daily ranking of the zone names.
fn ranked(h: &mut Harness) -> usize {
    // Past the shortest time between two questions.
    h.clock.advance(Duration::from_secs(2));
    h.ack();
    let from = h.client.delivered.len();
    let (viewer, channel) = (h.viewer, h.pc_channel());
    h.instance.event_rpc(
        viewer,
        EventRpc::Ranking(RankingRpc::Window {
            window: EZoneRankWindowType::DefaultRank,
            is_bowl: false,
        }),
    );
    h.ack();
    let answer: pc::ClientGetPlayerRankingParams = h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .find_map(|item| match item {
            ue_client::Item::Rpc(name, params)
                if name == pc::ClientGetPlayerRankingParams::NAME =>
            {
                Some(ue_client::decode(&params))
            }
            _ => None,
        })
        .expect("an answer");
    answer.lunaskar_ranking.map_or(0, |rows| rows.len())
}

#[tokio::test]
async fn points_between_the_reset_and_its_message_count_for_the_new_season() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    let viewer = h.viewer;
    {
        let player = h.instance.player_mut(viewer).unwrap();
        player.loyalty = 120;
        player.loyalty_monthly = 120;
    }
    let (reports, mut heard) = RankingReporter::channel();
    let (first, second) = (RankingPeriodId(1), RankingPeriodId(2));
    h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::Connect {
            reports,
            season: first,
        },
    )));
    h.ack();
    let character = h.character;
    let mut scores = || {
        let mut scores = Vec::new();
        while let Ok(report) = heard.try_recv() {
            if let RankingReport::Score { score, is_new, .. } = report
                && score.character == character
            {
                scores.push((score.overall, score.season, score.period, is_new));
            }
        }
        scores
    };
    assert_eq!(scores(), [(120, 120, first, true)]);
    // The board held 100 when the season ended.
    h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::NewSeason(Arc::new(SeasonReset {
            closed: first,
            open: second,
            held: [(character, 100)].into(),
        })),
    )));
    h.ack();
    assert_eq!(scores(), [(120, 20, second, false)]);
    let player = &h.instance.player(viewer).unwrap().player;
    assert_eq!(player.loyalty_period, Some(second));
    // Nothing changed: nothing is said.
    h.clock.advance(Duration::from_secs(5));
    h.ack();
    assert!(scores().is_empty());
}

/// The viewer's punishments: one of `kind` from now on for a minute, or none (as World hands them over).
fn punish(h: &mut Harness, kind: Option<ro_protocol::enums::EPunishmentTypes>) {
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    use ro_game::moderation::punishment::Punishments;
    let now = jiff::Timestamp::from_millisecond(h.clock.unix_millis()).unwrap();
    let character = h.character;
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
    h.instance.player_mut(h.viewer).unwrap().punishments = Arc::new(Punishments::from_rows(&rows));
}

/// P9-523, punishment kind 19 (`EarnBPPunishment`, Phase 8 Task 19): a killer punished in battle points gains none
/// for a PvP kill, and the victim's loss stands; under kind 24 the same; under another kind (18, experience) the
/// kill pays as usual, which is the vacuum guard of the row.
#[tokio::test]
async fn a_killer_punished_in_battle_points_gains_none() {
    use ro_protocol::enums::EPunishmentTypes as Kind;
    let cases = [
        (None, 50),
        (Some(Kind::EarnXpPunishment), 50),
        (Some(Kind::EarnBpPunishment), 0),
        (Some(Kind::PunishmentAll), 0),
    ];
    let mut stopped = 0;
    for (kind, gained) in cases {
        let (mut h, _npc, _jobs) = harness(content(1500)).await;
        let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
        h.instance.player_mut(victim).unwrap().loyalty = 120;
        punish(&mut h, kind);
        h.update();
        kill(&mut h, victim);
        h.ack();
        let dead = &h.instance.player(victim).unwrap().player;
        assert!(matches!(dead.unit.life, Life::Dead { .. }), "{kind:?}");
        assert_eq!(dead.loyalty, 70, "{kind:?}: the victim loses 50");
        let killer = &h.instance.player(h.viewer).unwrap().player;
        assert_eq!(killer.loyalty, gained, "{kind:?}");
        if gained == 0 {
            stopped += 1;
        }
    }
    assert_eq!(stopped, 2, "vacuum guard");
}

/// WP-5.5, K413 (6): the killer's whole party shares the kill whatever the distance, each [`party_share`] of the
/// zone's 50 (KO's division, guessed); a dead member gets nothing and does not count.
#[tokio::test]
async fn the_whole_party_of_the_killer_shares_the_kill() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    h.instance.player_mut(victim).unwrap().loyalty = 120;
    let near = other_player(&mut h, VIEWER + Vec3::Y * 9_900.0, Nation::Karus);
    let far = other_player(&mut h, VIEWER + Vec3::Y * 90_000.0, Nation::Karus);
    let dead = other_player(&mut h, VIEWER + Vec3::Y * 500.0, Nation::Karus);
    let party = [h.viewer, near, far, dead];
    let members: Vec<PartyMember> = party
        .iter()
        .map(|id| PartyMember::of(&h.instance.player(*id).unwrap().player).unwrap())
        .collect();
    let who = members.last().unwrap().character;
    let view = PartyView {
        id: PartyId(77),
        leader: members[0].character,
        members,
        version: 1,
    };
    h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who,
        },
    )));
    let viewer = h.instance.player(h.viewer).unwrap().player.character;
    assert_eq!(
        h.instance.party_members_here(viewer),
        party,
        "vacuum guard: the party is here"
    );
    h.update();
    let hp = h.instance.player(dead).unwrap().player.unit.health;
    apply(
        &mut h,
        vec![hit(UnitRef::Player(victim), UnitRef::Player(dead), hp)],
    );
    assert!(matches!(
        h.instance.player(dead).unwrap().player.unit.life,
        Life::Dead { .. }
    ));
    let loyalty = |h: &Harness, id: PlayerId| h.instance.player(id).unwrap().player.loyalty;
    let before = loyalty(&h, h.viewer);
    kill(&mut h, victim);
    let share = party_share(50, 3);
    assert_eq!(share, 27);
    assert_eq!(loyalty(&h, h.viewer) - before, share, "the killer");
    assert_eq!(loyalty(&h, near), share, "99 m away");
    assert_eq!(loyalty(&h, far), share, "900 m away");
    assert_eq!(loyalty(&h, dead), 0, "dead");
}
