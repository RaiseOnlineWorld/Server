//! The share of a team war's reward in the instance: Blood Valley (F 13020; content 0960 `share_by_battle_points`,
//! 0321 `reward_minimum_share_percent` 5) measures it by the battle points a member gained in the room.

use ro_content::event::config::TeamWarConfig;

use super::*;

/// A team war of three (two on team 1) whose reward share of 5 % is measured by the battle points gained.
fn blood_valley() -> RunSetup {
    let mut setup = war();
    setup.expected = 3;
    setup.config = EventConfig::TeamWar(TeamWarConfig {
        reward_minimum_share_percent: NonZeroU8::new(5),
        share_by_battle_points: true,
        ..TeamWarConfig::default()
    });
    setup
}

/// `character` earns `points` battle points (its loyalty) inside.
fn earn(s: &mut Scene, character: CharacterId, points: i64) {
    let id = s.h.instance.player_id(character).unwrap();
    let player = s.h.instance.player_mut(id).unwrap();
    player.loyalty = player.loyalty.checked_add(points).unwrap();
}

/// K226 (3): a member whose connection broke shortly before the end keeps its place and is paid the same result
/// later. Its share is what it gained up to its departure, not nothing (review event-1).
#[tokio::test]
async fn a_member_away_at_the_end_keeps_the_battle_points_it_gained() {
    let mut s = scene(Script::default(), true, blood_valley()).await;
    s.later(Duration::from_secs(1));
    let own = s.h.character;
    let opponent = CharacterId(own.0 + 1001);
    let mate = CharacterId(own.0 + 1002);
    earn(&mut s, mate, 600);
    earn(&mut s, own, 300);
    // The last seconds: a lost connection keeps its place in the fight.
    s.later(MINUTE * 10 - Duration::from_secs(5));
    s.h.input(InstanceInput::PlayerLeave {
        character: mate,
        admission: AdmissionId::new(10_002),
        reason: LeaveReason::Disconnected,
    });
    s.h.ack();
    assert!(
        s.h.instance.player_id(mate).is_none(),
        "vacuum guard: the mate left"
    );
    assert!(
        s.h.instance
            .event_run(ROOM)
            .unwrap()
            .member(mate)
            .is_some_and(|member| member.away_since.is_some()),
        "vacuum guard: it keeps its place, away"
    );
    s.later(Duration::from_secs(10));
    let result = std::iter::from_fn(|| s.reports.try_recv().ok())
        .find_map(|report| match report {
            EventReport::Finished(result) => Some(result),
            _ => None,
        })
        .unwrap();
    let mut paid: Vec<_> = result
        .participants
        .iter()
        .map(|who| (who.character, who.is_inside))
        .collect();
    paid.sort();
    assert_eq!(
        paid,
        [(own, true), (opponent, true), (mate, false)],
        "the mate gained 600 before it left: the best of its team"
    );
}
