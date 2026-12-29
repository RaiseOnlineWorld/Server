//! K371: the skill tables read again from the database count at once, without a restart (`/ReLoadMagic` hands
//! the new content to the instances the way every reload does, `instance/content.rs`).

use ro_content::ContentHandle;
use ro_game::effect::Effect;
use ro_protocol::enums::ReplicationType;

use crate::class_buffs::{STRIKE, arm, strike};
use crate::harness::{CASTING, Types, content_of, flatten, targeted};

/// The damage the caster's [`STRIKE`] at the monster would deal now (compute, read-only).
fn strike_damage(t: &Types) -> i32 {
    let request = targeted(CASTING, STRIKE, t.w.monster_actor(), ReplicationType::AiRep);
    let hits: Vec<i32> = flatten(&t.judge(&request))
        .into_iter()
        .filter_map(|e| match e {
            Effect::SkillHit { outcome, .. } => Some(outcome.damage),
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "one hit");
    hits[0]
}

#[test]
fn a_skill_read_again_counts_without_a_restart() {
    let mut t = Types::new(vec![strike(STRIKE, 200, 0)], None);
    arm(&mut t);
    let handle = ContentHandle::new(content_of(vec![strike(STRIKE, 200, 0)]).build().unwrap());
    t.w.instance.follow_content(handle.clone());
    t.w.step();
    let before = strike_damage(&t);
    assert!(before > 100, "vacuum guard: {before}");
    // The skill's value is changed in the database and read again.
    handle
        .replace(content_of(vec![strike(STRIKE, 800, 0)]).build().unwrap())
        .unwrap();
    t.w.step();
    let after = strike_damage(&t);
    assert!(after > 3 * before, "{before} before, {after} after");
}
