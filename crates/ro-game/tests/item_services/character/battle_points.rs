//! The purchase of battle points (K220 (1)): 100, 250 and 500 of them for gold, only for a character
//! that has none; the gold and the points move together or not at all.

use super::*;
use crate::log_lines::LogLines;
use ro_db::EconomyLogEntry;
use ro_util::Gold;

/// The packages and their prices (K220 (1)).
const PACKAGES: [(i32, i64); 3] = [(100, 100_000), (250, 400_000), (500, 1_000_000)];

/// A character with `gold` and no battle points.
async fn rich(gold: i64) -> Services {
    let mut s = with(NAME_SCROLL).await;
    s.player_mut().gold = Gold(gold);
    s
}

fn buy(s: &mut Services, package: i32, target: Option<ObjectRef>) {
    s.social_rpc(&social::ServerBuyBattlePointsParams {
        bp_index: Some(package),
        p_target: target,
    });
}

/// The results since `mark`: code, battle points, price.
fn told(s: &Services, mark: usize) -> Vec<(i32, i32, String)> {
    s.controller_calls::<social::ClientBuyBattlePointsStatusParams>(mark)
        .into_iter()
        .map(|p| {
            let price = p.need_gold.map(|text| text.to_text().unwrap());
            (
                p.err_code.unwrap_or(0),
                p.new_bp.unwrap_or(0),
                price.unwrap_or_default(),
            )
        })
        .collect()
}

/// Answers the purchase's transaction, past the save before it.
fn settle(s: &mut Services, answer: Result<(), ItemTxnFailure>) -> ItemTxnRecord {
    let job = s.next_item_job();
    job.done.send(answer).unwrap();
    s.h.tick();
    job.record
}

// covers: rpc:SocialSystemComponent_C.Server_BuyBattlePoints rpc:SocialSystemComponent_C.Client_BuyBattlePointsStatus
#[tokio::test]
async fn each_package_moves_its_gold_and_points_together() {
    for (package, price) in PACKAGES {
        // Exactly the price is enough.
        let mut s = rich(price).await;
        let mark = s.mark();
        buy(&mut s, package, None);
        assert_eq!(told(&s, mark), [], "nothing is told before the commit");
        assert_eq!((s.player().loyalty, s.player().gold), (0, Gold(price)));
        let record = settle(&mut s, Ok(()));
        assert_eq!(record.gold.map(|gold| gold.delta.get()), Some(-price));
        assert!(record.ops.is_empty(), "no item moves");
        let [EconomyLogEntry::Gold { delta, reason }] = record.log[..] else {
            panic!("one gold row, got {:?}", record.log);
        };
        assert_eq!((delta.get(), reason.get()), (-price, REASON));
        assert_eq!(
            (s.player().loyalty, s.player().gold),
            (i64::from(package), Gold(0))
        );
        assert_eq!(
            s.player().loyalty_monthly,
            0,
            "bought points are not earned"
        );
        assert_eq!(told(&s, mark), [(0, package, price.to_string())]);
        let shown = s.pawn_calls::<pawn::SendClinetLoyaltyChangeParams>(mark);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].new_loyalty, u64::try_from(package).ok());
        assert_eq!(s.told(mark).1, 1, "the client's gold");
        assert_eq!(s.items().len(), 1, "the scroll stays");
    }
}

#[tokio::test]
async fn a_purchase_is_refused_with_the_clients_codes() {
    type Change = fn(&mut Services);
    let none: Change = |_| {};
    let dead: Change = |s| {
        s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    };
    let cases: [(&str, Change, i32, i32, &str); 10] = [
        ("dead", dead, 100, 1, "100000"),
        ("fishing", busy, 250, 1, "400000"),
        ("no amount", none, 0, 2, ""),
        ("below 0", none, -100, 2, ""),
        ("no such package", none, 101, 2, ""),
        ("the most an i32 holds", none, i32::MAX, 2, ""),
        (
            "one point left",
            |s| s.player_mut().loyalty = 1,
            500,
            3,
            "1000000",
        ),
        (
            "a gold too little",
            |s| s.player_mut().gold = Gold(99_999),
            100,
            5,
            "100000",
        ),
        (
            "no gold",
            |s| s.player_mut().gold = Gold(0),
            500,
            5,
            "1000000",
        ),
        (
            "points and no gold",
            |s| {
                s.player_mut().gold = Gold(0);
                s.player_mut().loyalty = 7;
            },
            100,
            3,
            "100000",
        ),
    ];
    for (what, change, package, code, price) in cases {
        let mut s = rich(2_000_000).await;
        change(&mut s);
        let before = (s.player().gold, s.player().loyalty);
        let mark = s.mark();
        buy(&mut s, package, None);
        let points = i32::try_from(before.1).unwrap();
        assert_eq!(told(&s, mark), [(code, points, price.to_owned())], "{what}");
        s.no_item_job();
        assert_eq!((s.player().gold, s.player().loyalty), before, "{what}");
        // R-SEC-3: a package the window does not have is recorded once, a refusal of normal play never.
        let impossible = f64::from(u8::from(code == 2));
        assert_eq!(s.violations("unexpected_message"), impossible, "{what}");
    }
}

