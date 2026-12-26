//! K278: the development command that sends one of the calls no recording shows to a GM's own client.

use super::*;
use ro_game::gm::{DebugCall, MAX_DEBUG_CALL_REPEAT};

async fn send(g: &mut Gm, call: DebugCall, repeat: u8) -> Result<GmOutcome, GmError> {
    let character = g.h.character;
    g.execute(GmCommand::DebugCall {
        character,
        call,
        repeat,
    })
    .await
}

/// The bunches on the GM's own pawn channel since `mark` that carry `R`, with their reliability.
fn sent<R: Rpc>(g: &Gm, mark: usize) -> Vec<(R, bool)> {
    let channel = g.h.pawn_channel();
    g.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| {
            ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C)
                .into_iter()
                .filter_map(|item| match item {
                    ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                        Some((ue_client::decode::<R>(&params), d.reliable))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Each resolved call reaches the GM's own pawn with its parameters, unreliable, as often as asked.
// covers: rpc:ModularPlayerCharacter_C.PlayerMultiSetRotation
// covers: rpc:ModularPlayerCharacter_C.SkillRangeDebugClient rpc:ModularPlayerCharacter_C.ahmedtest
// covers: rpc:ModularPlayerCharacter_C.bpf__MultiCast__pf
// covers: rpc:ModularPlayerCharacter_C.bpf__runOnOwnerClinet__pf
#[tokio::test]
async fn a_full_gm_gets_each_call_on_its_own_pawn() {
    let mut g = gm(Authority::AuthorityGameMaster).await;

    let mark = g.mark();
    let rotation = DebugCall::PlayerMultiSetRotation {
        value: 3,
        yaw_bits: 90.5_f64.to_bits(),
    };
    assert_eq!(send(&mut g, rotation, 3).await, Ok(GmOutcome::Accepted));
    g.h.update();
    let got = sent::<pawn::PlayerMultiSetRotationParams>(&g, mark);
    let one = (
        pawn::PlayerMultiSetRotationParams {
            value: Some(3),
            yaw: Some(90.5),
        },
        false,
    );
    assert_eq!(got, vec![one.clone(), one.clone(), one]);

    let mark = g.mark();
    let range = DebugCall::SkillRangeDebugClient {
        skill_id: 108,
        range_bits: 1500.0_f32.to_bits(),
        damage: 7,
    };
    send(&mut g, range, 1).await.unwrap();
    g.h.update();
    assert_eq!(
        sent::<pawn::SkillRangeDebugClientParams>(&g, mark),
        [(
            pawn::SkillRangeDebugClientParams {
                skill_id: Some(108),
                range: Some(1500.0),
                damage: Some(7),
            },
            false
        )]
    );

    let mark = g.mark();
    send(&mut g, DebugCall::Ahmedtest { type_value: 2 }, 1)
        .await
        .unwrap();
    send(&mut g, DebugCall::MultiCast, 2).await.unwrap();
    send(&mut g, DebugCall::RunOnOwnerClient, 1).await.unwrap();
    g.h.update();
    assert_eq!(
        sent::<pawn::AhmedtestParams>(&g, mark),
        [(
            pawn::AhmedtestParams {
                type_value: Some(2)
            },
            false
        )]
    );
    assert_eq!(sent::<pawn::BpfMultiCastPfParams>(&g, mark).len(), 2);
    assert_eq!(
        sent::<pawn::BpfRunOnOwnerClinetPfParams>(&g, mark),
        [(pawn::BpfRunOnOwnerClinetPfParams {}, false)]
    );
}

/// The authority is the one the instance holds at the call: a player, a limited GM, and a GM whose
/// right was taken away get nothing; a repeat out of its bounds and a production server send nothing.
#[tokio::test]
async fn only_a_full_gm_of_a_development_server_gets_a_call() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let call = DebugCall::RunOnOwnerClient;
    let count = |g: &Gm, mark| sent::<pawn::BpfRunOnOwnerClinetPfParams>(g, mark).len();

    let mark = g.mark();
    assert_eq!(send(&mut g, call, 1).await, Ok(GmOutcome::Accepted));
    g.h.update();
    assert_eq!(count(&g, mark), 1, "vacuum guard: a full GM gets it");

    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        g.h.instance.player_mut(g.h.viewer).unwrap().authority = authority;
        let mark = g.mark();
        assert_eq!(
            send(&mut g, call, 1).await,
            Err(GmError::Refused(GmRefusal::DebugCallNotAGm)),
            "{authority:?}"
        );
        g.h.update();
        assert_eq!(count(&g, mark), 0, "{authority:?}");
    }

    g.h.instance.player_mut(g.h.viewer).unwrap().authority = Authority::AuthorityGameMaster;
    for repeat in [0, MAX_DEBUG_CALL_REPEAT + 1] {
        assert_eq!(
            send(&mut g, call, repeat).await,
            Err(GmError::OutOfRange("repeat"))
        );
    }
    let mut ctx = g.h.gm_context();
    ctx.development = false;
    let character = g.h.character;
    let refused = execute(
        &ctx,
        GmCommand::DebugCall {
            character,
            call,
            repeat: 1,
        },
    )
    .await;
    assert_eq!(refused, Err(GmError::DevelopmentOnly));
    let mark = g.mark();
    g.h.update();
    assert_eq!(count(&g, mark), 0);
}
