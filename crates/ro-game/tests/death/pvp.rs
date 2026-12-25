//! A player's kill by another player (Q1): the zone's PvP loyalty (`content.zone_definition`
//! `loyalty_source` 50, `loyalty_target` −50 in Dorion) with `SendClinetLoyaltyChange`, no
//! experience loss for the victim, the death's multicast to the observers, and the client's
//! same-victim kill limit (`OnDeathNative_Implementation` 0x1457A2840, `SameVictimKillLimit` 50).

use glam::Vec3;
use ro_content::{MechanicKey, Nation};
use ro_game::death::pvp::KillStreak;
use ro_game::effect::Effect;
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{CharacterId, Clock, Exp};

use super::{apply, content, harness, hit, other_player, other_player_with_ids};
use crate::remote::{Harness, VIEWER};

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
