//! The Skill Recovery Scroll (K232 (1)): used after a change of nation, it moves every opened quest skill to
//! the present nation, once, and closes it in the other one.

use ro_content::Race;
use ro_db::SkillMove;
use ro_game::item::{Inventory, ItemInstance, SlotRef};

use super::*;

const OTHER_GUARD: i32 = GUARD + NATION_STEP;
const OTHER_FIRE: i32 = FIRE + NATION_STEP;
const DONE: i32 = 0;
const NO_SCROLL: i32 = 1;
const NOTHING: i32 = 2;
const BUSY: i32 = 3;
const FAILED: i32 = 4;

/// Replaces the items of a player who changed its nation: [`Services::set_items`] checks the race of the
/// costumes, which is the old nation's.
fn replace_items(s: &mut Services, items: &[(SlotRef, ItemInstance)]) {
    let mut inventory = Inventory::new();
    for (at, held) in items {
        inventory.place(*at, *held, false).unwrap();
    }
    s.player_mut().inventory = inventory;
}

/// A Protean Knight with two scrolls, who opened `skills` before.
async fn moved_over(skills: &[i32]) -> Services {
    let mut s = ready().await;
    s.set_items(&[
        (inv(3), held(1, RECOVERY_SCROLL, 1)),
        (inv(4), held(2, RECOVERY_SCROLL, 1)),
    ]);
    own(&mut s, skills);
    let player = s.player_mut();
    player.nation = Nation::Elmorad;
    player.race = Race::HumanWarriorBarbar;
    player.class = PlayerClass::ProteanKnight;
    // As the nation change leaves it.
    player.unlocked_skills.clear();
    s
}

fn use_scroll(s: &mut Services) {
    s.social_rpc(&social::ServerCharacterSkillTransferRequestParams {});
}

/// Code and list of each result since `mark`.
fn results(s: &Services, mark: usize) -> Vec<(i32, Vec<i32>)> {
    s.controller_calls::<social::ClientCharacterSkillTransferRequestResultParams>(mark)
        .into_iter()
        .map(|p| {
            let list = p.result_skill_quest_arr.unwrap_or_default();
            (p.i_result_code.unwrap_or(0), list)
        })
        .collect()
}

fn moves(steps: &[(i32, i32)]) -> Option<SkillUnlockChange> {
    let steps = steps.iter().map(|(from, to)| SkillMove {
        from: *from,
        to: *to,
    });
    Some(SkillUnlockChange::Move(steps.collect()))
}

/// Every row goes, the free one of another class too; the client gets the gate's list with code 0.
// covers: rpc:SocialSystemComponent_C.Server_CharacterSkillTransferRequest rpc:SocialSystemComponent_C.Client_CharacterSkillTransferRequestResult
#[tokio::test]
async fn the_scroll_moves_every_skill_of_every_class_and_is_used_up() {
    let mut s = moved_over(&[SLASH, GUARD]).await;
    let rows = [
        (SLASH, SkillUnlockSource::PrimaryCost),
        (GUARD, SkillUnlockSource::SecondaryCost),
        (FIRE, SkillUnlockSource::ClassChange),
    ]
    .map(|(magic, source)| SkillUnlock { magic, source });
    s.player_mut().skill_unlocks = ro_game::quest::unlocks::SkillUnlocks::from_stored(&rows);
    let mark = s.mark();
    use_scroll(&mut s);
    assert_eq!(results(&s, mark), [], "nothing before the commit");
    let record = s.answer(Ok(()));
    let to = [
        (SLASH, OTHER_NATION),
        (GUARD, OTHER_GUARD),
        (FIRE, OTHER_FIRE),
    ];
    assert_eq!(record.skill_unlock, moves(&to));
    assert!(record.service.is_none());
    assert_eq!(s.items(), [(inv(4), held(2, RECOVERY_SCROLL, 1))]);
    assert_eq!(open_now(&s), [OTHER_NATION, OTHER_GUARD]);
    assert_eq!(results(&s, mark), [(DONE, open_now(&s))]);
    let unlocks = &s.player().skill_unlocks;
    for ((old, new), row) in to.into_iter().zip(rows) {
        assert_eq!(unlocks.source(MagicId(old)), None, "closed over there");
        assert_eq!(unlocks.source(MagicId(new)), Some(row.source));
    }
    assert!(matches!(&s.lines().await[..], [(_, true)]));
}

