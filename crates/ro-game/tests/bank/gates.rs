//! Who may use the bank, and where: the checks before every operation.

use ro_game::buff::{AppliedAmounts, Buff, BuffSet, BuffType};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{MerchantState, PlayerResHpType};

use super::*;

/// The deposit every case asks for; it is carried out when nothing stands in its way.
const ASK: Ask = (DEPOSIT, 0, 0, 1);

async fn with_a_sword() -> Bank {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), sword(1)), (bank(9), sword(2))]);
    b
}

/// The banker serves within 1000 cm, measured in 3D from where the server has the player.
#[tokio::test]
async fn the_bank_is_served_within_reach_of_a_banker() {
    let mut b = with_a_sword().await;
    for (offset, reached) in [
        (Vec3::X * 1000.0, true),
        (Vec3::X * 1000.5, false),
        (Vec3::new(600.0, 600.0, 600.0), false),
        (Vec3::new(600.0, 600.0, 500.0), true),
    ] {
        b.set_items(&[(inv(0), sword(1))]);
        b.player_mut().unit.position = BANKER_AT + offset;
        if reached {
            b.carried_out(ASK).await;
        } else {
            b.refused(ASK, Some("Far NPC")).await;
        }
    }
    assert_eq!(b.violations("unexpected_message"), 0.0, "normal play");
}

/// Another NPC, no NPC and an NPC that does not exist serve no bank: nothing is answered, a violation.
#[tokio::test]
async fn only_a_banker_of_the_level_serves_the_bank() {
    let mut b = with_a_sword().await;
    let before = b.state();
    for (n, npc) in [b.npc(QUEST), ObjectRef::new(0), ObjectRef::new(987_654)]
        .into_iter()
        .enumerate()
    {
        for ask in [ASK, (WITHDRAW, 9, 1, 1), (SWAP, 9, 1, 0)] {
            assert!(b.ask_at(npc.clone(), ask).await.is_empty());
            b.no_job();
        }
        let expected = 3.0 * f64::from(u32::try_from(n).unwrap() + 1);
        assert!((b.violations("unexpected_message") - expected).abs() < 0.5);
    }
    assert_eq!(b.state(), before);
    b.carried_out(ASK).await;
}

/// A stun that ends at `ends_at`.
fn stunned(ends_at: std::time::Instant) -> BuffSet {
    let mut buffs = BuffSet::default();
    buffs.apply(Buff {
        magic: ro_content::MagicId(1),
        kind: BuffType::STUN,
        ends_at,
        caster: UnitRef::Level(ro_game::unit::LevelActorIndex::new(0).unwrap()),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    });
    buffs
}

/// A dead, stunned, gathering or selling player gets no answer, whatever the operation.
#[tokio::test]
async fn a_dead_stunned_or_busy_player_moves_nothing() {
    let mut b = with_a_sword().await;
    let asks = [ASK, (WITHDRAW, 9, 1, 1), (SWAP, 9, 1, 0)];
    for ask in asks {
        let activity = b.player().activity;
        b.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
        b.refused(ask, None).await;
        b.player_mut().activity.posture = PlayerResHpType::PlayerUserIsMining;
        b.refused(ask, None).await;
        b.player_mut().activity = activity;
        b.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
        b.refused(ask, None).await;
        b.player_mut().activity = activity;
    }
    let buffs = b.player().unit.buffs.clone();
    let ends_at = b.h.clock.now() + std::time::Duration::from_secs(60);
    b.player_mut().unit.buffs = stunned(ends_at);
    for ask in asks {
        b.refused(ask, None).await;
    }
    b.player_mut().unit.buffs = buffs;
    b.carried_out(ASK).await;
}

/// While one operation waits for its commit the next one is refused, so no slot and no balance is
/// planned twice; an operation refused by the database changes nothing and frees the slots.
#[tokio::test]
async fn one_operation_waits_at_a_time() {
    let mut b = with_a_sword().await;
    let before = b.state();
    assert!(b.ask(ASK).await.is_empty());
    let job = b.next_job();
    for ask in [ASK, (WITHDRAW, 9, 1, 1), (SWAP, 0, 9, 0)] {
        b.refused(ask, Some("You are busy right now!")).await;
    }
    let mark = b.mark();
    let npc = b.npc(BANKER);
    b.pawn_rpc(&pawn::BankaGoldIslemServerParams {
        b_type: Some(2),
        new_gold: Some(5),
        p_target_npc: Some(npc),
    });
    b.no_job();
    assert_eq!(b.calls::<pawn::BankaGoldIslemClinetParams>(mark).len(), 1);

    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    let mark = b.mark();
    b.h.tick();
    assert_eq!(b.state(), before, "the deposit did not happen");
    assert!(b.calls::<pawn::SendClinetBankaIslemParams>(mark).is_empty());
    assert!(!b.player().inventory.has_locks());
    b.carried_out(ASK).await;
}

/// A balance above the cap on either side blocks the items too, as officially.
#[tokio::test]
async fn a_balance_above_the_cap_blocks_the_bank() {
    let mut b = with_a_sword().await;
    b.player_mut().bank_money = Gold(CAP.0 + 1);
    b.refused(ASK, None).await;
    b.player_mut().bank_money = CAP;
    b.carried_out(ASK).await;
}

/// Phase 6 Task 19: `PunishmentWarehouseBlock` (30) closes the bank, as in the official handler: no operation
/// and no gold is carried out or answered, the client reads its line about the punishment, and nothing moves.
/// Without it the same deposit is carried out.
// covers: rpc:ModularPlayerCharacter_C.Client_UpdatePunishment
#[tokio::test]
async fn a_warehouse_block_closes_the_bank() {
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    use ro_game::moderation::punishment::Punishments;
    use ro_protocol::enums::EPunishmentTypes as Kind;

    let mut b = with_a_sword().await;
    let before = b.state();
    let block = PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(b.player().character),
        kind: i16::from(u8::from(Kind::PunishmentWarehouseBlock)),
        starts_at: Timestamp::UNIX_EPOCH,
        ends_at: None,
    };
    b.player_mut().punishments = Arc::new(Punishments::from_rows(&[block]));
    let mark = b.mark();
    for ask in [ASK, (WITHDRAW, 9, 1, 1), (SWAP, 9, 1, 0)] {
        assert!(b.ask(ask).await.is_empty(), "{ask:?}");
        b.no_job();
    }
    let banker = b.npc(BANKER);
    b.pawn_rpc(&pawn::BankaGoldIslemServerParams {
        b_type: Some(2),
        new_gold: Some(10),
        p_target_npc: Some(banker),
    });
    assert!(texts(&b.h.tcp.drain().await).is_empty());
    b.no_job();
    assert!(b.calls::<pawn::SendClinetBankaIslemParams>(mark).is_empty());
    assert!(b.calls::<pawn::BankaGoldIslemClinetParams>(mark).is_empty());
    let told: Vec<_> = b
        .calls::<pawn::ClientUpdatePunishmentParams>(mark)
        .iter()
        .map(|call| call.punishment_type.unwrap())
        .collect();
    assert_eq!(told, [Kind::PunishmentWarehouseBlock; 4]);
    assert_eq!(b.state(), before);
    b.player_mut().punishments = Arc::default();
    b.carried_out(ASK).await;
}
