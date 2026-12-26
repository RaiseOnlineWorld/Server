//! The skill quests through the instance (Phase 5 Task 16, `ro_game::quest::skill`): the book is used, one
//! Exchange takes the price and unlocks the skill, and the gate's list and the client's list are one. The
//! changes of class and nation (K232) with it.

use ro_content::quest::{SkillQuest, SkillQuestCost};
use ro_content::test_support::ContentBuilder;
use ro_content::{MagicId, Nation, PlayerClass};
use ro_db::{SkillUnlock, SkillUnlockChange, SkillUnlockSource};
use ro_game::item::ItemTxnFailure;
use ro_protocol::enums::{ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use crate::awake::SKILL_BOOK;
use crate::character::NATION_SCROLL;
use crate::{PURSE, Services, asset, flagged, held, inv, rows, services};

#[path = "skill_quest/recovery_scroll.rs"]
mod recovery_scroll;

/// Tome of Ability.
pub const TOME: ItemId = ItemId(389_045_000);
/// Skill Recovery Scroll.
pub const RECOVERY_SCROLL: ItemId = ItemId(389_046_000);
/// Two skills of the harness's class (Warlord), two of the mage its job button 3 names; each stands for the
/// skill [`NATION_STEP`] higher in the other nation, the first of them is [`OTHER_NATION`].
const SLASH: i32 = 501;
const GUARD: i32 = 502;
const FIRE: i32 = 511;
const ICE: i32 = 512;
const OTHER_NATION: i32 = 521;
const NATION_STEP: i32 = 20;
const LEVEL: i32 = 70;
const GOLD: i64 = 250_000;
const BOOKS: u32 = 15;
/// `DeleteOperationQuest` 2, `EGoldLossType::Skill` 10.
const REMOVAL: i16 = 2;
const FEE: i16 = 10;

/// The two nations' assets of a skill have one name in two folders.
fn path(magic: i32) -> String {
    let (folder, name) = if magic < OTHER_NATION {
        ("Lunaskar", magic)
    } else {
        ("Protean", magic - NATION_STEP)
    };
    format!("/Game/MMO/Quests/PlayerSkillQuest/{folder}/Skill{name}.Skill{name}")
}

pub fn skill_quests(builder: ContentBuilder) -> ContentBuilder {
    let skill = |magic, nation, class, minimum_level| SkillQuest {
        magic: MagicId(magic),
        asset_path: path(magic),
        nation,
        class,
        minimum_level,
        primary: SkillQuestCost {
            gold: Gold(GOLD),
            items: vec![(SKILL_BOOK, BOOKS)],
        },
        secondary: SkillQuestCost {
            gold: Gold(0),
            items: vec![(TOME, 1)],
        },
    };
    let (karus, elmorad) = (Nation::Karus, Nation::Elmorad);
    [
        skill(SLASH, karus, PlayerClass::Warlord, LEVEL),
        skill(GUARD, karus, PlayerClass::Warlord, LEVEL + 5),
        skill(FIRE, karus, PlayerClass::Archmage, LEVEL),
        skill(ICE, karus, PlayerClass::Archmage, LEVEL - 10),
        skill(OTHER_NATION, elmorad, PlayerClass::ProteanKnight, LEVEL),
        skill(
            GUARD + NATION_STEP,
            elmorad,
            PlayerClass::ProteanKnight,
            LEVEL + 5,
        ),
        skill(
            FIRE + NATION_STEP,
            elmorad,
            PlayerClass::ProteanArchmage,
            LEVEL,
        ),
        skill(
            ICE + NATION_STEP,
            elmorad,
            PlayerClass::ProteanArchmage,
            LEVEL - 10,
        ),
    ]
    .into_iter()
    .fold(builder, ContentBuilder::skill_quest)
}

/// A level-70 Warlord with 20 books in two stacks and a tome.
async fn ready() -> Services {
    let mut s = services().await;
    s.set_items(&[
        (inv(0), held(1, SKILL_BOOK, 10)),
        (inv(1), held(2, SKILL_BOOK, 10)),
        (inv(2), held(3, TOME, 1)),
    ]);
    s.player_mut().level = LEVEL;
    assert_eq!(s.player().class, PlayerClass::Warlord);
    s
}

fn open(s: &mut Services, magic: i32, group: u8) {
    s.controller_rpc(&pc::NativeServerPlayerSkillQuestParams {
        open_guest: Some(asset(&path(magic))),
        item_group: Some(group),
    });
}

/// The lists of opened skills the client got since `mark`.
fn lists(s: &Services, mark: usize) -> Vec<Vec<i32>> {
    s.pawn_calls::<pawn::ClinetRecvSkillOpenParams>(mark)
        .into_iter()
        .map(|p| p.new_skill_quest.unwrap_or_default())
        .collect()
}

/// What the gate of a cast reads.
fn open_now(s: &Services) -> Vec<i32> {
    s.player().unlocked_skills.iter().map(|m| m.0).collect()
}

fn paid(magic: i32) -> SkillUnlockChange {
    SkillUnlockChange::Open(SkillUnlock {
        magic,
        source: SkillUnlockSource::PrimaryCost,
    })
}

// covers: rpc:MMOPlayerController_C.NativeServerPlayerSkillQuest rpc:ModularPlayerCharacter_C.ClinetRecvSkillOpen
#[tokio::test]
async fn gold_books_and_unlock_go_in_one_exchange() {
    let mut s = ready().await;
    let mark = s.mark();
    open(&mut s, SLASH, 1);
    assert_eq!(open_now(&s), [0; 0], "closed until the commit");
    assert_eq!(lists(&s, mark).len(), 0);
    let record = s.answer(Ok(()));
    assert_eq!(record.skill_unlock, Some(paid(SLASH)));
    assert_eq!(
        rows(&record),
        (
            vec![(SKILL_BOOK.0, -10, REMOVAL), (SKILL_BOOK.0, -5, REMOVAL)],
            vec![(-GOLD, FEE)]
        )
    );
    assert_eq!(open_now(&s), [SLASH]);
    assert_eq!(lists(&s, mark), [[SLASH]], "the gate's list");
    assert_eq!(s.player().gold, Gold(PURSE.0 - GOLD));
    assert_eq!(
        s.items(),
        [(inv(1), held(2, SKILL_BOOK, 5)), (inv(2), held(3, TOME, 1))]
    );
    assert!(matches!(&s.lines().await[..], [(_, true)]));
}

/// Built and never sent (R19): the player opens the window from the skill menu, and when the official server
/// opens it is not known. The record names the skill of its skill quest and reads back as the client reads
/// it.
// covers: rpc:MMOPlayerController_C.OpenClinetPlayerSkillQuest
#[tokio::test]
async fn the_skill_window_record_names_the_skill() {
    use ro_protocol::rep::Rpc;
    let s = ready().await;
    let skill = s.content.quests.skill_quest(MagicId(SLASH)).unwrap();
    let record = s.player().skill_quest_window(skill);
    assert_eq!(record.skill_id, Some(SLASH));
    let mut w = ro_bitstream::BitWriter::new();
    record
        .write_params(&mut w, &mut crate::ue_client::AnyRefs)
        .unwrap();
    let bits = ro_net_ue::Bits::from_writer(w);
    let read: pc::OpenClinetPlayerSkillQuestParams = crate::ue_client::decode(&bits);
    assert_eq!(read, record);
}

#[tokio::test]
async fn the_chosen_group_is_paid_not_the_other() {
    let mut s = ready().await;
    open(&mut s, SLASH, 2);
    let record = s.answer(Ok(()));
    assert_eq!(rows(&record), (vec![(TOME.0, -1, REMOVAL)], vec![]));
    assert_eq!(
        record.skill_unlock,
        Some(SkillUnlockChange::Open(SkillUnlock {
            magic: SLASH,
            source: SkillUnlockSource::SecondaryCost,
        }))
    );
    assert_eq!(s.player().gold, PURSE);
    assert_eq!(open_now(&s), [SLASH]);
}

#[tokio::test]
async fn a_skill_opens_once() {
    let mut s = ready().await;
    open(&mut s, SLASH, 2);
    // A second request while the first waits, in the same second and after it.
    open(&mut s, SLASH, 1);
    s.rest();
    open(&mut s, SLASH, 1);
    s.answer(Ok(()));
    s.no_item_job();
    s.rest();
    open(&mut s, SLASH, 1);
    s.no_item_job();
    assert_eq!(open_now(&s), [SLASH]);
    assert_eq!(s.player().gold, PURSE, "only the tome was taken");
    // Vacuum guard: another skill is served.
    s.player_mut().level = LEVEL + 5;
    s.rest();
    open(&mut s, GUARD, 1);
    s.answer(Ok(()));
    assert_eq!(open_now(&s), [SLASH, GUARD]);
}

#[tokio::test]
async fn every_check_refuses_with_a_line_and_takes_nothing() {
    type Change = fn(&mut Services);
    let nothing: Change = |_| {};
    let cases: [(&str, i32, u8, Change); 11] = [
        ("another class", FIRE, 1, nothing),
        ("the other nation", OTHER_NATION, 1, nothing),
        ("a level too low", GUARD, 1, nothing),
        ("no such skill quest", 999, 1, nothing),
        ("no way to pay", SLASH, 0, nothing),
        ("a third way to pay", SLASH, 3, nothing),
        ("the gold one short", SLASH, 1, |s| {
            s.player_mut().gold = Gold(GOLD - 1);
        }),
        ("a book short", SLASH, 1, |s| {
            s.set_items(&[(inv(0), held(1, SKILL_BOOK, BOOKS - 1))]);
        }),
        ("a protected stack", SLASH, 1, |s| {
            let sealed = flagged(held(1, SKILL_BOOK, 50), ItemFlag::ItemFlagSealedSoulbound);
            s.set_items(&[(inv(0), sealed)]);
        }),
        ("no tome", SLASH, 2, |s| {
            s.set_items(&[(inv(0), held(1, SKILL_BOOK, 50))]);
        }),
        ("dead", SLASH, 1, |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
        }),
    ];
    for (what, magic, group, change) in cases {
        let mut s = ready().await;
        change(&mut s);
        let before = (s.items(), s.player().gold);
        let mark = s.mark();
        open(&mut s, magic, group);
        s.no_job();
        assert_eq!((s.items(), s.player().gold), before, "{what}");
        assert_eq!(open_now(&s), [0; 0], "{what}");
        assert_eq!(lists(&s, mark).len(), 0, "{what}");
        assert!(matches!(&s.lines().await[..], [(_, false)]), "{what}");
    }
}

