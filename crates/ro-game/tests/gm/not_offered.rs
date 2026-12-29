//! The buttons of the GM panel that this server does not offer (Phase 8 Task 21).

use super::*;
use ro_game::gm::NotOffered;
use ro_protocol::ue::ObjectRef;

/// All twelve and one of the editor pages, as a client sends them; the drop test asks for an emptied inventory.
fn send_all(h: &mut Harness) {
    gm_calls(
        h,
        &[
            call(
                &social::ServerDropTestRequestParams {
                    p_target: Some(ObjectRef::new(0)),
                    damege_higger: Some(ObjectRef::new(0)),
                    test_count: Some(1_000),
                    b_clear_inventory_before: true,
                },
                component(),
            ),
            call(&social::DumpAiKillArrParams {}, component()),
            call(
                &social::ServerGmGiveRewardExParams {
                    str_player_name: name("Ali"),
                    i_reward_type: Some(1),
                    i_reward_count: Some(1_000_000),
                },
                component(),
            ),
            call(
                &social::ServerSocialCommandReloadMagicParams {
                    reload_type: Some(1),
                },
                component(),
            ),
            call(
                &social::DumpCheckExistsAiKillArrParams {
                    monster_id: Some(750),
                },
                component(),
            ),
            call(&social::ServerScanRuneRatesParams {}, component()),
            call(&social::ServerLuckyDrawOpenParams {}, component()),
            call(&social::ServerLuckyDrawCleanSessionParams {}, component()),
            call(
                &social::ServerLuckyDrawCloseParams {
                    is_roll_and_close: true,
                },
                component(),
            ),
            call(
                &social::ServerLuckyDrawSessionParams {
                    lucky_session_id: Some(vec![1, i64::MAX]),
                    lucky_draw_id: Some(3),
                },
                component(),
            ),
            call(
                &social::ServerRecastSavedMagicParams {
                    str_player_name: name("Ali"),
                    buff_type: Some(0),
                },
                component(),
            ),
            call(
                &social::ServerChangeDamageOverrideByClassToClassParams { b_value: true },
                component(),
            ),
        ],
    );
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[call(
            &pawn::TestRandomizeQuestPoolParams { is_accept: true },
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    h.send(&[bunch]);
}

/// The system lines `h`'s player got.
async fn lines(h: &mut Harness) -> usize {
    let messages = drain(&mut h.tcp).await;
    messages
        .iter()
        .filter(|m| matches!(m, TcpMessage::WriteLogFromServer(_)))
        .count()
}

// covers: rpc:SocialSystemComponent_C.Server_DropTestRequest
// covers: rpc:SocialSystemComponent_C.DumpAIKillArr
// covers: rpc:SocialSystemComponent_C.DumpCheckExistsAIKillArr
// covers: rpc:ModularPlayerCharacter_C.TestRandomizeQuestPool
// covers: rpc:SocialSystemComponent_C.Server_GmGiveRewardEx
// covers: rpc:SocialSystemComponent_C.Server_SocialCommand_ReloadMagic
// covers: rpc:SocialSystemComponent_C.Server_ScanRuneRates
// covers: rpc:SocialSystemComponent_C.Server_RecastSavedMagic
// covers: rpc:SocialSystemComponent_C.Server_LuckyDrawOpen
// covers: rpc:SocialSystemComponent_C.Server_LuckyDrawCleanSession
// covers: rpc:SocialSystemComponent_C.Server_LuckyDrawClose
// covers: rpc:SocialSystemComponent_C.Server_LuckyDrawSession
// covers: rpc:SocialSystemComponent_C.Server_ChangeDamageOverrideByClassToClass
#[tokio::test]
async fn a_gm_reads_why_and_nothing_changes() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityGameMaster).await;
    drain(&mut h.tcp).await;
    let bag = |h: &Harness| {
        format!(
            "{:?}",
            h.instance.player(h.viewer).unwrap().player.inventory
        )
    };
    let before = bag(&h);
    send_all(&mut h);
    // The reload goes on to the server wiring (K371), which answers it there: one line fewer here.
    assert_eq!(lines(&mut h).await, NotOffered::ALL.len());
    assert_eq!(bag(&h), before);
    assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0);
    assert_eq!(violations(&metrics, "malformed_packet"), 0.0);
}

#[tokio::test]
async fn nobody_else_gets_an_answer() {
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let (mut h, metrics) = gm_harness(authority).await;
        drain(&mut h.tcp).await;
        send_all(&mut h);
        assert_eq!(lines(&mut h).await, 0, "{authority:?}");
        assert_eq!(
            violations(&metrics, "unauthorized_gm"),
            13.0,
            "{authority:?}"
        );
    }
}
