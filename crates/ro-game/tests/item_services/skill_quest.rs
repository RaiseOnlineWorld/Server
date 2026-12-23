//! `NativeServerPlayerSkillQuest` before Phase 5 Task 16 (play test 2026-12-23, bug 4): the skill book's
//! request was dropped in silence. It is refused with a chat line, and nothing is taken.

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::Gold;

use crate::{held, inv, services};

const SKILL_BOOK: ro_util::ItemId = crate::awake::SKILL_BOOK;
const GOLD: i64 = 50_000_000;

// covers: rpc:MMOPlayerController_C.NativeServerPlayerSkillQuest
#[tokio::test]
async fn a_skill_quest_is_refused_with_a_line_and_takes_nothing() {
    for group in [1_u8, 2] {
        let mut s = services().await;
        s.set_items(&[(inv(0), held(1, SKILL_BOOK, 50))]);
        s.player_mut().gold = Gold(GOLD);
        s.controller_rpc(&pc::NativeServerPlayerSkillQuestParams {
            open_guest: None,
            item_group: Some(group),
        });
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains("skill book")),
            "group {group}: one refusal line, got {lines:?}"
        );
        s.no_job();
        assert_eq!(
            s.item(inv(0)).map(|i| i.amount),
            Some(50),
            "group {group}: no book taken"
        );
        assert_eq!(s.player().gold, Gold(GOLD), "group {group}: no gold taken");
        assert!(
            s.player().unlocked_skills.is_empty(),
            "group {group}: nothing opened"
        );
        assert_eq!(
            s.violations("malformed_packet"),
            0.0,
            "group {group}: decoded"
        );
    }
}

/// K287 (1): the 17.0.0 client sends the right-click of a skill book as an equip (c2s 0x29). It is a
/// use: the skill quest's refusal line, no violation, nothing worn or taken.
// covers: tcp:0x29:send_equip_item
#[tokio::test]
async fn a_right_click_of_the_skill_book_over_the_equip_request_gives_the_line() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SKILL_BOOK, 50))]);
    s.h.send_tcp(ro_protocol::TcpMessage::SendEquipItem(
        ro_protocol::tcp::SendEquipItem {
            inv_index: 0,
            equip_type: ro_protocol::enums::EquipmentType::None,
        },
    ));
    s.h.tick();
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("skill book")),
        "one refusal line, got {lines:?}"
    );
    s.no_job();
    assert_eq!(s.item(inv(0)).map(|i| i.amount), Some(50), "no book taken");
    assert_eq!(s.violations("unexpected_message"), 0.0, "normal play");
    assert_eq!(s.violations("malformed_packet"), 0.0, "normal play");
}
