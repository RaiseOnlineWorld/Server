//! P9-288: a violation a side service (the chat or the clan socket) saw reaches the instance where the
//! character plays, under its current admission, so the rules there judge it; a character that is not in
//! the game is judged nowhere.

use super::*;
use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::world::AdmissionId;

fn chat_flood(named: Option<CharacterId>) -> Violation {
    Violation {
        kind: ViolationKind::FloodRate,
        severity: Severity::Medium,
        context: ViolationContext {
            character: named,
            opcode: None,
            detail: "over the rate",
        },
    }
}

/// The violation reports among the inputs of an instance.
fn reported(rx: &mut mpsc::Receiver<InstanceInput>) -> Vec<(CharacterId, AdmissionId, Violation)> {
    let mut got = Vec::new();
    while let Ok(input) = rx.try_recv() {
        if let InstanceInput::Violation {
            character,
            admission,
            violation,
            ..
        } = input
        {
            got.push((character, admission, violation));
        }
    }
    got
}

#[tokio::test]
async fn a_side_service_violation_reaches_the_player() {
    let f = fixture(10);
    let [mut d1, mut d2, mut d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (ali, ali_character) = f.account_with_character("Ali").await;
    let (_kaan, kaan_character) = f.account_with_character("Kaan").await;
    let key = f.session(&ali).await;
    let player = f.enter(&ali, &key, ali_character).await;

    // Kaan is not in the game: nothing is judged. The character World knows wins over a named one.
    assert!(
        f.world
            .report_side_violation(kaan_character, chat_flood(None))
    );
    assert!(
        f.world
            .report_side_violation(ali_character, chat_flood(Some(kaan_character)))
    );
    // World has worked through its queue when it answers.
    f.world.overview().await.unwrap();

    assert_eq!(
        reported(&mut d1),
        [(
            ali_character,
            player.admission,
            chat_flood(Some(ali_character))
        )]
    );
    assert_eq!(reported(&mut d2), []);
    assert_eq!(reported(&mut d3), []);
}

/// After the player left, its old admission gets nothing more.
#[tokio::test]
async fn a_player_who_left_is_judged_nowhere() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (ali, ali_character) = f.account_with_character("Ali").await;
    let key = f.session(&ali).await;
    let player = f.enter(&ali, &key, ali_character).await;
    assert!(
        f.world
            .report_side_violation(ali_character, chat_flood(None))
    );
    f.world.overview().await.unwrap();
    assert_eq!(
        reported(&mut d1).len(),
        1,
        "vacuum guard: in the game it arrives"
    );

    player.leave.report(SaveCommitted::Saved);
    f.settle().await;
    assert!(
        f.world
            .report_side_violation(ali_character, chat_flood(None))
    );
    f.world.overview().await.unwrap();
    assert_eq!(reported(&mut d1), []);
}