#[tokio::test]
async fn a_refused_payment_opens_nothing() {
    let mut s = ready().await;
    let mark = s.mark();
    open(&mut s, SLASH, 1);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(open_now(&s), [0; 0]);
    assert_eq!(lists(&s, mark).len(), 0);
    assert_eq!(s.player().gold, PURSE);
    assert!(matches!(&s.lines().await[..], [(_, false)]));
}

#[tokio::test]
async fn an_unknown_outcome_does_not_open_twice() {
    let mut s = ready().await;
    open(&mut s, SLASH, 1);
    let job = s.next_item_job();
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    // The next entry reads what the database holds; nothing here can ask again.
    assert!(s.h.instance.player(s.h.viewer).is_none(), "K145");
}

/// The payment counts pieces by the rule of the quest items (`ro_game::quest::items`, P9-362): a book
/// whose time is over, or one in a state that keeps it from being used up, does not pay; a timed one does.
#[tokio::test]
async fn a_book_pays_by_the_rule_of_the_quest_items() {
    use ro_game::item::{Inventory, ItemInstance};
    use ro_game::quest::skill::{OpenRefusal, plan_opening};

    let s = ready().await;
    let now = s.now();
    let soon = now + jiff::SignedDuration::from_secs(60);
    let book = |change: &dyn Fn(&mut ItemInstance)| {
        let mut item = held(1, SKILL_BOOK, BOOKS);
        change(&mut item);
        item
    };
    let params = pc::NativeServerPlayerSkillQuestParams {
        open_guest: Some(asset(&path(SLASH))),
        item_group: Some(1),
    };
    let cases = [
        ("plain", book(&|_| {}), true),
        ("timed", book(&|i| i.expires_at = Some(soon)), true),
        ("over", book(&|i| i.expires_at = Some(now)), false),
        (
            "duplicate",
            book(&|i| i.flag = ItemFlag::ItemFlagDuplicate),
            false,
        ),
        (
            "locked",
            book(&|i| i.flag = ItemFlag::ItemFlagLockall),
            false,
        ),
    ];
    let mut refused = 0;
    for (what, item, pays) in cases {
        let mut player = s.player().clone();
        let mut bag = Inventory::new();
        bag.place(inv(0), item, true).unwrap();
        player.inventory = bag;
        let planned = plan_opening(&player, &params, &s.content, now);
        if pays {
            assert!(planned.is_ok(), "{what}: {planned:?}");
        } else {
            assert_eq!(
                planned.err(),
                Some(OpenRefusal::Items(SKILL_BOOK)),
                "{what}"
            );
            refused += 1;
        }
    }
    assert_eq!(refused, 3, "vacuum guard");
}

