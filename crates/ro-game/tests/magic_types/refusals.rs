//! Type 6 (`magst` §3.6): no Rise skill names a transformation, so a cast of one is refused before
//! anything is charged and its reason is logged (registered).

use crate::harness::{CASTING, Types, capture_logs, lands, on_self, result_of};
use crate::rows;

#[test]
fn type6_cast_is_refused_and_registered() {
    let mut t = Types::new(vec![rows::transform()], None);
    let (logs, _guard) = capture_logs();
    let mana = t.me().mana;
    let cast = on_self(CASTING, rows::TRANSFORM_ROW);
    let effects = t.judge(&cast);
    assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
    assert!(!lands(&effects), "nothing lands");
    t.send(cast);
    assert!(
        logs.text().contains("transform_not_built"),
        "the refusal names its reason"
    );
    assert_eq!(t.me().mana, mana, "nothing charged");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
    assert!(t.me().buffs.is_empty(), "no form");
}
