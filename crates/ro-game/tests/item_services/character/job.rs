//! The job change (K208 (1)).

use super::*;

/// K208 (1): free, the gear stays on, every point comes back.
// covers: rpc:SocialSystemComponent_C.JobChangeRequest rpc:SocialSystemComponent_C.Client_CharacterJobChangeResult
#[tokio::test]
async fn a_new_job_is_free_and_resets_the_points() {
    let mut s = with(NAME_SCROLL).await;
    wear(&mut s);
    let items = s.items();
    let gold = s.player().gold;
    let player = s.player_mut();
    player.stats.strength = 200;
    player.stat_points = 1;
    player.skill_points = [2, 0, 0, 0, 0, 50, 50, 0, 0, 0, 0];
    let mark = s.mark();
    press_job(&mut s, 3);
    let record = s.answer(Ok(()));
    assert!(record.ops.is_empty() && record.log.is_empty() && record.gold.is_none());
    assert_eq!(
        record.service.as_deref(),
        Some(&ServiceChange::Identity {
            from: stored(),
            change: IdentityChange::Character {
                character: s.player().character,
                race: 16,
                class: 110,
                points: Some(Box::new(ResetPoints {
                    stats: [50, 40, 50, 80, 70],
                    stat_points: s.player().stat_points,
                    skill_points: FREE_SKILL,
                })),
            },
        })
    );
    let p = s.player();
    assert_eq!(
        (p.race, p.class),
        (Race::OrcMageMale, PlayerClass::Archmage)
    );
    assert_eq!((s.items(), p.gold), (items, gold));
    assert_eq!(
        (p.stats.strength, p.stats.intelligence),
        (50, 80),
        "the mage's"
    );
    assert!(p.stat_points > 1);
    assert_eq!(p.skill_points, [FREE_SKILL, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        jobs(&s, mark),
        [(0, Some(PlayerClass::Archmage), Some(Race::OrcMageMale), -1)]
    );
    assert_eq!(s.pawn_calls::<pawn::ClassChangeClinetParams>(mark).len(), 1);
    assert_eq!(
        s.pawn_calls::<pawn::AllPointChangeClinetParams>(mark).len(),
        1
    );
    assert_eq!(
        s.pawn_calls::<pawn::AllSkillPointChangeClinetParams>(mark)
            .len(),
        1
    );
    assert!(
        matches!(s.jobs.try_recv(), Ok(PersistJob::Snapshot(save))
            if save.progress.unwrap().skill_points[0] == FREE_SKILL),
        "the reset is saved at once"
    );
}

/// Fix round 1 I-2: the points are those of the level the character has when the change commits, so the
/// check of the next entry finds nothing to reset.
#[tokio::test]
async fn a_level_gained_while_the_change_waits_keeps_its_points() {
    use ro_game::progression::repair::{PointsCheck, StoredPoints, repair};
    let mut s = with(NAME_SCROLL).await;
    press_job(&mut s, 3);
    s.player_mut().level = LEVEL + 1;
    s.answer(Ok(()));
    let p = s.player();
    assert_eq!((p.level, p.class), (LEVEL + 1, PlayerClass::Archmage));
    assert_eq!(p.skill_points[0], FREE_SKILL + 2, "two a level");
    let stored = StoredPoints {
        stats: p.stats,
        stat_points: p.stat_points,
        skill_points: p.skill_points,
    };
    let checked = repair(p.level, p.class, 85, stored);
    assert_eq!(
        (checked.skill, checked.stat),
        (PointsCheck::Consistent, PointsCheck::Consistent)
    );
    let saved = std::iter::from_fn(|| s.jobs.try_recv().ok()).find_map(|job| match job {
        PersistJob::Snapshot(save) => save.progress,
        _ => None,
    });
    assert_eq!(saved.unwrap().skill_points[0], FREE_SKILL + 2);
}

// covers: rpc:SocialSystemComponent_C.Server_CharacterJobChangeRequest
#[tokio::test]
async fn a_job_waits_a_minute_after_the_last_one() {
    let ask = |s: &mut Services, class| {
        s.social_rpc(&social::ServerCharacterJobChangeRequestParams {
            new_character_class: Some(class),
        });
    };
    let mut s = with(NAME_SCROLL).await;
    ask(&mut s, PlayerClass::Archmage);
    s.answer(Ok(()));
    s.no_item_job();
    let done = s.h.clock.now();
    s.h.clock.advance(COOLDOWN - Duration::from_millis(500));
    let mark = s.mark();
    ask(&mut s, PlayerClass::Warlord);
    assert!(s.h.clock.now() - done < COOLDOWN, "vacuum guard");
    assert_eq!(jobs(&s, mark)[0].0, 3);
    s.no_item_job();
    s.h.clock.advance(Duration::from_millis(500));
    ask(&mut s, PlayerClass::Warlord);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.player().class, PlayerClass::Warlord);
}

#[tokio::test]
async fn a_job_is_refused_with_its_code() {
    type Change = fn(&mut Services);
    let none: Change = |_| {};
    let cases: [(&str, i32, Change, i32); 5] = [
        ("its own job", 1, none, 2),
        ("no such button", 0, none, 2),
        ("no row in the content", 4, none, 6),
        ("below the least level", 3, |s| s.player_mut().level = 0, 4),
        ("fishing", 3, busy, 5),
    ];
    for (what, button, change, code) in cases {
        let mut s = with(NAME_SCROLL).await;
        change(&mut s);
        let mark = s.mark();
        press_job(&mut s, button);
        assert_eq!(
            jobs(&s, mark),
            [(
                code,
                Some(PlayerClass::Warlord),
                Some(Race::OrcWarriorMale),
                -1
            )],
            "{what}"
        );
        s.no_job();
    }
    // A class of the other nation, or one no button names.
    for class in [PlayerClass::ProteanKnight, PlayerClass::LunaskarMage] {
        let mut s = with(NAME_SCROLL).await;
        let mark = s.mark();
        s.social_rpc(&social::ServerCharacterJobChangeRequestParams {
            new_character_class: Some(class),
        });
        assert_eq!(jobs(&s, mark)[0].0, 6, "{class:?}");
        s.no_job();
    }
}