/// Gives the player `skills` as paid ones, as if it had entered with them.
fn own(s: &mut Services, skills: &[i32]) {
    let rows: Vec<SkillUnlock> = skills
        .iter()
        .map(|magic| SkillUnlock {
            magic: *magic,
            source: SkillUnlockSource::PrimaryCost,
        })
        .collect();
    let player = s.player_mut();
    player.skill_unlocks = ro_game::quest::unlocks::SkillUnlocks::from_stored(&rows);
    player.unlocked_skills = skills.iter().map(|magic| MagicId(*magic)).collect();
}

fn press_job(s: &mut Services, button: i32) {
    s.social_rpc(&social::JobChangeRequestParams {
        i_job_index: Some(button),
    });
}

/// K232 (2): one skill open, so one of the new class, the lowest; it is written with the change.
#[tokio::test]
async fn a_new_job_opens_as_many_skills_as_the_old_one_had() {
    let mut s = ready().await;
    own(&mut s, &[SLASH]);
    let mark = s.mark();
    press_job(&mut s, 3);
    let record = s.answer(Ok(()));
    assert!(record.service.is_some(), "one transaction");
    assert_eq!(
        record.skill_unlock,
        Some(SkillUnlockChange::Give(vec![ICE]))
    );
    assert_eq!(s.player().class, PlayerClass::Archmage);
    assert_eq!(open_now(&s), [ICE], "the old class's skill is closed");
    assert_eq!(lists(&s, mark), [[ICE]]);
    assert_eq!(
        s.player().skill_unlocks.source(MagicId(SLASH)),
        Some(SkillUnlockSource::PrimaryCost),
        "and kept"
    );
}

