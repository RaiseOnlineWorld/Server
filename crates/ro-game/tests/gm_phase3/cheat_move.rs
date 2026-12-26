//! Phase 8 Task 21: the engine's cheat moves (`ClientCheatFly`, `ClientCheatGhost`, `ClientCheatWalk`) on the
//! own pawn of a full GM, by the admin command `cheat_move` (K240 (5): the authority the instance holds at the
//! call; K131: a full GM's moves are never pulled back).

use super::*;
use ro_game::gm::CheatMove;

async fn send(g: &mut Gm, mode: CheatMove) -> Result<GmOutcome, GmError> {
    let character = g.h.character;
    g.execute(GmCommand::CheatMove { character, mode }).await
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

/// How many of each of the three the GM's pawn got since `mark`: (fly, ghost, walk).
fn counts(g: &Gm, mark: usize) -> (usize, usize, usize) {
    (
        sent::<pawn::ClientCheatFlyParams>(g, mark).len(),
        sent::<pawn::ClientCheatGhostParams>(g, mark).len(),
        sent::<pawn::ClientCheatWalkParams>(g, mark).len(),
    )
}

/// Each mode reaches the GM's own pawn once, reliable, and only that one.
// covers: rpc:ModularPlayerCharacter_C.ClientCheatFly
// covers: rpc:ModularPlayerCharacter_C.ClientCheatGhost
// covers: rpc:ModularPlayerCharacter_C.ClientCheatWalk
#[tokio::test]
async fn a_full_gm_flies_ghosts_and_walks_again() {
    let mut g = gm(Authority::AuthorityGameMaster).await;

    let mark = g.mark();
    assert_eq!(send(&mut g, CheatMove::Fly).await, Ok(GmOutcome::Accepted));
    g.h.update();
    assert_eq!(
        sent::<pawn::ClientCheatFlyParams>(&g, mark),
        [(pawn::ClientCheatFlyParams {}, true)]
    );
    assert_eq!(counts(&g, mark), (1, 0, 0));

    let mark = g.mark();
    assert_eq!(
        send(&mut g, CheatMove::Ghost).await,
        Ok(GmOutcome::Accepted)
    );
    g.h.update();
    assert_eq!(
        sent::<pawn::ClientCheatGhostParams>(&g, mark),
        [(pawn::ClientCheatGhostParams {}, true)]
    );
    assert_eq!(counts(&g, mark), (0, 1, 0));

    let mark = g.mark();
    assert_eq!(send(&mut g, CheatMove::Walk).await, Ok(GmOutcome::Accepted));
    g.h.update();
    assert_eq!(
        sent::<pawn::ClientCheatWalkParams>(&g, mark),
        [(pawn::ClientCheatWalkParams {}, true)]
    );
    assert_eq!(counts(&g, mark), (0, 0, 1));
}

/// The authority is the one the instance holds at the call: a player and a limited GM get nothing.
#[tokio::test]
async fn only_a_full_gm_gets_a_cheat_move() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mark = g.mark();
    send(&mut g, CheatMove::Fly).await.unwrap();
    g.h.update();
    assert_eq!(counts(&g, mark), (1, 0, 0), "vacuum guard: a full GM flies");

    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        g.h.instance.player_mut(g.h.viewer).unwrap().authority = authority;
        let mark = g.mark();
        for mode in CheatMove::ALL {
            assert_eq!(
                send(&mut g, mode).await,
                Err(GmError::Refused(GmRefusal::CheatMoveNotAGm)),
                "{authority:?} {mode:?}"
            );
        }
        g.h.update();
        assert_eq!(counts(&g, mark), (0, 0, 0), "{authority:?}");
    }
}
