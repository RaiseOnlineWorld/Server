//! Saved buffs through the game (Phase 3 Task 28, K158; review I-2, I-3, I-5): the final save writes
//! them to the repository, the next entry loads them and replays them.

use super::*;

// ------------------------------------------------------------------------------------------------
// Saved buffs through the game (Phase 3 Task 28, K158; review I-2, I-3, I-5): the final save writes
// them to the repository, the next entry loads them and replays them.
// ------------------------------------------------------------------------------------------------

/// A scroll: `BuffType` 1, `MaxHP` +500 for 3600 s, used up from item 800017000, no class page (an
/// item buff, K158; test row).
const SCROLL: i32 = 30_900_100;
/// The scroll's item (`UseItem`).
const SCROLL_ITEM: i32 = 800_017_000;
/// `Strength of the Beast`: a class skill buff (`BuffType` 7, `Str` 30, 700 s, page 1125).
const BEAST: i32 = 30_156_622;
/// A slow (`BuffType` 40, `Speed` 50, 5 s) on an enemy, used up from an item (`UseItem`, no class
/// page): an item skill, but an enemy's debuff (the official `Slow` 29960745; test row).
const SLOW: i32 = 30_900_040;
/// The slow's item.
const SLOW_ITEM: i32 = 660_001_180;
/// A gathering scroll: Rise's own `BuffType` 206 (no column set), 7200 s, used up from an item, self
/// (the official `Gathering Speed Scroll`s; test row, review N-1).
const GATHER: i32 = 30_900_206;
/// The gathering scroll's item.
const GATHER_ITEM: i32 = 810_206_000;
/// A stun (`BuffType` 47, 3 s) on an enemy (test row).
const STUN: i32 = 30_900_047;

/// A self buff of `kind` with `moral`, page `page`, item `item`, for `duration` s; `edit` sets the
/// columns.
#[allow(clippy::too_many_arguments, reason = "test helper: the row's columns")]
fn buff_skill(
    id: i32,
    page: i32,
    item: i32,
    moral: ro_protocol::enums::SkillMoral,
    kind: i32,
    speed: i32,
    duration: u32,
    edit: impl FnOnce(&mut ro_content::MagicType4),
) -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let ro_content::MagicEffect::Buff(mut row) = rows::buff(id, kind, speed, duration) else {
        unreachable!()
    };
    edit(&mut row);
    let base = rows::base(id, page, 0, 0, item, 0.0, 0.0, 25.0, moral, (4, 0), 100, 9);
    (base, vec![ro_content::MagicEffect::Buff(row)])
}

/// The save tests' content with the four buffs above.
fn buff_content() -> Content {
    use ro_protocol::enums::SkillMoral;
    let skills = [
        buff_skill(
            SCROLL,
            0,
            SCROLL_ITEM,
            SkillMoral::MoralSelf,
            1,
            100,
            3600,
            |r| {
                r.maximum_health = 500;
            },
        ),
        buff_skill(BEAST, 1125, 0, SkillMoral::MoralSelf, 7, 100, 700, |r| {
            r.strength = 30;
        }),
        buff_skill(
            SLOW,
            0,
            SLOW_ITEM,
            SkillMoral::MoralEnemy,
            40,
            50,
            5,
            |_| {},
        ),
        buff_skill(
            GATHER,
            0,
            GATHER_ITEM,
            SkillMoral::MoralSelf,
            206,
            100,
            7200,
            |_| {},
        ),
        buff_skill(STUN, 0, 0, SkillMoral::MoralEnemy, 47, 100, 3, |_| {}),
    ];
    let mut builder = common::content_builder(common::dorion());
    for (base, rows) in skills {
        builder = builder.magic_def(base, rows);
    }
    builder.build().unwrap()
}

/// Lands `magic` on player `id` through the apply phase, as a landing does.
fn land(f: &Fixture, instance: &mut Instance, id: PlayerId, magic: i32) {
    let Some(ro_content::MagicEffect::Buff(row)) = f
        .content
        .magic
        .get(ro_content::MagicId(magic))
        .and_then(|def| def.first.clone())
    else {
        panic!("a buff row")
    };
    let me = UnitRef::Player(id);
    let unit = instance.player(id).unwrap().player.unit.clone();
    let victim = ro_game::buff::plan::Victim {
        who: me,
        unit: &unit,
        fields: None,
    };
    let source = ro_game::buff::plan::Source {
        caster: me,
        magic: ro_content::MagicId(magic),
        offensive: false,
        status_rate: None,
    };
    let mut stream = unit.streams.a;
    let buff = ro_game::buff::plan::victim(
        &source,
        &row,
        &victim,
        ro_game::buff::plan::duration_of(&row),
        f.clock.now(),
        &mut stream,
    )
    .unwrap();
    instance.apply(&mut vec![Effect::ApplyBuff { to: me, buff }]);
}

/// The wall-clock instant `ms` after the fixture's start.
fn wall(ms: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(START_MILLIS + ms).unwrap()
}

