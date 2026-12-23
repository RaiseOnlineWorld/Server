//! P-LB (§8.9): lower bounds from lethal hits. It runs on today's recordings (db category).

use ro_pcap::assert_non_vacuous;

use crate::model::Lcg;
use crate::ports;
use crate::profiles::{self, CHICKEN, MANKI, MOUNTAIN_HARPIE};
use crate::recorded::{self, DEALT, WAITS_FOR_SESSION_A};
use crate::registered::EXISTING_BOUNDS;
use crate::samples;

/// §8.9: our largest landed hit of each lethal hit's group, with the stored row of its target, is
/// at least the HP the target had: the 12 of the existing captures and the lethal hits of the
/// tested P-DMG group of 2026-12-12 (session C is not recorded; its bounds join with Task 12b).
#[tokio::test]
async fn p_lb_lethal_hits_respect_the_lower_bounds() {
    let content = profiles::content().await;
    let settings = profiles::settings(&content);
    let lcg = Lcg::read();
    let (_, p82) = profiles::p82(&content);
    let (_, p57) = profiles::p57(&content);
    let mut existing = 0;
    for (fx, lethal) in recorded::existing_lethal() {
        for hit in &lethal {
            let target = match hit.target.as_str() {
                "Chicken" => CHICKEN,
                "Manki" => MANKI,
                other => panic!("an existing kill of {other}"),
            };
            let attacker = if recorded::p82_made(&hit.kill) {
                &p82
            } else {
                &p57
            };
            let t = profiles::monster(&content, target);
            let (_, max) = ports::damage_range(&lcg, &content, &settings, hit.kind, attacker, &t);
            println!(
                "P-LB {}: {:?} on {} ≥ {}: our max {max}",
                hit.kill, hit.kind, hit.target, hit.value
            );
            assert!(
                max >= hit.value,
                "{}: our max {max} < the bound {}",
                hit.kill,
                hit.value
            );
            existing += 1;
        }
        assert_non_vacuous(fx.records.len(), &fx);
    }
    assert_eq!(
        existing, EXISTING_BOUNDS,
        "vacuum (§8.9): the 12 existing bounds"
    );
    let fx = samples::fixture(DEALT.0, DEALT.1, WAITS_FOR_SESSION_A);
    let (r, s) = recorded::dealt(&fx);
    let t = profiles::monster(&content, MOUNTAIN_HARPIE);
    let mut session = 0;
    for hit in r.iter().chain(&s).filter(|h| h.is_lethal()) {
        let (_, max) = ports::damage_range(&lcg, &content, &settings, hit.kind, &p82, &t);
        println!(
            "P-LB session A frame {}: {:?} ≥ {}: our max {max}",
            hit.frame, hit.kind, hit.value
        );
        assert!(
            max >= hit.value,
            "frame {}: our max {max} < the bound {}",
            hit.frame,
            hit.value
        );
        session += 1;
    }
    assert!(
        session > 0,
        "vacuum: session A's lethal hits of the tested group"
    );
}
