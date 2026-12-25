//! World as the way of the social services (Phase 6 Task 4): to the admission that plays now, never
//! waiting, and nothing gets lost in silence.

use super::*;
use ro_game::item::{Counterpart, EconomyReason};
use ro_game::social::{
    CharacterSide, PaymentEnd, PaymentOutcome, Projection, Receipt, SocialChange, SocialInput,
    SocialPayment, SocialRefusal, SocialUpdate, Ticket,
};
use ro_game::world::AdmissionId;

fn payment() -> (SocialInput, mpsc::UnboundedReceiver<PaymentEnd>) {
    let (ticket, end) = Ticket::alone();
    let side = CharacterSide::pays(
        5,
        EconomyReason::Gold(ro_protocol::enums::EGoldLossType::Clan),
        Counterpart::Clan(None),
    )
    .unwrap();
    let change = SocialChange::Clan(ro_db::clan::ClanChange::Leave {
        clan: ro_util::ClanId(1),
        member: CharacterId(1),
    });
    let payment = SocialPayment {
        side,
        change,
        ticket,
    };
    (SocialInput::Pay(Box::new(payment)), end)
}

async fn refusal(end: &mut mpsc::UnboundedReceiver<PaymentEnd>) -> SocialRefusal {
    match end.recv().await.unwrap().outcome {
        PaymentOutcome::Refused(reason) => reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_payment_reaches_the_admission_that_plays_now() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    let entered = f.enter(&account, &key, character).await;

    let (pay, _end) = payment();
    f.world.try_social(character, None, pay);
    let Some(InstanceInput::Social(delivery)) = dorion.recv().await else {
        panic!("a social input");
    };
    assert_eq!(delivery.to.character, character);
    assert_eq!(
        delivery.to.admission, entered.admission,
        "World names the admission a socket cannot know"
    );
    assert!(matches!(delivery.input, SocialInput::Pay(_)));

    // What was meant for another admission does not reach this one.
    let (pay, mut end) = payment();
    let other = AdmissionId::new(entered.admission.get() + 1);
    f.world.try_social(character, Some(other), pay);
    assert_eq!(refusal(&mut end).await, SocialRefusal::NotPlaying);
}

/// `a_payment_of_a_player_in_transfer_is_refused_and_released`: between two instances nobody plays the
/// character. The same input about its state is no loss.
#[tokio::test]
async fn a_player_between_two_instances_is_absent() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    let entered = f.enter(&account, &key, character).await;
    f.world
        .player_left(character, entered.admission, SaveCommitted::Saved)
        .unwrap();
    let (pay, mut end) = payment();
    f.world.try_social(character, None, pay);
    assert_eq!(refusal(&mut end).await, SocialRefusal::NotPlaying);

    let (lost_tx, mut lost) = mpsc::unbounded_channel();
    let receipt = Receipt::new(character, lost_tx);
    let update = Projection::new(1, SocialUpdate::Clan(None), receipt);
    f.world
        .try_social(character, None, SocialInput::Update(update));
    assert_eq!(lost.recv().await, None, "the receipt went without a word");
}

/// The queue of the instance is full: the service hears of both the payment and the update.
#[tokio::test]
async fn a_full_instance_queue_loses_nothing_in_silence() {
    let f = fixture(10);
    let mut dorion = f.instance(1).await;
    let (account, character) = f.account_with_character("Ali", DORION).await;
    let key = f.session(&account).await;
    let _entered = f.enter(&account, &key, character).await;
    let mut held = Vec::new();
    for _ in 0..QUEUE {
        let (pay, end) = payment();
        f.world.try_social(character, None, pay);
        // One after the other: World's own queue is as long.
        f.world.instances().await.unwrap();
        held.push(end);
    }
    let (pay, mut end) = payment();
    f.world.try_social(character, None, pay);
    assert_eq!(refusal(&mut end).await, SocialRefusal::Busy);
    let (lost_tx, mut lost) = mpsc::unbounded_channel();
    let receipt = Receipt::new(character, lost_tx);
    let update = Projection::new(1, SocialUpdate::Clan(None), receipt);
    f.world
        .try_social(character, None, SocialInput::Update(update));
    assert_eq!(lost.recv().await, Some(character));
    for end in &mut held {
        assert!(end.try_recv().is_err(), "the ones in the queue live");
    }
    assert!(dorion.try_recv().is_ok());
}
