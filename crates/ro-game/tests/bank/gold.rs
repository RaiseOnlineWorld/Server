//! The gold of the bank: `BankaGoldIslemServer` and its answer.

use super::*;

/// The gold request at `npc`; its answers as (Type, bank, hands), absent values as 0.
async fn ask(b: &mut Bank, npc: ObjectRef, kind: Option<u8>, amount: u64) -> Vec<(u8, u64, u64)> {
    let mark = b.mark();
    b.pawn_rpc(&pawn::BankaGoldIslemServerParams {
        b_type: kind,
        new_gold: Some(amount),
        p_target_npc: Some(npc),
    });
    assert!(texts(&b.h.tcp.drain().await).is_empty(), "gold has no text");
    answers(b, mark)
}

fn answers(b: &Bank, mark: usize) -> Vec<(u8, u64, u64)> {
    b.calls::<pawn::BankaGoldIslemClinetParams>(mark)
        .iter()
        .map(|a| {
            (
                a.type_value.unwrap_or(0),
                a.new_banka_gold.unwrap_or(0),
                a.new_inv_gold.unwrap_or(0),
            )
        })
        .collect()
}

fn balances(b: &Bank) -> (i64, i64) {
    (b.player().bank_money.0, b.player().gold.0)
}

/// Type 2 puts gold into the bank, type 1 takes it out: both balances change with the commit, in one
/// transaction with one log row of the hands' change (`EGoldLossType::Banka`).
// covers: rpc:ModularPlayerCharacter_C.BankaGoldIslemServer rpc:ModularPlayerCharacter_C.BankaGoldIslemClinet
#[tokio::test]
async fn gold_moves_into_the_bank_and_out_of_it() {
    let mut b = at_the_bank().await;
    for (kind, amount, after) in [(2, 70, (70, 30)), (1, 45, (25, 75)), (2, 75, (100, 0))] {
        let (before, mark, npc) = (balances(&b), b.mark(), b.npc(BANKER));
        assert!(ask(&mut b, npc, Some(kind), amount).await.is_empty());
        assert_eq!(balances(&b), before, "applied before the commit");
        let record = b.answer(Ok(()));
        assert_eq!(balances(&b), after);
        let (bank, hands) = (after.0.unsigned_abs(), after.1.unsigned_abs());
        assert_eq!(answers(&b, mark), [(kind, bank, hands)]);
        let delta = after.1 - before.1;
        assert_eq!(record.gold.unwrap().delta.get(), delta);
        assert_eq!(record.bank_gold.unwrap().delta.get(), -delta);
        assert!(record.ops.is_empty());
        let [ro_db::EconomyLogEntry::Gold { delta: row, reason }] = record.log[..] else {
            panic!("one gold row: {:?}", record.log);
        };
        assert_eq!((row.get(), reason.get()), (delta, 3));
    }
}

/// Every refusal is answered with type 0 and both balances as they are.
#[tokio::test]
async fn a_refused_gold_request_tells_both_balances() {
    let mut b = at_the_bank().await;
    b.player_mut().bank_money = Gold(CAP.0 - 10);
    let (banker, quest) = (b.npc(BANKER), b.npc(QUEST));
    let (bank, hands) = (CAP.0.unsigned_abs() - 10, 100);
    let mut violations = 0.0;
    for (npc, kind, amount, violated) in [
        (&banker, Some(2), 0, false),
        (&banker, Some(2), 101, false),
        // The bank holds 10 more and no more.
        (&banker, Some(2), 11, false),
        // The hands hold the cap less 100 more; the bank has less than asked.
        (&banker, Some(1), CAP.0.unsigned_abs() - 99, false),
        (&banker, Some(1), CAP.0.unsigned_abs() - 9, false),
        (&banker, Some(1), u64::MAX, false),
        (&banker, Some(2), u64::MAX, false),
        (&banker, Some(1), 1 << 63, false),
        // No bank window sends these.
        (&banker, Some(0), 5, true),
        (&banker, None, 5, true),
        (&banker, Some(3), 5, true),
        (&quest, Some(2), 5, true),
    ] {
        let told = ask(&mut b, npc.clone(), kind, amount).await;
        assert_eq!(told, [(0, bank, hands)], "{kind:?} {amount}");
        b.no_job();
        violations += if violated { 1.0 } else { 0.0 };
        assert!((b.violations("unexpected_message") - violations).abs() < 0.5);
    }
    // Vacuum guard: the same banker takes what fits.
    assert!(ask(&mut b, banker, Some(2), 10).await.is_empty());
    b.answer(Ok(()));
    assert_eq!(balances(&b), (CAP.0, 90));
}

/// The state of the player: dead, far away, or with a balance above the cap.
#[tokio::test]
async fn gold_does_not_move_for_a_player_that_may_not_act() {
    let mut b = at_the_bank().await;
    let npc = b.npc(BANKER);
    b.player_mut().unit.position = BANKER_AT + Vec3::X * 1001.0;
    assert_eq!(ask(&mut b, npc.clone(), Some(2), 5).await, [(0, 0, 100)]);
    b.player_mut().unit.position = BANKER_AT + Vec3::X * 1000.0;
    assert!(ask(&mut b, npc.clone(), Some(2), 5).await.is_empty());
    b.answer(Ok(()));
    b.player_mut().gold = Gold(CAP.0 + 1);
    let above = CAP.0.unsigned_abs() + 1;
    assert_eq!(ask(&mut b, npc.clone(), Some(2), 5).await, [(0, 5, above)]);
    b.player_mut().gold = Gold(100);
    b.player_mut().bank_money = Gold(CAP.0 + 1);
    assert_eq!(ask(&mut b, npc, Some(1), 5).await, [(0, above, 100)]);
    b.no_job();
}

/// A commit the database refuses gives both balances back untouched, with the refusal's answer.
#[tokio::test]
async fn a_refused_commit_moves_no_gold() {
    let mut b = at_the_bank().await;
    let (npc, mark) = (b.npc(BANKER), b.mark());
    assert!(ask(&mut b, npc, Some(2), 60).await.is_empty());
    b.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(answers(&b, mark), [(0, 0, 100)]);
    assert_eq!(balances(&b), (0, 100));
    assert_eq!(b.player().inventory.reserve().gold_out, 0);
}