#[tokio::test]
async fn a_new_job_without_an_opened_skill_gives_nothing() {
    let mut s = ready().await;
    press_job(&mut s, 3);
    let record = s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage);
    assert_eq!(record.skill_unlock, None);
    assert_eq!(open_now(&s), [0; 0]);
}

/// K232 (1): without the scroll the other nation starts closed, and the set is there on a return.
#[tokio::test]
async fn the_old_nations_skills_are_closed_and_kept() {
    let mut s = ready().await;
    s.set_items(&[(inv(3), held(1, NATION_SCROLL, 1))]);
    own(&mut s, &[SLASH, GUARD]);
    let mark = s.mark();
    s.social_rpc(&social::ServerCharacterNationChangeRequestParams {
        new_character_nation: Some(Nation::Elmorad),
    });
    let record = s.answer(Ok(()));
    assert_eq!(record.skill_unlock, None, "nothing is written");
    assert_eq!(s.player().nation, Nation::Elmorad);
    assert_eq!(open_now(&s), [0; 0]);
    assert_eq!(lists(&s, mark), [[0; 0]], "the client closes them too");

    s.rest();
    s.player_mut()
        .inventory
        .place(inv(3), held(4, NATION_SCROLL, 1), false)
        .unwrap();
    let mark = s.mark();
    s.social_rpc(&social::ServerCharacterNationChangeRequestParams {
        new_character_nation: Some(Nation::Karus),
    });
    // The class the first change gave is saved with the progress before the second one.
    let job = s.next_item_job();
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.player().class, PlayerClass::Warlord);
    assert_eq!(open_now(&s), [SLASH, GUARD]);
    assert_eq!(lists(&s, mark), [[SLASH, GUARD]]);
}

