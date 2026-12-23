//! P-EXP's death check (§8.5): the death of 2026-12-12. It runs on today's recording (db category).

use ro_content::CountKey;
use ro_game::death::exp_loss;
use ro_pcap::assert_non_vacuous;
use ro_util::Exp;

use crate::profiles::{self, P82};
use crate::recorded;
use crate::samples::ExpChange;

/// The account had no premium (K142; mining §1: `premium_type` 0 at all six logins).
const NO_PREMIUM_RESTORE_PERCENT: u16 = 0;
/// The killer of the death of 2026-12-12 was a monster (mining §9).
const KILLED_BY_PLAYER: bool = false;

/// §8.5, the death of 2026-12-12 at level 82: our loss (K142) is the recorded one. K142's base rate
/// was read from this death, so the check passes by construction and is not independent evidence
/// (`parity.md`).
#[tokio::test]
async fn p_exp_death_loss_is_exact() {
    let content = profiles::content().await;
    let (fx, changes) = recorded::official_changes();
    let deaths: Vec<(ExpChange, ExpChange)> = changes
        .windows(2)
        .filter(|pair| pair[1].change < 0)
        .map(|pair| (pair[0], pair[1]))
        .collect();
    assert_eq!(deaths.len(), 1, "one death (§8.5: one sample)");
    let (before, death) = deaths[0];
    let cap = content.mechanics.count(CountKey::LevelCap);
    let maximum = content
        .levels
        .maximum_experience(P82.level, 0, cap)
        .unwrap();
    let loss = exp_loss::bounded(
        exp_loss::loss(
            u8::try_from(P82.level).unwrap(),
            maximum,
            NO_PREMIUM_RESTORE_PERCENT,
            KILLED_BY_PLAYER,
            &content.mechanics,
        ),
        Exp(before.total),
    );
    println!(
        "P-EXP death: recorded {} (total {} → {}), ours {}",
        death.change, before.total, death.total, loss.0
    );
    assert_eq!(loss, Exp(-death.change));
    assert_eq!(before.total - loss.0, death.total);
    assert_non_vacuous(changes.len() * 2, &fx);
}
