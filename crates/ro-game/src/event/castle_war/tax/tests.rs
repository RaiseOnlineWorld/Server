#![allow(clippy::unwrap_used)]
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventModuleKind;

use super::*;

const OWNER: ClanId = ClanId(11);
const RIVAL: ClanId = ClanId(12);

fn share(percent: u8) -> TaxShare {
    TaxShare::new(percent).unwrap()
}

fn sell(ledger: &mut TaxLedger, tax: i64, percent: u8) {
    if let Some(tax) = CollectedTax::of_committed_sale(Gold(tax)) {
        ledger.collect(tax, share(percent));
    }
}

/// What the next write would carry.
fn next(ledger: &mut TaxLedger) -> Option<i64> {
    ledger.begin_write(None).map(|deposit| deposit.gold.0)
}

#[test]
fn share_follows_the_setting() {
    for (percent, expected) in [
        (3, Some(300)),
        (5, Some(500)),
        (0, None),
        (100, Some(10_000)),
    ] {
        let mut ledger = TaxLedger::new(Some(OWNER));
        sell(&mut ledger, 10_000, percent);
        assert_eq!(next(&mut ledger), expected, "{percent} %");
    }
    assert_eq!(TaxShare::new(101), None);
}

#[test]
fn the_cap_is_a_setting_that_may_be_missing() {
    let config = |cap: &str| {
        let text = format!(
            r#"{{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500,
                "tax_share_percent": 3{cap}}}"#
        );
        match EventConfig::read(EventModuleKind::CastleWar, &text).unwrap() {
            EventConfig::CastleWar(config) => config,
            other => unreachable!("{other:?}"),
        }
    };
    assert_eq!(balance_cap(&config("")), None);
    assert_eq!(
        balance_cap(&config(r#", "maximum_tax_balance": 5000"#)),
        Some(Gold(5000))
    );
}

#[test]
fn a_deposit_names_the_owner_and_the_cap() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 100, 3);
    assert_eq!(
        ledger.begin_write(Some(Gold(5000))),
        Some(TaxDeposit {
            owner: OWNER,
            gold: Gold(3),
            cap: Some(Gold(5000)),
        })
    );
}

/// 0.9 gold a sale: nothing is lost and nothing rounded up on the way.
#[test]
fn small_sales_pay_what_one_large_sale_pays() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 30, 3);
    assert_eq!(next(&mut ledger), None, "0.9 gold");
    sell(&mut ledger, 30, 3);
    assert_eq!(next(&mut ledger), Some(1), "1.8 gold");
    ledger.settle(TaxWriteEnd::Written(Gold(1)));
    for _ in 0..98 {
        sell(&mut ledger, 30, 3);
    }
    // 100 sales, 3000 tax: 90 gold in all.
    assert_eq!(next(&mut ledger), Some(89));
}

#[test]
fn a_changed_setting_counts_from_the_next_sale() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 50, 3); // 1.5
    sell(&mut ledger, 50, 5); // 2.5
    assert_eq!(next(&mut ledger), Some(4));
}

#[test]
fn no_owner_collects_nothing() {
    let mut ledger = TaxLedger::new(None);
    sell(&mut ledger, 1_000_000, 3);
    assert_eq!(next(&mut ledger), None);
    // The first owner starts at nothing.
    ledger.owner_changed(Some(OWNER));
    assert_eq!(next(&mut ledger), None);
}

#[test]
fn a_sale_without_a_tax_reports_nothing() {
    assert_eq!(CollectedTax::of_committed_sale(Gold(0)), None);
    assert_eq!(CollectedTax::of_committed_sale(Gold(-3)), None);
}

#[test]
fn one_write_at_a_time_and_later_sales_wait() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 1000, 3);
    assert_eq!(next(&mut ledger), Some(30));
    sell(&mut ledger, 2000, 3);
    assert_eq!(next(&mut ledger), None, "a write is under way");
    ledger.settle(TaxWriteEnd::Written(Gold(30)));
    assert_eq!(next(&mut ledger), Some(60));
}

#[test]
fn an_unknown_flush_adds_nothing_twice() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 1000, 3);
    assert_eq!(next(&mut ledger), Some(30));
    ledger.settle(TaxWriteEnd::Unknown);
    assert_eq!(next(&mut ledger), None);
    assert!(!ledger.is_writing());
}

#[test]
fn a_failed_flush_is_written_with_the_next_one() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 1000, 3);
    assert_eq!(next(&mut ledger), Some(30));
    sell(&mut ledger, 100, 3);
    ledger.settle(TaxWriteEnd::Failed);
    assert_eq!(next(&mut ledger), Some(33));
    // A second answer to the same write changes nothing.
    ledger.settle(TaxWriteEnd::Written(Gold(33)));
    ledger.settle(TaxWriteEnd::Failed);
    assert_eq!(next(&mut ledger), None);
}

