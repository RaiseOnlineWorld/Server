//! The profiles of the tested groups (`support/profiles.rs`) against the recorded stat records
//! (Task 34 fix round 1, I-2).

use crate::profiles::{self, P82, P82_SHELTER};

/// §8.4 check 1: the priest's defence under `Shelter`, computed through the production buff path
/// (the type-4 row's buff on the victim, the buff set, the recalc), equals the recorded 0x13/0x02
/// of 2026-12-12 (641); without the buff the same priest has the recorded 341. `p82_shelter`
/// asserts its whole record; this test names the two defences.
#[tokio::test]
async fn shelter_gives_the_recorded_defence_through_the_buff_path() {
    let content = profiles::content().await;
    let (_, plain) = profiles::p82(&content);
    let (player, sheltered) = profiles::p82_shelter(&content);
    assert_eq!(
        (plain.total_ac, sheltered.total_ac),
        (P82.defence, P82_SHELTER.defence)
    );
    assert_eq!(player.unit.buffs.len(), 1, "one buff: Shelter");
}