/// The last list the client got since `mark` and the list of the next login are the list the gate of a
/// cast reads, and it is not empty.
fn the_client_has_the_gates_list(s: &Services, mark: usize, what: &str) {
    let gate = open_now(s);
    assert!(!gate.is_empty(), "{what}: vacuum guard");
    assert_eq!(lists(s, mark).last(), Some(&gate), "{what}");
    assert_eq!(
        s.player().opened_skills().new_skill_quest,
        Some(gate),
        "{what}: the login's list"
    );
}

/// Plan Task 16: `ClinetRecvSkillOpen` is written from the field the gate reads, after an unlock, a level
/// reached and a change of class, so the client's window and the gate cannot differ.
#[tokio::test]
async fn the_client_list_equals_the_gate() {
    let mut s = ready().await;
    let mark = s.mark();
    open(&mut s, SLASH, 1);
    s.answer(Ok(()));
    the_client_has_the_gates_list(&s, mark, "the first unlock");

    s.player_mut().level = LEVEL + 5;
    s.rest();
    let mark = s.mark();
    open(&mut s, GUARD, 2);
    s.answer(Ok(()));
    the_client_has_the_gates_list(&s, mark, "the second unlock");
    assert_eq!(open_now(&s), [SLASH, GUARD]);

    s.rest();
    let mark = s.mark();
    press_job(&mut s, 3);
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage);
    the_client_has_the_gates_list(&s, mark, "the change of class");
    assert_eq!(open_now(&s), [FIRE, ICE], "as many as before");
}

/// K287 (1): the 17.0.0 client sends the right-click of a skill book as an equip (c2s 0x29). It is a use,
/// and a skill book opens skills from its window only (`NativeServerPlayerSkillQuest`): nothing worn, taken
/// or said, no violation, as on the official server (K293 (2)).
// covers: tcp:0x29:send_equip_item
#[tokio::test]
async fn a_right_click_of_the_skill_book_over_the_equip_request_changes_nothing() {
    let mut s = ready().await;
    s.set_items(&[(inv(0), held(1, SKILL_BOOK, 50))]);
    // The lines before the right-click are not its.
    let _ = s.lines().await;
    s.h.send_tcp(ro_protocol::TcpMessage::SendEquipItem(
        ro_protocol::tcp::SendEquipItem {
            inv_index: 0,
            equip_type: ro_protocol::enums::EquipmentType::None,
        },
    ));
    s.h.tick();
    assert_eq!(s.lines().await, [] as [(String, bool); 0]);
    s.no_job();
    assert_eq!(s.item(inv(0)).map(|i| i.amount), Some(50), "no book taken");
    assert_eq!(s.violations("unexpected_message"), 0.0, "normal play");
    assert_eq!(s.violations("malformed_packet"), 0.0, "normal play");
}