#[test]
fn the_end_of_a_write_follows_the_database() {
    let io = || sqlx::Error::Io(std::io::Error::other("connection reset"));
    assert_eq!(
        TaxWriteEnd::of(&Ok(Some(Gold(7)))),
        TaxWriteEnd::Written(Gold(7))
    );
    assert_eq!(TaxWriteEnd::of(&Ok(None)), TaxWriteEnd::NotTheOwner);
    assert_eq!(
        TaxWriteEnd::of(&Err(DbError::CommitUnknown(io()))),
        TaxWriteEnd::Unknown
    );
    assert_eq!(
        TaxWriteEnd::of(&Err(DbError::Query(io()))),
        TaxWriteEnd::Failed
    );
}

#[test]
fn an_owner_that_changes_during_the_day() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, 1000, 3);
    let late = ledger.begin_write(None).unwrap();
    assert_eq!(late.owner, OWNER);
    sell(&mut ledger, 100, 3);
    ledger.owner_changed(Some(RIVAL));
    // The write for the former owner came too late: its gold is gone, not paid to somebody else.
    ledger.settle(TaxWriteEnd::NotTheOwner);
    sell(&mut ledger, 200, 3);
    assert_eq!(
        ledger.begin_write(None),
        Some(TaxDeposit {
            owner: RIVAL,
            gold: Gold(9),
            cap: None,
        })
    );
    // The owner's clan is dissolved: nothing of its time waits for the next one.
    sell(&mut ledger, 1000, 3);
    ledger.owner_changed(None);
    ledger.settle(TaxWriteEnd::Failed);
    ledger.owner_changed(Some(OWNER));
    assert_eq!(next(&mut ledger), None);
}

/// Whatever the sales and the ends of the writes: the balance holds at most the share of the sum.
#[test]
fn the_balance_never_passes_the_share_of_the_sum() {
    let ends = [
        TaxWriteEnd::Failed,
        TaxWriteEnd::Written(Gold(0)),
        TaxWriteEnd::Unknown,
        TaxWriteEnd::Written(Gold(0)),
    ];
    let mut ledger = TaxLedger::new(Some(OWNER));
    let (mut taxes, mut balance, mut given_up) = (0_i64, 0_i64, 0_i64);
    for round in 0..400_usize {
        let tax = i64::try_from(round * 37 % 101).unwrap();
        taxes += tax;
        sell(&mut ledger, tax, 3);
        let Some(gold) = next(&mut ledger) else {
            continue;
        };
        let end = ends[round % ends.len()];
        match end {
            TaxWriteEnd::Written(_) => balance += gold,
            TaxWriteEnd::Unknown => given_up += gold,
            _ => {}
        }
        ledger.settle(end);
        assert!(balance * 100 <= taxes * 3, "round {round}");
    }
    let rest = next(&mut ledger).unwrap_or(0);
    assert!(balance > 0 && given_up > 0, "both ends were met");
    assert_eq!(balance + given_up + rest, taxes * 3 / 100);
}

#[test]
fn a_huge_tax_does_not_overflow() {
    let mut ledger = TaxLedger::new(Some(OWNER));
    sell(&mut ledger, i64::MAX, 100);
    sell(&mut ledger, i64::MAX, 100);
    assert_eq!(next(&mut ledger), Some(i64::MAX));
    ledger.settle(TaxWriteEnd::Written(Gold(i64::MAX)));
    assert_eq!(next(&mut ledger), Some(i64::MAX));
}

#[test]
fn only_the_leader_of_the_owner_withdraws() {
    let leader = |clan| Withdrawer {
        clan,
        is_leader: true,
    };
    let check = |who, owner, gold| check_withdrawal(who, owner, Gold(100), Gold(gold));
    let ours = leader(Some(OWNER));
    assert_eq!(check(ours, Some(OWNER), 100), Ok((OWNER, Gold(100))));
    let member = Withdrawer {
        clan: Some(OWNER),
        is_leader: false,
    };
    for (who, owner, gold, refusal) in [
        (ours, Some(RIVAL), 1, WithdrawalRefusal::NotTheOwner),
        (ours, None, 1, WithdrawalRefusal::NotTheOwner),
        (leader(None), None, 1, WithdrawalRefusal::NotTheOwner),
        (member, Some(OWNER), 1, WithdrawalRefusal::NotTheLeader),
        (ours, Some(OWNER), 0, WithdrawalRefusal::Amount),
        (ours, Some(OWNER), -1, WithdrawalRefusal::Amount),
        (ours, Some(OWNER), 101, WithdrawalRefusal::Balance),
    ] {
        assert_eq!(check(who, owner, gold), Err(refusal));
    }
}

#[test]
fn client_shows_the_share_and_the_balance() {
    assert_eq!(
        CastleTaxView::new(share(3), Some(Gold(1_000_000)), Gold(250)),
        CastleTaxView {
            percent: 3,
            maximum_balance: 1_000_000,
            balance: 250,
        }
    );
    assert_eq!(
        CastleTaxView::new(share(3), None, Gold(0)).maximum_balance,
        0
    );
}
