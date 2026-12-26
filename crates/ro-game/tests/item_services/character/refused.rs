//! The requests that change nothing: a skill transfer without its scroll, the engine's rename (refused, K376).

use super::*;
use crate::log_lines::LogLines;

/// Code 0 would make the client replace its unlocked skills. With the scroll: `skill_quest/recovery_scroll.rs`.
// covers: rpc:SocialSystemComponent_C.Server_CharacterSkillTransferRequest rpc:SocialSystemComponent_C.Client_CharacterSkillTransferRequestResult
#[tokio::test]
async fn a_skill_transfer_without_its_scroll_is_refused_with_a_code_other_than_done() {
    let mut s = with(NAME_SCROLL).await;
    let mark = s.mark();
    s.social_rpc(&social::ServerCharacterSkillTransferRequestParams {});
    let told = s.controller_calls::<social::ClientCharacterSkillTransferRequestResultParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].i_result_code, Some(1));
    s.no_job();
}

/// K376 (4): the engine's console rename is a decided refusal of level `low` (catalog `refusal`): it ends at the
/// dispatch point, changes no name, takes no scroll and writes no job. Its test stays.
// covers: rpc:MMOPlayerController_C.ServerChangeName
#[tokio::test]
async fn the_engines_rename_changes_no_name() {
    let refusal = ro_protocol::refusal::refused_rpc("MMOPlayerController_C", "ServerChangeName")
        .expect("a decided refusal");
    assert_eq!(
        (refusal.level, refusal.decision),
        (ro_protocol::refusal::RefusalLevel::Low, "K376")
    );
    assert!(refusal.is_silent());
    let mut s = with(NAME_SCROLL).await;
    let before = state(s.player());
    let lines = LogLines::default();
    let guard = lines.install();
    s.controller_rpc(&pc::ServerChangeNameParams {
        s: Some(FString::new(NAME)),
    });
    drop(guard);
    // The proof that the call arrived: the refusal's line, a violation's (`warn`) since the level is above
    // `expected`, once.
    let refused = [
        "WARN",
        "client request refused",
        "rpc:MMOPlayerController_C.ServerChangeName",
        "K376",
    ];
    assert_eq!(lines.count(&refused), 1);
    s.no_job();
    assert_eq!(state(s.player()), before);
    assert_eq!(s.items().len(), 1);
}

/// A scroll of the test shop does not block the service another scroll pays (final review M-5).
#[tokio::test]
async fn a_test_shop_scroll_is_passed_over() {
    let mut s = with(NAME_SCROLL).await;
    let free = ItemInstance {
        is_test_shop_item: true,
        ..held(9, NAME_SCROLL, 1)
    };
    s.set_items(&[(inv(0), free), (inv(3), scroll(NAME_SCROLL))]);
    ask_name(&mut s, NAME);
    s.answer(Ok(()));
    assert_eq!(s.player().name, NAME);
    assert_eq!(s.items(), [(inv(0), free)]);
}
