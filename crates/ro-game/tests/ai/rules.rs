//! Our own rules beside Rise's rows (registered): a monster walking home after a give-up turns
//! round for nobody, a return after a lost target still reacts to a strike, and a stat row without
//! `attack_delay` never swings, which the boot reports.

use std::sync::{Arc, Mutex};

use super::*;

#[test]
fn struck_monster_returning_after_a_give_up_keeps_returning() {
    // A strike while the monster walks home after a give-up is recorded in the ledger and nothing
    // else (our rule, registered): no flip between Return and Chase at the leash edge. The heal at
    // home clears the ledger (K171 (2)).
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    w.npc_mut(npc).unit.health = 100;
    w.move_player(p, east(home, 3000.0));
    w.run(secs(2));
    let at = w.npc(npc).unit.position;
    w.move_player(p, east(at, 5100.0));
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Return { .. }
    )));
    assert!(w.npc(npc).memory.gave_up);
    // A second player strikes it from close by, again and again, all the way home.
    let striker = w.add_player(2, w.npc(npc).unit.position + Vec3::new(0.0, 300.0, 0.0));
    let mut strikes = 0;
    let mut recorded = false;
    while matches!(w.npc(npc).ai, AiState::Return { .. }) {
        assert!(strikes < 200, "home within 10 s");
        w.strike(npc, striker, 10);
        strikes += 1;
        recorded |= w.npc(npc).ledger.contains(UnitRef::Player(striker));
        w.step();
        assert_eq!(w.target(npc), None, "it does not turn round");
    }
    assert!(strikes > 10, "struck all the way: {strikes}");
    assert!(recorded, "the strikes were in the ledger on the way home");
    assert!(
        !w.npc(npc).ledger.contains(UnitRef::Player(striker)),
        "the heal at home cleared them (K171 (2))"
    );
    assert!(
        matches!(w.npc(npc).ai, AiState::Idle { .. }),
        "{:?}",
        w.npc(npc).ai
    );
    assert_eq!(w.npc(npc).unit.position, home);
    assert_eq!(w.npc(npc).unit.health, MAX_HEALTH);
    assert!(!w.npc(npc).memory.gave_up);
}

#[test]
fn monster_returning_after_a_lost_target_reacts_to_a_strike() {
    // A return without a give-up (the target died) still reacts to a strike, and it does not heal.
    let (mut w, npc, home) = one(beast());
    let p = w.add_player(1, east(home, 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    w.npc_mut(npc).unit.health = 100;
    w.move_player(p, east(home, 3000.0));
    w.run(secs(2));
    let now = w.clock.now();
    w.instance.player_mut(p).unwrap().unit.life = ro_game::unit::Life::Dead { since: now };
    assert!(w.run_until(SCAN + TICK, |w| matches!(
        w.npc(npc).ai,
        AiState::Return { .. }
    )));
    assert!(!w.npc(npc).memory.gave_up);
    let at = w.npc(npc).unit.position;
    let striker = w.add_player(2, at + Vec3::new(0.0, 1000.0, 0.0));
    w.strike(npc, striker, 10);
    assert!(w.run_until(TICK, |w| engaged_with(&w.npc(npc).ai, striker)));
    // Let it lose this target too and walk home: no heal at the end of such a return.
    let now = w.clock.now();
    w.instance.player_mut(striker).unwrap().unit.life = ro_game::unit::Life::Dead { since: now };
    assert!(w.run_until(secs(6), |w| matches!(w.npc(npc).ai, AiState::Idle { .. })));
    assert_eq!(w.npc(npc).unit.position, home);
    assert_eq!(
        w.npc(npc).unit.health,
        100,
        "a return after a lost target does not heal"
    );
}

#[test]
fn monster_without_an_attack_delay_never_swings() {
    // `npc_stat.attack_delay` NULL (no silent default): within reach it stands in Attack and never
    // proposes a swing; the boot logs the template (review m-4).
    let builder = crate::common::content_builder(crate::common::dorion())
        .spawn_point(point(0, MONSTER, 1, 0.0))
        .npc_stat(NpcStat {
            attack_delay: None,
            ..stat(MONSTER)
        })
        .ai_profile(MONSTER, beast());
    let mut w = World::spawned(builder);
    let npc = w.the_npc();
    let p = w.add_player(1, east(position(0), 300.0));
    assert!(w.run_until(SCAN + TICK, |w| engaged_with(&w.npc(npc).ai, p)));
    for _ in 0..(5_000 / 50) {
        let swings = w
            .peek()
            .iter()
            .filter(|e| matches!(e, ro_game::effect::Effect::NpcAttack { .. }))
            .count();
        assert_eq!(swings, 0);
        w.step();
        assert!(matches!(w.npc(npc).ai, AiState::Attack { .. }));
    }
}

/// A thread-local log capture (the instance logs on the test's thread).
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

#[test]
fn boot_reports_spawnable_monsters_without_an_attack_delay() {
    // Three templates the level spawns: MONSTER is combat ready without `attack_delay` (reported),
    // OTHER has one (not reported), THIRD has no `attack_delay` but is not combat ready (no
    // damage: it never spawns, so it is not reported either; review n-5).
    let builder = crate::common::content_builder(crate::common::dorion())
        .spawn_point(point(0, MONSTER, 1, 0.0))
        .spawn_point(point(1, OTHER, 1, 0.0))
        .spawn_point(point(2, THIRD, 1, 0.0))
        .npc_stat(NpcStat {
            attack_delay: None,
            ..stat(MONSTER)
        })
        .npc_stat(stat(OTHER))
        .npc_stat(NpcStat {
            attack_delay: None,
            damage: None,
            ..stat(THIRD)
        })
        .ai_profile(MONSTER, beast())
        .ai_profile(
            OTHER,
            AiProfile {
                row_name: OTHER.0.to_string(),
                ..beast()
            },
        )
        .ai_profile(
            THIRD,
            AiProfile {
                row_name: THIRD.0.to_string(),
                ..beast()
            },
        );
    let log = Captured::default();
    let _guard = log.install();
    let _w = World::new(builder, 21);
    let lines = log.lines("spawnable monster without npc_stat.attack_delay");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(&format!("npc_id={}", MONSTER.0)),
        "{lines:?}"
    );
}
