//! The player's own settings on the wire (Phase 4 Task 35): the walk style (`ServerChangeLocamatif`,
//! `MultiChangeLocamatif`) and the auto-loot filter (`Server_SetAutoLootingOptions`,
//! `Client_SetAutoLootingOptionsResult`).

use std::time::Duration;

use ro_protocol::enums::LocamatifEnum;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::AutoLootSettings;
use ro_protocol::udp;

use crate::harness::{Wire, wire};
use crate::ue_client::{self, call, decode};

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

/// The client sends `filter` on its controller (one tick); the filters the server answers.
fn set_filter(w: &mut Wire, filter: AutoLootSettings) -> Vec<AutoLootSettings> {
    let (channel, mark) = (w.h.pc_channel(), w.mark());
    let request = pc::ServerSetAutoLootingOptionsParams {
        loot_settings: Some(filter),
    };
    let bunch = w.h.client.actor_calls(
        channel,
        true,
        &[call(&request, &udp::MMO_PLAYER_CONTROLLER_C)],
    );
    w.h.send(&[bunch]);
    w.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, params)
                if name == pc::ClientSetAutoLootingOptionsResultParams::NAME =>
            {
                decode::<pc::ClientSetAutoLootingOptionsResultParams>(&params).loot_settings
            }
            _ => None,
        })
        .collect()
}

fn filter(kinds: &[i32], classes: &[i32], countable: bool, price: i32) -> AutoLootSettings {
    AutoLootSettings {
        item_kind_list: kinds.to_vec(),
        item_class_list: classes.to_vec(),
        is_counteable_loot: countable,
        min_sell_price: price,
    }
}

/// The client takes its filter from the answer, so every accepted filter comes back as it is.
// covers: rpc:MMOPlayerController_C.Server_SetAutoLootingOptions
// covers: rpc:MMOPlayerController_C.Client_SetAutoLootingOptionsResult
#[tokio::test]
async fn an_auto_loot_filter_is_kept_and_answered() {
    let mut w = wire().await;
    for wanted in [
        filter(&[1, 13], &[42], false, 25_000),
        filter(&[], &[], true, 0),
    ] {
        assert_eq!(set_filter(&mut w, wanted.clone()), [wanted]);
    }
    assert_eq!(w.violations("malformed_packet"), 0.0);
}

/// Values the options window cannot send: a violation, no answer.
#[tokio::test]
async fn an_auto_loot_filter_the_window_cannot_send_is_refused() {
    let mut w = wire().await;
    let bad = [
        filter(&[0], &[], true, 0),
        filter(&[14], &[], true, 0),
        filter(&[1, 1], &[], true, 0),
        filter(&[], &[0], true, 0),
        filter(&[], &[5], true, 0),
        filter(&[], &[3, 3], true, 0),
        filter(&[], &[], true, -1),
    ];
    let count = bad.len();
    for wanted in bad {
        assert!(set_filter(&mut w, wanted.clone()).is_empty(), "{wanted:?}");
    }
    #[expect(clippy::cast_precision_loss, reason = "a handful of cases")]
    let expected = count as f64;
    assert_eq!(w.violations("malformed_packet"), expected);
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

/// A filter the player set is in every later save; a player that set none saves none.
#[tokio::test]
async fn only_a_filter_the_player_set_is_saved() {
    let mut w = wire().await;
    assert_eq!(w.player().snapshot().auto_loot, None);
    set_filter(&mut w, filter(&[2], &[3], false, 9));
    let saved = w.player().snapshot().auto_loot.unwrap();
    assert_eq!(
        saved,
        ro_db::CharacterAutoLoot {
            item_groups: vec![2],
            item_classes: vec![3],
            takes_countable: false,
            minimum_sell_price: 9,
        }
    );
    // The next entry reads the row.
    let mut entry = crate::common::entry(1, ro_game::unit::ActorId::new(9_001).unwrap());
    entry.auto_loot = Some(saved);
    let again = ro_game::player::Player::from_row(
        &crate::common::warrior_row(),
        entry,
        &crate::common::content(),
    )
    .unwrap();
    assert_eq!(
        again.auto_loot.filter().result().loot_settings,
        Some(filter(&[2], &[3], false, 9))
    );
    assert_eq!(again.snapshot().auto_loot, None, "unchanged in this entry");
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
