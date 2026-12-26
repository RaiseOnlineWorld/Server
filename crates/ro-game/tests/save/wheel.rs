//! The quest wheel across entries (Phase 5 Task 14): the instance, the writer, World and the repository. The
//! wait a spin wrote is read again at the next entry, so leaving and coming back gives no second spin. What
//! a single stay does is in `quest_accept/wheel.rs`.

use super::quests::{POTION, Stay, builder, stay_in};
use super::*;
use jiff::{SignedDuration, Timestamp};
use ro_content::quest::{QuestRegistration, RegistrationType, ZoneBase};
use ro_content::test_support::bring_quest;
use ro_db::AccountPremium;
use ro_game::premium::Premiums;
use ro_game::quest::QuestRpc;
use ro_game::quest::rules::QuestSettings;
use ro_game::quest::wheel::{SpinRefusal, WheelSettings, may_spin};
use ro_protocol::enums::{EPremiumType, EQuestSystemType};
use ro_util::QuestId;

/// The one quest of the wheel, for one player.
const SPUN: QuestId = QuestId(41);
const WHEEL: EQuestSystemType = EQuestSystemType::DynamicWheelQuest;
/// The official time of every wheel quest.
const MINUTES: u32 = 240;
/// The level the wheel asks for.
const LEVEL: i32 = 84;

/// The two quests of the fixture and [`SPUN`] on the wheel.
fn content() -> Content {
    let mut quest = bring_quest(SPUN.0, "Test/Quest41", POTION, 1);
    quest.system = WHEEL;
    quest.expiration_minutes = Some(MINUTES);
    quest.is_auto_complete = true;
    quest.is_only_solo = true;
    builder()
        .quest_registration(QuestRegistration {
            id: SPUN.0,
            quest: SPUN,
            kind: RegistrationType::WheelSolo,
            npc: None,
            zone: ZoneBase(0),
            is_every_server: true,
            is_enabled: true,
        })
        .quest(quest)
        .build()
        .unwrap()
}

fn now(s: &Stay) -> Timestamp {
    Timestamp::from_millisecond(s.f.clock.unix_millis()).unwrap()
}

/// The level and the premium the wheel asks for, given again after every entry: the test stores neither.
fn qualify(s: &mut Stay) {
    let now = now(s);
    let premium = AccountPremium {
        premium_type: i16::from(u8::from(EPremiumType::XpPremium)),
        active_server: 0,
        expires_at: now + SignedDuration::from_hours(240),
        is_active: true,
    };
    let player = s.player();
    player.level = LEVEL;
    player.premiums = Premiums::from_stored(
        &[premium],
        now.as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
}

fn judge(s: &mut Stay) -> Result<(), SpinRefusal> {
    let (now, content) = (now(s), s.f.content.clone());
    let rules = (WheelSettings::default(), QuestSettings::default());
    may_spin(s.player(), &content.quests, &rules.0, &rules.1, now)
}

/// `Server_GetRandomDynamicQuest` for one player.
fn spin(s: &mut Stay) {
    let id = s.id();
    let solo = QuestRpc::Spin {
        is_party: false,
        system: WHEEL,
    };
    s.instance.quest_request(id, solo);
}

fn accepted(s: &Stay) -> Vec<QuestId> {
    let placed = s.instance.player(s.id()).unwrap();
    let log = &placed.player.quests;
    log.accepted().iter().map(|quest| quest.quest).collect()
}

/// The earliest next spin the repository holds.
fn stored_wait(s: &Stay) -> Option<Timestamp> {
    s.f.characters.inner.next_wheel_spin(s.character)
}

#[tokio::test(start_paused = true)]
async fn a_relog_does_not_give_a_second_spin() {
    let mut s = stay_in(content(), &[]).await;
    qualify(&mut s);
    assert_eq!(judge(&mut s), Ok(()), "vacuum guard: the wheel turns");
    spin(&mut s);
    s.until(|s| accepted(s) == [SPUN]).await;
    let written = stored_wait(&s);
    assert!(written.is_some(), "the spin wrote its wait");
    assert_eq!(s.log().next_spin(), written);

    // In again with the quest: the wait comes back with it, and a spin holds nothing.
    s.relog().await;
    qualify(&mut s);
    assert_eq!(accepted(&s), [SPUN]);
    assert_eq!(s.log().next_spin(), written, "the entry reads the wait");
    assert_eq!(judge(&mut s), Err(SpinRefusal::Accepted));
    spin(&mut s);
    assert!(s.log().pending_accepts().is_empty(), "no second spin");

    // Given up (the wait of a failure), and in again: the wait alone keeps the wheel still.
    let id = s.id();
    s.instance.abandon_quest(id, SPUN).unwrap();
    s.until(|s| stored_wait(s) != written).await;
    let after = stored_wait(&s);
    s.relog().await;
    qualify(&mut s);
    assert_eq!(accepted(&s), []);
    assert_eq!(s.log().next_spin(), after);
    assert_eq!(judge(&mut s), Err(SpinRefusal::Wait));
    spin(&mut s);
    assert!(s.log().pending_accepts().is_empty(), "no second spin");
    assert_eq!(stored_wait(&s), after);
}
