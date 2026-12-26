//! The player's own settings on the wire (Phase 4 Task 35): the auto-loot filter
//! (`Server_SetAutoLootingOptions`, `Client_SetAutoLootingOptionsResult`). The walk style
//! (`ServerChangeLocamatif`), a call client 17.0.0 no longer has, is tested in `calls_of_2026_12_04`.

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::structs::AutoLootSettings;
use ro_protocol::udp;

use crate::harness::{Wire, wire};
use crate::ue_client::{self, call, decode};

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
