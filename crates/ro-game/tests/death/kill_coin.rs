//! The Kill Coin of the lucky draw (PN 10.0.6, 17 May 2025; `ro_game::event::kill_coin`): a rewarded kill of the
//! other nation in the coin's zone gives the killer one coin in an item transaction, only while a lucky draw runs.
//! The test zone is Dorion, set as the coin's zone.

use std::sync::Arc;

use glam::Vec3;
use ro_content::event::definition::EventModuleKind;
use ro_content::{EventSettingKey, Item, ItemBase, Nation};
use ro_db::{EventRunId, ItemOpRecord};
use ro_game::event::message::{EventInput, StatusLine};
use ro_game::instance::InstanceInput;
use ro_game::persist::PersistJob;
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_util::{EventId, ItemId};
use tokio::sync::mpsc;

use super::{apply, content, harness, hit, other_player};
use crate::common::DORION;
use crate::item_rows::plain_item;
use crate::remote::{Harness, VIEWER};

/// The client's "Kill coin" (ITEMEXT_22).
const KILL_COIN: i32 = 508_210_007;
/// Its ext table (ITEMEXT_22): the client finds the item through its base (the number `/ 1000 * 1000`), which has to
/// name this table; the server creates only items the client can find.
const KILL_COIN_EXT: i32 = 22;

/// The running events with a lucky draw of no fixed end.
fn a_draw_runs() -> InstanceInput {
    InstanceInput::Event(EventInput::Status(Arc::new(vec![StatusLine {
        event: EventId(-7),
        name: "Lucky Draw".to_owned(),
        zone: None,
        ends: None,
        module: EventModuleKind::LuckyDraw,
        run: EventRunId(1),
        is_listed: true,
    }])))
}

/// The viewer kills `victim` with one hit of its whole HP.
fn kill(h: &mut Harness, victim: PlayerId) {
    let hp = h.instance.player(victim).unwrap().player.unit.health;
    apply(
        h,
        vec![hit(UnitRef::Player(h.viewer), UnitRef::Player(victim), hp)],
    );
}

/// The Kill Coins the queued item transactions create.
fn coins_queued(jobs: &mut mpsc::Receiver<PersistJob>) -> Vec<i32> {
    std::iter::from_fn(|| jobs.try_recv().ok())
        .filter_map(|job| match job {
            PersistJob::ItemTxn(job) => Some(job.record.ops),
            _ => None,
        })
        .flatten()
        .filter_map(|op| match op {
            ItemOpRecord::Create { item, .. } if item.item_id == KILL_COIN => Some(item.amount),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn an_enemy_kill_during_a_lucky_draw_gives_one_kill_coin() {
    let mut given = 0;
    for draw_runs in [true, false] {
        let coin = Item {
            countable: 1,
            extension_number: KILL_COIN_EXT,
            ..plain_item(KILL_COIN)
        };
        let builder = content(1500)
            .item(coin)
            .item_base(ItemBase {
                item_base_id: ItemId(KILL_COIN / 1000 * 1000),
                extension_number: KILL_COIN_EXT,
            })
            .event_setting(EventSettingKey::EventKillCoinZone, i64::from(DORION));
        let (mut h, _npc, mut jobs) = harness(builder).await;
        let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
        if draw_runs {
            h.input(a_draw_runs());
        }
        h.update();
        let _ = coins_queued(&mut jobs);
        kill(&mut h, victim);
        h.ack();
        let dead = &h.instance.player(victim).unwrap().player;
        assert!(matches!(dead.unit.life, Life::Dead { .. }), "{draw_runs}");
        // Vacuum guard: the kill was rewarded either way.
        assert_eq!(
            h.instance.player(h.viewer).unwrap().player.loyalty,
            50,
            "{draw_runs}"
        );
        let coins = coins_queued(&mut jobs);
        if draw_runs {
            assert_eq!(coins, [1], "one coin while the draw runs");
            given += 1;
        } else {
            assert_eq!(coins, Vec::<i32>::new(), "no draw, no coin");
        }
    }
    assert_eq!(given, 1, "vacuum guard");
}
