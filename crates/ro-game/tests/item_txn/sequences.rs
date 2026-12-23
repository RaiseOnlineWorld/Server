//! Random rearrange sequences over the first six inventory slots (proptest).

use super::*;

// ---------------------------------------------------------------- rearrange sequences

/// One step of a random rearrange sequence over the first six inventory slots.
#[derive(Debug, Clone)]
enum Step {
    Move(u16, u16),
    Split(u16, u16, u32),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0u16..6, 0u16..6).prop_map(|(from, to)| Step::Move(from, to)),
        (0u16..6, 0u16..6, 1u32..9999).prop_map(|(from, to, count)| Step::Split(from, to, count)),
    ]
}

proptest! {
    #[test]
    fn any_rearrange_sequence_keeps_each_serial_in_one_place_and_the_totals(
        steps in proptest::collection::vec(step(), 1..60)
    ) {
        let content = content();
        let mut bag = inventory(
            &[
                (0, potions(1, 9000)),
                (1, potions(2, 9990)),
                (2, ItemInstance::plain(ItemSerial(3), ARROW, 500, 0)),
                (3, sword(4)),
            ],
            &content,
        );
        let before = (total(&bag, POTION), total(&bag, ARROW), total(&bag, SWORD));
        let mut applied = 0;
        for step in steps {
            let action = match step {
                Step::Move(from, to) => TxnAction::Move { from: inv(from), to: inv(to) },
                Step::Split(from, to, count) => TxnAction::Split {
                    from: inv(from),
                    to: inv(to),
                    count,
                },
            };
            // A refused request changes nothing; a planned one always applies.
            if let Ok(txn) = plan(&bag, Gold(0), &content.items, &LIMITS, request(action)) {
                prop_assert_eq!(txn.class(), TxnClass::Rearrange);
                prop_assert_eq!(txn.gold_delta(), 0);
                bag.apply(&txn, &content.items).unwrap();
                applied += 1;
            }
            // No piece is made or lost, whatever the sequence.
            prop_assert_eq!(
                (total(&bag, POTION), total(&bag, ARROW), total(&bag, SWORD)),
                before
            );
            // Every serial is in exactly one place and no stack passes the maximum.
            let held: Vec<i64> = bag.all().map(|e| e.item.serial.0).collect();
            let distinct: std::collections::BTreeSet<i64> = held.iter().copied().collect();
            prop_assert_eq!(held.len(), distinct.len());
            prop_assert!(bag.all().all(|e| e.item.amount >= 1 && e.item.amount <= MAX_STACK));
            prop_assert!(bag.all().all(|e| e.is_stack || e.item.amount == 1));
        }
        // Vacuum guard: the sequences are not all refusals (the first step alone may be).
        prop_assume!(applied > 0);
    }
}