/// Two uses in one second, and one after the commit: one scroll, one move.
#[tokio::test]
async fn a_second_use_takes_no_second_scroll() {
    let mut s = moved_over(&[SLASH]).await;
    let mark = s.mark();
    use_scroll(&mut s);
    use_scroll(&mut s);
    assert_eq!(results(&s, mark), [(BUSY, vec![])]);
    s.answer(Ok(()));
    s.no_item_job();
    s.rest();
    let mark = s.mark();
    use_scroll(&mut s);
    s.no_item_job();
    assert_eq!(results(&s, mark), [(NOTHING, vec![OTHER_NATION])]);
    assert_eq!(s.items(), [(inv(4), held(2, RECOVERY_SCROLL, 1))]);
}

/// Nothing opened, or everything open here already: the scroll stays.
#[tokio::test]
async fn a_scroll_that_would_open_nothing_is_kept() {
    for skills in [&[][..], &[OTHER_NATION], &[SLASH, OTHER_NATION]] {
        let mut s = moved_over(skills).await;
        let mark = s.mark();
        use_scroll(&mut s);
        s.no_item_job();
        assert_eq!(results(&s, mark).len(), 1);
        assert_eq!(results(&s, mark)[0].0, NOTHING, "{skills:?}");
        assert_eq!(s.items().len(), 2);
    }
}

/// One of two is open here: both rows go all the same, none is left behind to be worth its price again.
#[tokio::test]
async fn a_skill_open_on_both_sides_goes_along() {
    let mut s = moved_over(&[SLASH, GUARD, OTHER_NATION]).await;
    use_scroll(&mut s);
    let record = s.answer(Ok(()));
    let both = [(SLASH, OTHER_NATION), (GUARD, OTHER_GUARD)];
    assert_eq!(record.skill_unlock, moves(&both));
    assert_eq!(open_now(&s), [OTHER_NATION, OTHER_GUARD]);
}

#[tokio::test]
async fn no_scroll_no_state_and_no_commit_move_nothing() {
    type Change = fn(&mut Services);
    let cases: [(&str, i32, Change); 4] = [
        ("no scroll", NO_SCROLL, |s| replace_items(s, &[])),
        ("a protected scroll", NO_SCROLL, |s| {
            let sealed = ItemFlag::ItemFlagSealedSoulbound;
            replace_items(s, &[(inv(3), flagged(held(1, RECOVERY_SCROLL, 1), sealed))]);
        }),
        // In a trade: `trade/refusals.rs`.
        ("mining", BUSY, |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsMining;
        }),
        ("dead", BUSY, |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
        }),
    ];
    for (what, code, change) in cases {
        let mut s = moved_over(&[SLASH]).await;
        change(&mut s);
        let items = s.items();
        let mark = s.mark();
        use_scroll(&mut s);
        s.no_item_job();
        assert_eq!(results(&s, mark), [(code, vec![])], "{what}");
        assert_eq!(s.items(), items, "{what}");
    }

    let mut s = moved_over(&[SLASH]).await;
    let mark = s.mark();
    use_scroll(&mut s);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(results(&s, mark), [(FAILED, vec![])]);
    assert_eq!(s.items().len(), 2);
    assert_eq!(open_now(&s), [0; 0]);
    let kept = s.player().skill_unlocks.source(MagicId(SLASH));
    assert_eq!(kept, Some(SkillUnlockSource::PrimaryCost));
}

/// The whole way: open, change the nation, use the scroll in the same second as the change, wait, use it.
#[tokio::test]
async fn during_the_nation_change_the_scroll_waits_for_its_end() {
    let mut s = ready().await;
    s.set_items(&[
        (inv(3), held(1, NATION_SCROLL, 1)),
        (inv(4), held(2, RECOVERY_SCROLL, 1)),
    ]);
    own(&mut s, &[SLASH]);
    let mark = s.mark();
    s.social_rpc(&social::ServerCharacterNationChangeRequestParams {
        new_character_nation: Some(Nation::Elmorad),
    });
    use_scroll(&mut s);
    assert_eq!(results(&s, mark), [(BUSY, vec![SLASH])]);
    s.answer(Ok(()));
    s.no_item_job();
    assert_eq!(s.player().class, PlayerClass::ProteanKnight);
    assert_eq!(open_now(&s), [0; 0]);
    s.rest();
    use_scroll(&mut s);
    s.answer(Ok(()));
    assert_eq!(open_now(&s), [OTHER_NATION]);
    assert_eq!(s.items(), []);
}

#[tokio::test]
async fn an_unknown_outcome_uses_one_scroll_at_most() {
    let mut s = moved_over(&[SLASH]).await;
    use_scroll(&mut s);
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none(), "K145");
}
