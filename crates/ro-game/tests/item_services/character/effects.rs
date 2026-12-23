//! What a job change does to the running effects (K208, fix round 1 M-6): the ones the old job's skills
//! put on the character end, the ones of items, premiums and other casters stay.

use std::time::Instant;

use super::*;
use ro_content::{MagicBase, MagicId};
use ro_game::buff::{Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::magic::type9::{Detection, Stealth, StealthState};
use ro_game::magic::{OverTimeKind, OverTimeSlot};
use ro_game::unit::UnitRef;

/// Skills of the warlord's pages; `ITEM_BUFF` is a scroll's.
pub const JOB_BUFF: MagicId = MagicId(106_001);
pub const JOB_BUFF_OF_ANOTHER: MagicId = MagicId(106_002);
pub const ITEM_BUFF: MagicId = MagicId(500_001);
/// The two in the other nation, on the pages of its warrior.
pub const COUNTERPARTS: [MagicId; 2] = [MagicId(206_001), MagicId(206_002)];
/// A speed-up of the warlord's free page, for nothing, and its counterpart of the other nation.
pub const FREE_SPRINT: MagicId = MagicId(500_002);
pub const FREE_SPRINT_ABROAD: MagicId = MagicId(500_003);

/// The common speed skills of the warlord's free page (`common::speed_buff`) and the numbers of their
/// counterparts of the other nation, which a nation change needs to translate the bar.
const SPEED_SKILLS: [i32; 4] = [
    crate::common::SPRINT,
    crate::common::SLOW,
    crate::common::LONG_SPEED_UP,
    crate::common::ABSURD_SPEED_UP,
];
const ABROAD: i32 = 100_000_000;

/// A skill of the warlord's, one another warlord casts on this character, and a scroll's.
pub fn skills(builder: ContentBuilder) -> ContentBuilder {
    let builder = SPEED_SKILLS.into_iter().fold(builder, |builder, id| {
        let (base, rows) = crate::common::speed_buff(id + ABROAD, 600, 100);
        builder.magic_def(
            MagicBase {
                english_name: crate::common::speed_buff_name(id),
                class: Some(PlayerClass::ProteanKnight),
                ..base
            },
            rows,
        )
    });
    let class = Some(PlayerClass::Warlord);
    [
        (JOB_BUFF, class, "Rage", None),
        (JOB_BUFF_OF_ANOTHER, class, "Guard", None),
        (
            COUNTERPARTS[0],
            Some(PlayerClass::ProteanKnight),
            "Rage",
            None,
        ),
        (
            COUNTERPARTS[1],
            Some(PlayerClass::ProteanKnight),
            "Guard",
            None,
        ),
        (ITEM_BUFF, None, "Scroll", Some(crate::POTION)),
        (FREE_SPRINT, class, "Sprint", None),
        (
            FREE_SPRINT_ABROAD,
            Some(PlayerClass::ProteanKnight),
            "Sprint",
            None,
        ),
    ]
    .into_iter()
    .fold(builder, |builder, (id, class, name, required_item)| {
        let (base, rows) = crate::common::speed_buff(id.0, 600, 100);
        builder.magic_def(
            MagicBase {
                english_name: name.to_owned(),
                class,
                required_item,
                ..base
            },
            rows,
        )
    })
}

fn buff(magic: MagicId, kind: i32, caster: UnitRef, ends_at: Instant) -> Buff {
    Buff {
        magic,
        kind: BuffType(kind),
        ends_at,
        caster,
        applied: Default::default(),
        debuff: false,
        speed_percent: 100,
    }
}

pub fn running(s: &Services) -> Vec<MagicId> {
    s.player().unit.buffs.iter().map(|b| b.magic).collect()
}

/// The buffs of the old job, of a scroll and of another warlord; a stealth, a detection and two heals
/// over time.
pub fn under_effects(s: &mut Services) -> UnitRef {
    let me = UnitRef::Player(s.h.viewer);
    let at = s.h.viewer_at();
    let other = UnitRef::Player(s.h.subject(at).0);
    let later = s.h.clock.now() + Duration::from_secs(600);
    let mut effects: Vec<Effect> = [
        buff(JOB_BUFF, 101, me, later),
        buff(ITEM_BUFF, 102, me, later),
        buff(JOB_BUFF_OF_ANOTHER, 103, other, later),
    ]
    .into_iter()
    .map(|buff| Effect::ApplyBuff { to: me, buff })
    .collect();
    s.h.instance.apply(&mut effects);
    let combat = &mut s.player_mut().unit.combat;
    combat.stealth = Some(Stealth {
        magic: JOB_BUFF,
        state: StealthState::UntilAttacking,
        until: later,
    });
    combat.detection = Some(Detection {
        magic: ITEM_BUFF,
        radius_cm: 2500,
        until: later,
    });
    combat.over_time = [JOB_BUFF, ITEM_BUFF]
        .map(|magic| OverTimeSlot {
            magic,
            owner: me,
            kind: OverTimeKind::Heal,
            per_tick: 1,
            ticks_left: 100,
            next_at: later,
            every: Duration::from_secs(2),
        })
        .into();
    assert_eq!(running(s), [JOB_BUFF, ITEM_BUFF, JOB_BUFF_OF_ANOTHER]);
    me
}

pub fn over_time(s: &Services) -> Vec<MagicId> {
    let slots = &s.player().unit.combat.over_time;
    slots.iter().map(|slot| slot.magic).collect()
}

#[tokio::test]
async fn a_new_job_ends_the_effects_of_the_old_jobs_skills() {
    let mut s = with(NAME_SCROLL).await;
    under_effects(&mut s);
    press_job(&mut s, 3);
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage, "vacuum guard");
    assert_eq!(running(&s), [ITEM_BUFF, JOB_BUFF_OF_ANOTHER]);
    assert_eq!(over_time(&s), [ITEM_BUFF]);
    let combat = &s.player().unit.combat;
    assert!(combat.stealth.is_none(), "the old job's stealth");
    assert!(combat.detection.is_some(), "a scroll's detection");
}

/// The re-review's N-1: the detection of the old job's skill ends.
#[tokio::test]
async fn a_new_job_ends_the_old_jobs_detection() {
    let mut s = with(NAME_SCROLL).await;
    let until = s.h.clock.now() + Duration::from_secs(600);
    s.player_mut().unit.combat.detection = Some(Detection {
        magic: JOB_BUFF,
        radius_cm: 2500,
        until,
    });
    press_job(&mut s, 3);
    assert!(
        s.player().unit.combat.detection.is_some(),
        "vacuum guard: it runs until the commit"
    );
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage, "vacuum guard");
    assert_eq!(s.player().unit.combat.detection, None);
}

#[tokio::test]
async fn a_refused_job_change_and_a_new_race_end_no_effect() {
    let mut s = with(NAME_SCROLL).await;
    under_effects(&mut s);
    press_job(&mut s, 3);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(running(&s).len(), 3);
    let mut s = with(RACE_SCROLL).await;
    under_effects(&mut s);
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.answer(Ok(()));
    assert_eq!(s.player().race, Race::OrcWarriorFemale, "vacuum guard");
    assert_eq!(running(&s).len(), 3);
    assert!(s.player().unit.combat.stealth.is_some());
}
