//! The walk style (Phase 4 Task 35: `ServerChangeLocamatif`, `MultiChangeLocamatif`), moved here from
//! `progression/options.rs`: client 17.0.0 has neither call, so a client of the served build cannot send them.

use std::time::Duration;

use ro_protocol::enums::LocamatifEnum;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;

use crate::harness::{Wire, wire};
use crate::ue_client::call;

/// The least time between two styles a player shows.
const SECOND: Duration = Duration::from_secs(1);

/// The styles sent on `channel` since `mark`.
fn styles(w: &Wire, mark: usize, channel: u32) -> Vec<LocamatifEnum> {
    w.h.calls_since::<pawn::MultiChangeLocamatifParams>(mark, channel)
        .iter()
        .map(|cast| cast.type_value.unwrap_or(LocamatifEnum::BasiniEg))
        .collect()
}

/// `count` styles that alternate, so that no two in a row are equal; the last one is `Walk2`.
fn alternating(count: usize) -> Vec<LocamatifEnum> {
    let styles: Vec<LocamatifEnum> = [LocamatifEnum::Walk1, LocamatifEnum::Walk2]
        .into_iter()
        .cycle()
        .take(count)
        .collect();
    assert_eq!(styles.last(), Some(&LocamatifEnum::Walk2), "vacuum guard");
    styles
}

/// The pawn's server body multicasts the style as it came, with no condition (cooked Blueprint
/// `ModularPlayerCharacter`, ubergraph 0x2ee77); the owner's client runs the multicast too.
// covers: rpc:ModularPlayerCharacter_C.ServerChangeLocamatif
// covers: rpc:ModularPlayerCharacter_C.MultiChangeLocamatif
#[tokio::test]
async fn a_walk_style_is_multicast_to_its_owner() {
    let mut w = wire().await;
    for style in [LocamatifEnum::Walk2, LocamatifEnum::Default] {
        w.h.clock.advance(SECOND);
        let mark = w.mark();
        w.pawn_rpc(&pawn::ServerChangeLocamatifParams {
            type_value: Some(style),
        });
        assert_eq!(
            w.calls::<pawn::MultiChangeLocamatifParams>(mark),
            [pawn::MultiChangeLocamatifParams {
                type_value: Some(style)
            }]
        );
    }
}

/// The observers' clients get the style on the walker's pawn.
#[tokio::test]
async fn a_walk_style_reaches_the_observers() {
    let mut w = wire().await;
    let (walker, ids) = w.h.subject(crate::remote::VIEWER + glam::Vec3::X * 300.0);
    w.h.update();
    let (channel, mark) = (w.h.channel_of(ids.pawn), w.mark());
    w.apply(vec![ro_game::effect::Effect::ChangeWalkStyle {
        player: walker,
        style: LocamatifEnum::Walk1,
    }]);
    let casts =
        w.h.calls_since::<pawn::MultiChangeLocamatifParams>(mark, channel);
    assert_eq!(casts.len(), 1);
    assert_eq!(casts[0].type_value, Some(LocamatifEnum::Walk1));
    assert!(w.calls::<pawn::MultiChangeLocamatifParams>(mark).is_empty());
}

/// A walker that asks for more styles in one tick than a reliable buffer holds (512) costs an
/// observer one record: the last style. The observer keeps its connection and its clean record.
#[tokio::test]
async fn a_flood_of_walk_styles_leaves_the_observer_connected() {
    let mut w = wire().await;
    let (walker, ids) = w.h.subject(crate::remote::VIEWER + glam::Vec3::X * 300.0);
    w.h.update();
    let (channel, mark) = (w.h.channel_of(ids.pawn), w.mark());
    let flood = alternating(600)
        .into_iter()
        .map(|style| ro_game::effect::Effect::ChangeWalkStyle {
            player: walker,
            style,
        })
        .collect();
    w.apply(flood);
    let viewer = w.h.viewer;
    assert!(
        w.h.instance.udp_session(viewer).is_some(),
        "the observer stays connected"
    );
    assert_eq!(styles(&w, mark, channel), [LocamatifEnum::Walk2]);
    assert_eq!(w.violations("malformed_packet"), 0.0, "of the observer");
    assert_eq!(w.violations("flood_rate"), 1.0, "of the walker, once");
    // Nothing is left over for later.
    w.h.clock.advance(SECOND);
    w.h.ack();
    assert_eq!(styles(&w, mark, channel).len(), 1);
}

/// The same flood from a client, in one datagram: one answer, and the connection stays.
#[tokio::test]
async fn a_client_that_floods_walk_styles_gets_one_answer() {
    let mut w = wire().await;
    let (channel, mark) = (w.h.pawn_channel(), w.mark());
    let calls: Vec<_> = alternating(200)
        .into_iter()
        .map(|style| {
            let request = pawn::ServerChangeLocamatifParams {
                type_value: Some(style),
            };
            call(&request, &udp::MODULAR_PLAYER_CHARACTER_C)
        })
        .collect();
    let bunches: Vec<_> = calls
        .chunks(150)
        .map(|part| w.h.client.actor_calls(channel, true, part))
        .collect();
    w.h.send(&bunches);
    assert_eq!(styles(&w, mark, channel), [LocamatifEnum::Walk2]);
    assert_eq!(w.violations("flood_rate"), 1.0);
    assert_eq!(w.violations("malformed_packet"), 0.0);
}

/// A second style inside the second waits; when it ends, the last one asked for is sent.
#[tokio::test]
async fn a_walk_style_within_the_second_is_sent_when_it_ends() {
    let mut w = wire().await;
    let (channel, mark) = (w.h.pawn_channel(), w.mark());
    for style in [
        LocamatifEnum::Walk1,
        LocamatifEnum::Walk2,
        LocamatifEnum::Default,
    ] {
        w.pawn_rpc(&pawn::ServerChangeLocamatifParams {
            type_value: Some(style),
        });
    }
    assert_eq!(styles(&w, mark, channel), [LocamatifEnum::Walk1]);
    w.h.clock.advance(SECOND - Duration::from_millis(1));
    w.h.ack();
    assert_eq!(styles(&w, mark, channel).len(), 1);
    w.h.clock.advance(Duration::from_millis(1));
    w.h.ack();
    assert_eq!(
        styles(&w, mark, channel),
        [LocamatifEnum::Walk1, LocamatifEnum::Default]
    );
    assert_eq!(w.violations("flood_rate"), 0.0);
}