/// The client's window names no player. The own pawn is the buyer; for another player nobody pays.
#[tokio::test]
async fn points_are_bought_for_oneself_only() {
    let mut s = rich(2_000_000).await;
    let at = s.h.viewer_at();
    let (_, ids) = s.h.subject(at);
    let mark = s.mark();
    buy(&mut s, 100, Some(ObjectRef::new(ids.pawn.0)));
    assert_eq!(told(&s, mark), [(2, 0, "100000".to_owned())]);
    s.no_item_job();
    assert_eq!(s.violations("unexpected_message"), 1.0, "another player");
    s.rest();
    let own = s.h.session().actor_ids().unwrap().pawn;
    buy(&mut s, 100, Some(ObjectRef::new(own.0)));
    settle(&mut s, Ok(()));
    assert_eq!(s.player().loyalty, 100);
    assert_eq!(s.violations("unexpected_message"), 1.0, "the own pawn");
}

/// Review M-1: the balance stays above the carry cap, so the gold record cannot be written. The commit
/// stands, so memory follows it all the same: points and result; the purchase wrote the bought points, so no
/// save writes them again (Phase 6 Task 12: saves write differences).
#[tokio::test]
async fn points_follow_the_commit_even_if_the_gold_cannot_be_shown() {
    let mut s = rich(crate::CAP.0 + 200_000).await;
    let mark = s.mark();
    buy(&mut s, 100, None);
    settle(&mut s, Ok(()));
    assert_eq!(s.told(mark).1, 0, "vacuum guard: no gold record");
    assert_eq!(
        (s.player().loyalty, s.player().gold),
        (100, Gold(crate::CAP.0 + 100_000))
    );
    assert_eq!(told(&s, mark), [(0, 100, "100000".to_owned())]);
    assert_eq!(s.player().unsaved_points(), (0, 0));
}

/// Review M-3: the log tells which package was bought, once, after the commit.
#[tokio::test]
async fn a_purchase_logs_its_package_and_price() {
    let mut s = rich(2_000_000).await;
    let lines = LogLines::default();
    let _guard = lines.install();
    buy(&mut s, 250, None);
    assert_eq!(
        lines.count(&["battle points bought"]),
        0,
        "before the commit"
    );
    settle(&mut s, Ok(()));
    assert_eq!(lines.count(&["battle points bought"]), 1);
    let character = format!("character_id={}", s.player().character.0);
    let told = [
        "INFO",
        "battle points bought",
        character.as_str(),
        "points=250",
        "price=400000",
    ];
    assert_eq!(lines.count(&told), 1);
}

#[tokio::test]
async fn a_flood_pays_once() {
    let mut s = rich(10_000_000).await;
    let mark = s.mark();
    for _ in 0..5 {
        buy(&mut s, 100, None);
    }
    s.rest();
    buy(&mut s, 500, None);
    assert_eq!(
        told(&s, mark).iter().map(|t| t.0).collect::<Vec<_>>(),
        [1; 5],
        "all but the first while it waits"
    );
    settle(&mut s, Ok(()));
    s.no_item_job();
    assert_eq!(
        (s.player().loyalty, s.player().gold),
        (100, Gold(9_900_000))
    );
    // After the commit the points themselves refuse the next one.
    s.rest();
    let mark = s.mark();
    buy(&mut s, 100, None);
    assert_eq!(told(&s, mark), [(3, 100, "100000".to_owned())]);
    s.no_item_job();
}

#[tokio::test]
async fn a_refused_transaction_costs_nothing() {
    let mut s = rich(2_000_000).await;
    let mark = s.mark();
    buy(&mut s, 250, None);
    settle(&mut s, Err(ItemTxnFailure::Conflict));
    assert_eq!(told(&s, mark), [(4, 0, "400000".to_owned())]);
    assert_eq!((s.player().loyalty, s.player().gold), (0, Gold(2_000_000)));
}

/// The save before the purchase brings what memory earned or lost; a kill while it waits is a difference
/// of its own, and the bought points are none: the purchase writes them (Phase 6 Task 12).
#[tokio::test]
async fn a_save_beside_a_purchase_writes_only_what_was_earned() {
    for (answer, bought) in [(Ok(()), 100), (Err(ItemTxnFailure::Conflict), 0)] {
        let mut s = rich(2_000_000).await;
        buy(&mut s, 100, None);
        let Ok(PersistJob::Snapshot(before)) = s.jobs.try_recv() else {
            panic!("a save goes before the purchase");
        };
        let points = before.points.unwrap();
        assert_eq!((points.battle_points, points.battle_points_monthly), (0, 0));
        // A kill meanwhile: its points count beside the bought ones.
        s.player_mut().change_loyalty(50, false);
        settle(&mut s, answer);
        assert_eq!(s.player().loyalty, 50 + bought);
        assert_eq!(s.player().unsaved_points(), (50, 0));
    }
}

/// The answer is lost: the player is disconnected, and its final save leaves the stored points alone.
#[tokio::test]
async fn an_unknown_outcome_leaves_the_points_to_the_database() {
    let mut s = rich(2_000_000).await;
    buy(&mut s, 100, None);
    settle(&mut s, Err(ItemTxnFailure::OutcomeUnknown));
    let last = std::iter::from_fn(|| s.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
            _ => None,
        })
        .expect("the disconnect's final save");
    assert_eq!(last.points.unwrap().battle_points, 0);
}