/// K158, review I-5 and N-1: through the game (final save, repository, entry, replay) only the item
/// buffs are saved, a Rise-own buff type (206) among them, not a class skill buff, an enemy's item
/// slow or a stun; they keep their remaining time while the player is away (the offline clock
/// pauses) and are replayed with it at the next entry, without a cost.
#[tokio::test(start_paused = true)]
async fn only_item_buffs_are_saved_and_keep_their_remaining_time_offline() {
    let f = fixture(buff_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ayse").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    for magic in [SCROLL, GATHER, BEAST, SLOW, STUN] {
        land(&f, &mut instance, id, magic);
    }
    let buffs = &instance.player(id).unwrap().player.unit.buffs;
    assert_eq!(buffs.len(), 5, "vacuum guard: all five run");
    // One second later the player logs out: the stun and the slow still run.
    f.clock.advance(Duration::from_secs(1));
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0);

    // 1000 s away; the next login waits for the final save.
    f.clock.advance(Duration::from_secs(1000));
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(
        saved(&f, character),
        [
            ro_db::SavedSkill {
                magic_id: SCROLL,
                expires_at: wall(1_000 + 3_599_000),
            },
            ro_db::SavedSkill {
                magic_id: GATHER,
                expires_at: wall(1_000 + 7_199_000),
            },
        ],
        "only the item buffs, each ending its remaining time after the logout"
    );
    let mana = again.row.mana;
    let id = f.join(&mut instance, &tx, again, &key).await.unwrap();
    instance.tick(f.clock.now());
    let unit = &instance.player(id).unwrap().player.unit;
    let scroll = unit
        .buffs
        .get(ro_game::buff::BuffType::MAX_HEALTH)
        .copied()
        .expect("replayed");
    assert_eq!(scroll.magic, ro_content::MagicId(SCROLL));
    assert_eq!(
        scroll.ends_at - f.clock.now(),
        Duration::from_secs(3599),
        "the 1000 s away do not count"
    );
    let gather = unit
        .buffs
        .get(ro_game::buff::BuffType(206))
        .copied()
        .expect("the Rise-own type replayed");
    assert_eq!(gather.ends_at - f.clock.now(), Duration::from_secs(7199));
    assert_eq!(
        unit.buffs.len(),
        2,
        "the skill buff, the enemy's item slow and the stun are not saved"
    );
    assert_eq!(unit.mana, mana, "no cost");
}

/// Review I-2: a player that leaves again before its saved buffs were replayed (a disconnect in the
/// loading screen, a quick zone change) keeps them: the final save writes the pending ones with their
/// remaining time.
#[tokio::test(start_paused = true)]
async fn saved_buffs_survive_a_leave_before_their_replay() {
    let f = fixture(buff_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Deniz").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    land(&f, &mut instance, id, SCROLL);
    f.clock.advance(Duration::from_secs(1));
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());

    // Back after 1000 s, and gone again in the next tick, before the replay.
    f.clock.advance(Duration::from_secs(1000));
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    let admitted = again.admission;
    assert_eq!(saved(&f, character).len(), 1, "vacuum guard: saved");
    f.join(&mut instance, &tx, again, &key).await.unwrap();
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0);

    let key = f.session(&account).await;
    let third = f.admit(&account, &key, character).await;
    assert_eq!(
        saved(&f, character),
        [ro_db::SavedSkill {
            magic_id: SCROLL,
            expires_at: wall(1_001_000 + 3_599_000),
        }],
        "the pending buff is saved again with its remaining time"
    );
    let id = f.join(&mut instance, &tx, third, &key).await.unwrap();
    instance.tick(f.clock.now());
    let scroll = instance
        .player(id)
        .unwrap()
        .player
        .unit
        .buffs
        .get(ro_game::buff::BuffType::MAX_HEALTH)
        .copied()
        .expect("replayed at the third entry");
    assert_eq!(scroll.ends_at - f.clock.now(), Duration::from_secs(3599));
}

/// Review I-3: the replay of a saved maximum-HP buff gives no HP: the player comes back with the HP
/// it left with (the entry's clamp to the unbuffed maximum is undone up to the restored maximum),
/// through a leave before the replay too.
#[tokio::test(start_paused = true)]
async fn a_replayed_maximum_hp_buff_does_not_heal() {
    let f = fixture(buff_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ece").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let unbuffed = instance.player(id).unwrap().player.unit.max_health;
    land(&f, &mut instance, id, SCROLL);
    let left_with = unbuffed + 300;
    {
        let unit = &mut instance.player_mut(id).unwrap().unit;
        assert_eq!(
            unit.max_health,
            unbuffed + 500,
            "vacuum guard: the scroll's maximum"
        );
        unit.health = left_with;
    }
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());

    // A leave before the replay keeps the HP too.
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(again.row.health, left_with, "vacuum guard: stored");
    let admitted = again.admission;
    f.join(&mut instance, &tx, again, &key).await.unwrap();
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());

    let key = f.session(&account).await;
    let third = f.admit(&account, &key, character).await;
    assert_eq!(third.row.health, left_with, "the HP the player left with");
    let id = f.join(&mut instance, &tx, third, &key).await.unwrap();
    instance.tick(f.clock.now());
    let unit = &instance.player(id).unwrap().player.unit;
    assert!(
        unit.buffs
            .get(ro_game::buff::BuffType::MAX_HEALTH)
            .is_some()
    );
    assert_eq!(unit.max_health, unbuffed + 500);
    assert_eq!(unit.health, left_with, "no heal from the replay");
}
