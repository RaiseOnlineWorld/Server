//! The anger gauge through the instance (plan Phase 7 Task 20).

use ro_content::Nation;
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::Clock;

use super::{HEALTH, Pair, common, pair_in, zone};

/// Dies by `killer` (`None`: by nothing) and is revived in town, its spawn protection ended.
fn die_and_revive(p: &mut Pair, who: PlayerId, killer: Option<PlayerId>) {
    p.h.instance.apply(&mut vec![Effect::Kill {
        unit: UnitRef::Player(who),
        killer: killer.map(UnitRef::Player),
    }]);
    assert!(p.player(who).is_dead(), "vacuum guard");
    let at = p.h.clock.now();
    p.h.instance
        .apply(&mut vec![Effect::Revive { player: who, at }]);
    let nation = p.player(who).nation;
    p.ready_to_fight(who, nation);
    p.h.ack();
}

/// One step per death by a player in a player kill zone, told to the dead player's own client, up to 5; a
/// revive keeps it; a death by anything else and a death where the nations merely may fight add nothing.
// covers: rpc:ModularPlayerCharacter_C.ClinetUpdateAngerGauge
#[tokio::test]
async fn gauge_fills_on_pvp_death_only() {
    let mut p = pair_in(
        zone(|z| z.is_player_kill_zone = true),
        Some(Nation::Elmorad),
    )
    .await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let steps = |p: &Pair| p.player(viewer).unit.combat.anger.steps();
    let mark = p.mark();
    die_and_revive(&mut p, viewer, None);
    assert_eq!(steps(&p), 0, "not by a player");
    for expected in [1, 2, 3, 4, 5, 5] {
        die_and_revive(&mut p, viewer, Some(partner));
        assert_eq!(steps(&p), expected);
    }
    assert_eq!(p.player(partner).unit.combat.anger.steps(), 0);
    let told: Vec<_> =
        p.h.calls_since::<pawn::ClinetUpdateAngerGaugeParams>(mark, p.h.pawn_channel())
            .iter()
            .map(|c| c.by_anger_gauge.unwrap_or(0))
            .collect();
    assert_eq!(told, [1, 2, 3, 4, 5], "a full gauge is not told again");

    let mut p = pair_in(common::content(), Some(Nation::Elmorad)).await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.hits(&[(partner, viewer, HEALTH)]);
    assert!(p.player(viewer).is_dead(), "vacuum guard: Dorion's PvP");
    assert_eq!(p.player(viewer).unit.combat.anger.steps(), 0);
}

/// `gauge_empties_on_zone_change`: it lives with the entry into an instance, so the player a new instance
/// builds from the saved row holds none.
#[test]
fn gauge_empties_on_zone_change() {
    let mut player = common::player(&common::warrior_row(), 1);
    assert!(player.unit.combat.anger.rise());
    let entered = common::player(&common::warrior_row(), 1);
    assert_eq!(entered.unit.combat.anger.steps(), 0);
}
