//! The requests that change nothing: a skill transfer without its scroll, the engine's rename.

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

// covers: rpc:MMOPlayerController_C.ServerChangeName
#[tokio::test]
async fn the_engines_rename_changes_no_name() {
    let mut s = with(NAME_SCROLL).await;
    let before = state(s.player());
    let lines = LogLines::default();
    let guard = lines.install();
    s.controller_rpc(&pc::ServerChangeNameParams {
        s: Some(FString::new(NAME)),
    });
    drop(guard);
    // The proof that the call arrived and was read: the handler's own line, one per call.
    assert_eq!(lines.count(&["DEBUG", "the engine's rename ignored"]), 1);
    assert_eq!(lines.count(&["INFO", "the engine's rename ignored"]), 0);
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
