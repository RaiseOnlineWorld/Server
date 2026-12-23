//! What a character leaves behind with its class (Phase 4 Task 20 I-3): after a nation change the old
//! class's effects are gone and the skill bar holds the counterparts, after a job change it is empty; the
//! client is shown the new bar and the next save writes it.

use super::effects::{
    COUNTERPARTS, ITEM_BUFF, JOB_BUFF, JOB_BUFF_OF_ANOTHER, over_time, running, under_effects,
};
use super::*;
use ro_game::player::SkillShortcut;

/// A bar with the two skills of the warlord and a scroll between them.
fn fill_bar(s: &mut Services) {
    let skills = [JOB_BUFF_OF_ANOTHER, ITEM_BUFF, JOB_BUFF];
    s.player_mut().skill_bar = (0..)
        .zip(skills)
        .map(|(slot, magic)| SkillShortcut {
            column: 0,
            slot,
            fill: [0, 0],
            skill: magic.0,
        })
        .collect();
}

fn bar(s: &Services) -> Vec<i32> {
    s.player().skill_bar.iter().map(|slot| slot.skill).collect()
}

/// The filled slots of the bar the resync shows.
async fn shown_bar(s: &mut Services) -> Vec<i32> {
    let sync = s.h.tcp.drain().await.into_iter().find_map(|msg| {
        let msg = match msg {
            TcpMessage::ZlibEnvelopeS2c(e) => *e.compressed_block,
            other => other,
        };
        match msg {
            TcpMessage::InventoryFullSync(sync) => Some(sync),
            _ => None,
        }
    });
    let slots = sync.expect("the resync").skill_shortcuts;
    let skills = slots.iter().map(|slot| slot.skill_no);
    skills.filter(|skill| *skill != 0).collect()
}

/// The bar of the next save.
fn saved_bar(s: &mut Services) -> Vec<i32> {
    let save = std::iter::from_fn(|| s.jobs.try_recv().ok()).find_map(|job| match job {
        PersistJob::Snapshot(save) => save.shortcuts,
        _ => None,
    });
    save.expect("saved at once")
        .iter()
        .map(|b| b.magic_id)
        .collect()
}

#[tokio::test]
async fn a_new_nation_translates_the_skill_bar_and_ends_the_old_effects() {
    let mut s = with(NATION_SCROLL).await;
    under_effects(&mut s);
    fill_bar(&mut s);
    let points = [2, 0, 0, 0, 0, 50, 50, 0, 0, 0, 0];
    let player = s.player_mut();
    player.skill_points = points;
    player.stat_points = 9;
    let stats = player.stats;
    s.h.tcp.drain().await;
    ask_nation(&mut s, Nation::Elmorad);
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::ProteanKnight, "vacuum guard");
    let [rage, guard] = COUNTERPARTS;
    let translated = [guard.0, ITEM_BUFF.0, rage.0];
    assert_eq!(bar(&s), translated);
    assert_eq!(shown_bar(&mut s).await, translated);
    assert_eq!(saved_bar(&mut s), translated);
    assert_eq!(running(&s), [ITEM_BUFF, JOB_BUFF_OF_ANOTHER]);
    assert_eq!(over_time(&s), [ITEM_BUFF]);
    assert!(s.player().unit.combat.stealth.is_none());
    let p = s.player();
    assert_eq!(
        (p.skill_points, p.stat_points, p.stats),
        (points, 9, stats),
        "no point is lost or gained"
    );
}

#[tokio::test]
async fn a_new_job_empties_the_skill_bar_everywhere() {
    let mut s = with(NAME_SCROLL).await;
    fill_bar(&mut s);
    s.h.tcp.drain().await;
    press_job(&mut s, 3);
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage, "vacuum guard");
    assert_eq!(bar(&s), [0_i32; 0]);
    assert_eq!(shown_bar(&mut s).await, [0_i32; 0]);
    assert_eq!(saved_bar(&mut s), [0_i32; 0]);
}

#[tokio::test]
async fn a_new_race_keeps_the_skill_bar() {
    let mut s = with(RACE_SCROLL).await;
    fill_bar(&mut s);
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.answer(Ok(()));
    assert_eq!(s.player().race, Race::OrcWarriorFemale, "vacuum guard");
    assert_eq!(bar(&s), [JOB_BUFF_OF_ANOTHER.0, ITEM_BUFF.0, JOB_BUFF.0]);
}
