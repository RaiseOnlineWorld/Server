//! The deterministic damage test of the official sessions (Phase 3 brief Step 1, G-P3-77, P9-149,
//! K407 (2)): every check that needs no statistic, on every recorded session that gives the
//! attacker's stats and its hits. It runs on today's recordings (db category).
//!
//! **2026-12-12** gives both: the tested P-DMG group (`docs/phase-3/parity.md` §3; the level-82
//! priest, attack 1332, defence 341, `Earthshaker (+7)`, no buff, on Mountain Harpie). **2026-12-26**
//! does not: its panel stats (`docs/phase-9/k357-data/k357-player-stats.csv`) carry no level and no
//! weapon, and its per-hit damage exists only as the monster values solved backwards from the hits
//! (`re-k357-monster-combat-measured.md`), so there is no per-hit sample with a known attacker to
//! check the port against (the wave notes name what would give one).

use ro_pcap::assert_non_vacuous;

use crate::dealt::{check_bookkeeping, check_mp_cost};
use crate::model::Lcg;
use crate::ports::{self, Kind};
use crate::profiles::{self, MOUNTAIN_HARPIE};
use crate::recorded::{self, DEALT, WAITS_FOR_SESSION_A};
use crate::samples::{self, Hit};

/// The non-lethal R hits of the tested group on 2026-12-12 (`parity.md` §3: 499, 499, 508).
const R_ALIVE: usize = 3;
/// The non-lethal `Superior Impact` hits of the tested group on 2026-12-12 (`parity.md` §3).
const SUPERIOR_IMPACT_ALIVE: usize = 26;
/// The lethal hits of each kind (`parity.md` §3: R 63, `Superior Impact` 665).
const LETHAL_PER_KIND: usize = 1;
/// The consecutive hit pairs of a fight that the HP bookkeeping compares (`parity.md` §3 check 1).
const BOOKKEEPING_PAIRS: usize = 28;

/// The non-lethal and the lethal hits of `hits`.
fn split(hits: &[Hit]) -> (Vec<&Hit>, Vec<&Hit>) {
    hits.iter().partition(|h| !h.is_lethal())
}

/// 2026-12-12: the profile from the production recalc is the recorded 0x13/0x02 (asserted inside
/// `profiles::p82`), each `Superior Impact` cast costs the port's MP, the target's HP follows the
/// hits and the port's regeneration ticks (at the session's maximum HP,
/// [`crate::dealt::M1_MAX_HEALTH_2026_12_12`]), and with the stored Mountain Harpie row (K267:
/// defence 377, poison resistance 147, the middle of the fit over all six recorded groups) every
/// non-lethal hit of both kinds lies in the port's landed range and every lethal hit is at most its
/// maximum. The fit itself is `npc_spawn_real::the_middle_of_m1_theta_is_the_stored_row`; this test
/// checks the recorded hits one by one through the parity port.
#[tokio::test]
async fn deterministic_damage_matches_the_official_session_of_2026_12_12() {
    let content = profiles::content().await;
    let settings = profiles::settings(&content);
    let lcg = Lcg::read();
    let (_, attacker) = profiles::p82(&content);
    let fx = samples::fixture(DEALT.0, DEALT.1, WAITS_FOR_SESSION_A);
    assert_non_vacuous(fx.records.len(), &fx);
    let (r_hits, s_hits) = recorded::dealt(&fx);
    let mut all = r_hits.clone();
    all.extend(s_hits.iter().cloned());
    assert_eq!(
        check_bookkeeping(&content, &all),
        BOOKKEEPING_PAIRS,
        "the HP bookkeeping compares every pair of a fight"
    );
    assert_eq!(
        check_mp_cost(&content, &fx),
        s_hits.len(),
        "every cast of the group has its MP records"
    );
    let target = profiles::monster(&content, MOUNTAIN_HARPIE);
    for (kind, hits, alive_count) in [
        (Kind::Basic, &r_hits, R_ALIVE),
        (Kind::SuperiorImpact, &s_hits, SUPERIOR_IMPACT_ALIVE),
    ] {
        let (least, most) =
            ports::damage_range(&lcg, &content, &settings, kind, &attacker, &target);
        let (alive, lethal) = split(hits);
        // Vacuum guard: the documented sample, not a shorter one.
        assert_eq!(alive.len(), alive_count, "{kind:?}: the non-lethal hits");
        assert_eq!(lethal.len(), LETHAL_PER_KIND, "{kind:?}: the lethal hits");
        for hit in alive {
            assert!(
                (least..=most).contains(&hit.value),
                "frame {}: {kind:?} {} outside the port's landed range {least} … {most}",
                hit.frame,
                hit.value
            );
        }
        for hit in lethal {
            assert!(
                hit.value <= most,
                "frame {}: the lethal {kind:?} bound {} above the port's maximum {most}",
                hit.frame,
                hit.value
            );
        }
        println!("P9-149 {kind:?}: {alive_count} hits inside {least} … {most}");
    }
}
