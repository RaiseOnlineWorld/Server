//! What counts against a player goes with its account from stay to stay (Phase 8 Task 19).

use super::channels::DORION_2;
use super::*;
use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::violation_policy::{
    PastKick, PolicySettings, Rules, Signature, Standing, past_ledgers,
};

/// G-P8-54: ten accounts of the whole server, whatever instance each is in, do the same forbidden thing.
#[tokio::test]
async fn a_fault_that_touches_a_few_everywhere_is_told_to_every_instance() {
    let f = fixture(10);
    let instances = channels::dorion_channels(&f, [None, None, None]).await;
    let cause = Signature {
        kind: ViolationKind::SpeedExceeded,
        detail: "move farther than the effective speed allows",
        opcode: None,
    };
    let report = |account: i64, from: u32| {
        assert!(
            f.world
                .report_cause(InstanceId(from), cause, AccountId(account))
        );
    };
    for account in 1..=9 {
        report(account, 1);
    }
    // The same player again makes no crowd.
    report(9, 4);
    // World has worked through its queue when it answers.
    f.world.overview().await.unwrap();
    let mut instances = instances;
    let faults = |rx: &mut mpsc::Receiver<InstanceInput>| {
        let mut told = Vec::new();
        while let Ok(input) = rx.try_recv() {
            if let InstanceInput::SharedFault { cause, is_paused } = input {
                told.push((cause, is_paused));
            }
        }
        told
    };
    for rx in &mut instances {
        assert_eq!(faults(rx), []);
    }
    report(10, 4);
    f.world.overview().await.unwrap();
    for rx in &mut instances {
        let told = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let told = faults(rx);
                if !told.is_empty() {
                    return told;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(told, [(cause, true)]);
    }
}

/// G-P3-57: the test shop is switched in every channel, and one that opens later hears it.
#[tokio::test]
async fn the_test_shop_is_switched_in_every_channel() {
    let f = fixture(10);
    let mut instances = channels::dorion_channels(&f, [None, None, None]).await;
    async fn words(rx: &mut mpsc::Receiver<InstanceInput>) -> Vec<bool> {
        let mut words = Vec::new();
        while let Ok(Some(input)) =
            tokio::time::timeout(Duration::from_millis(200), rx.recv()).await
        {
            if let InstanceInput::TestShop { is_open } = input {
                words.push(is_open);
            }
        }
        words
    }
    for rx in &mut instances {
        assert_eq!(
            words(rx).await,
            Vec::<bool>::new(),
            "nothing was changed yet"
        );
    }
    let told = f.world.set_test_shop(false).await.unwrap();
    assert!(told >= instances.len(), "vacuum guard: {told}");
    for rx in &mut instances {
        assert_eq!(words(rx).await, [false]);
    }
    let mut late = f
        .channel(6, DORION, "Dorion", 4, DORION_2, None, None)
        .await;
    assert_eq!(
        words(&mut late).await,
        [false],
        "it opened with the boot's value"
    );
}

/// G-P8-53: the kicks from before a restart count at the next login, and only the account's own.
#[tokio::test]
async fn kicks_from_before_the_start_come_along_with_the_next_login() {
    let f = fixture(10);
    let _instances = channels::dorion_channels(&f, [None, None, None]).await;
    let (ali, ali_character) = f.account_with_character("Ali").await;
    let (kaan, kaan_character) = f.account_with_character("Kaan").await;
    let now = f.clock.now();
    let kick = PastKick {
        account: ali.id,
        kind: ViolationKind::RefusedCall,
        ago: Duration::from_secs(60),
    };
    let ledgers = past_ledgers(&[kick, kick], now, &rules());
    f.world.restore_ledgers(ledgers).await.unwrap();
    for (account, character, kicks) in [(&ali, ali_character, 2), (&kaan, kaan_character, 0)] {
        let key = f.session(account).await;
        let player = f.enter(account, &key, character).await;
        assert_eq!(player.leave.ledger().kicks(now, &rules()).count(), kicks);
    }
}

fn rules() -> Rules {
    PolicySettings::default().rules().unwrap()
}

/// One mark: a refused move.
fn mark(player: &mut HandedOver, now: std::time::Instant) {
    let violation = Violation {
        kind: ViolationKind::SpeedExceeded,
        severity: Severity::Medium,
        context: ViolationContext {
            character: Some(player.character),
            opcode: None,
            detail: "move farther than the effective speed allows",
        },
    };
    player
        .leave
        .ledger_mut()
        .judge(&violation, Standing::Player, false, now, &rules());
}

#[tokio::test]
async fn the_marks_follow_the_player_to_another_channel() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = channels::dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let mut player = f.enter(&account, &key, character).await;
    assert!(!player.leave.ledger().may_count(f.clock.now()), "clean");
    mark(&mut player, f.clock.now());
    let before = player.leave.ledger().clone();

    let issued = f.change_channel(&player, 2, &mut d1).await.unwrap();
    f.leave_for(player, DORION, 2).await;
    let arrived = f
        .world
        .resolve_teleport_login_from(
            DORION_2,
            key.as_str(),
            issued.hash.as_str(),
            character,
            None,
        )
        .await
        .unwrap()
        .hand_over();
    assert_eq!(arrived.leave.ledger(), &before);
    assert!(arrived.leave.ledger().may_count(f.clock.now()));
}

/// Neither a new login nor a login that never reached its instance washes the marks off, and another
/// account does not get them.
#[tokio::test]
async fn the_marks_wait_for_the_next_login_of_the_account() {
    let f = fixture(10);
    let _instances = channels::dorion_channels(&f, [None, None, None]).await;
    let (ali, ali_character) = f.account_with_character("Ali").await;
    let (kaan, kaan_character) = f.account_with_character("Kaan").await;
    let ali_key = f.session(&ali).await;
    let mut player = f.enter(&ali, &ali_key, ali_character).await;
    mark(&mut player, f.clock.now());
    let before = player.leave.ledger().clone();
    player.leave.report(SaveCommitted::Saved);
    tokio::task::yield_now().await;

    let kaan_key = f.session(&kaan).await;
    let other = f.enter(&kaan, &kaan_key, kaan_character).await;
    assert!(!other.leave.ledger().may_count(f.clock.now()));

    // Admitted, and the connection is lost before the instance took the player.
    f.world
        .select(ali.id, &ali_key, ali_character)
        .await
        .unwrap();
    let lost = f
        .world
        .resolve_tcp_login(DORION_ENDPOINT, ali_key.as_str(), ali_character)
        .await
        .unwrap();
    drop(lost);
    tokio::task::yield_now().await;

    let back = f.enter(&ali, &ali_key, ali_character).await;
    assert_eq!(back.leave.ledger(), &before);
}
