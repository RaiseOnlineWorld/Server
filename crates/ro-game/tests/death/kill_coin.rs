//! The Kill Coin of the lucky draw (PN 10.0.6, 17 May 2025; `ro_game::event::kill_coin`): a rewarded kill of the
//! other nation in the coin's zone gives the killer one coin in an item transaction, only while a lucky draw runs.
//! The test zone is Dorion, set as the coin's zone.

use std::sync::Arc;

use glam::Vec3;
use ro_content::event::definition::EventModuleKind;
use ro_content::test_support::ContentBuilder;
use ro_content::{EventSettingKey, Item, ItemBase, Nation};
use ro_db::{EventRunId, ItemOpRecord};
use ro_game::event::message::{EventInput, StatusLine};
use ro_game::instance::InstanceInput;
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef};
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::persist::PersistJob;
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_util::{CharacterId, EventId, ItemId, ItemSerial};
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

/// An item that fills the bag: one to a slot, weighing nothing.
const FILLER: i32 = 110_000_001;

/// The content of the coin: the coin, its ext table, the coin's zone Dorion, and the filler.
fn coin_content() -> ContentBuilder {
    let coin = Item {
        countable: 1,
        extension_number: KILL_COIN_EXT,
        ..plain_item(KILL_COIN)
    };
    content(1500)
        .item(coin)
        .item_base(ItemBase {
            item_base_id: ItemId(KILL_COIN / 1000 * 1000),
            extension_number: KILL_COIN_EXT,
        })
        .item(plain_item(FILLER))
        .event_setting(EventSettingKey::EventKillCoinZone, i64::from(DORION))
}

/// The Kill Coins the queued item transactions create, by the character that takes them.
fn coins_by_taker(jobs: &mut mpsc::Receiver<PersistJob>) -> Vec<(CharacterId, i32)> {
    std::iter::from_fn(|| jobs.try_recv().ok())
        .filter_map(|job| match job {
            PersistJob::ItemTxn(job) => Some(job.record),
            _ => None,
        })
        .flat_map(|record| {
            let taker = record.character;
            record.ops.into_iter().filter_map(move |op| match op {
                ItemOpRecord::Create { item, .. } if item.item_id == KILL_COIN => {
                    Some((taker, item.amount))
                }
                _ => None,
            })
        })
        .collect()
}

/// `party` (the viewer first, its leader) forms a party the instance knows.
fn form_party(h: &mut Harness, party: &[PlayerId]) {
    let members: Vec<PartyMember> = party
        .iter()
        .map(|id| PartyMember::of(&h.instance.player(*id).unwrap().player).unwrap())
        .collect();
    let who = members.last().unwrap().character;
    let view = PartyView {
        id: PartyId(77),
        leader: members[0].character,
        members,
        version: 1,
    };
    h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who,
        },
    )));
    let viewer = h.instance.player(h.viewer).unwrap().player.character;
    assert_eq!(
        h.instance.party_members_here(viewer),
        party,
        "vacuum guard: the party is here"
    );
}

fn character(h: &Harness, id: PlayerId) -> CharacterId {
    h.instance.player(id).unwrap().player.character
}

/// Review lens-tests-2 (the party share is `guessed`, PN 10.0.6 "close to the party members"): the killer takes its
/// coin from wherever it shot; a living member within 50 m of the victim takes one too; a member near the killer but
/// far from the victim, and a dead member near the victim, take none.
#[tokio::test]
async fn the_killers_living_party_near_the_victim_takes_a_coin_each() {
    let (mut h, _npc, mut jobs) = harness(coin_content()).await;
    // The victim 200 m from the killer: the distance is measured from the victim, not the killer.
    let at = VIEWER + Vec3::X * 20_000.0;
    let victim = other_player(&mut h, at, Nation::Elmorad);
    let near = other_player(&mut h, at + Vec3::Y * 1_000.0, Nation::Karus);
    let by_the_killer = other_player(&mut h, VIEWER + Vec3::Y * 500.0, Nation::Karus);
    let dead = other_player(&mut h, at + Vec3::Y * 500.0, Nation::Karus);
    let viewer_id = h.viewer;
    form_party(&mut h, &[viewer_id, near, by_the_killer, dead]);
    h.update();
    // The member dies before the draw runs, so its death gives the victim no coin.
    let hp = h.instance.player(dead).unwrap().player.unit.health;
    apply(
        &mut h,
        vec![hit(UnitRef::Player(victim), UnitRef::Player(dead), hp)],
    );
    assert!(matches!(
        h.instance.player(dead).unwrap().player.unit.life,
        Life::Dead { .. }
    ));
    h.input(a_draw_runs());
    h.update();
    let _ = coins_by_taker(&mut jobs);
    kill(&mut h, victim);
    h.ack();
    assert!(matches!(
        h.instance.player(victim).unwrap().player.unit.life,
        Life::Dead { .. }
    ));
    let coins = coins_by_taker(&mut jobs);
    assert_eq!(
        coins,
        [(character(&h, h.viewer), 1), (character(&h, near), 1)],
        "the killer and the member near the victim, once each"
    );
}

/// Review lens-tests-2: a bag without room misses the coin (`guessed`, as a check point gift of the mount race): no
/// item transaction is queued for the killer, while a member with room still takes its own.
#[tokio::test]
async fn a_full_bag_misses_the_coin() {
    let (mut h, _npc, mut jobs) = harness(coin_content()).await;
    let victim = other_player(&mut h, VIEWER + Vec3::X * 200.0, Nation::Elmorad);
    let near = other_player(&mut h, VIEWER + Vec3::Y * 200.0, Nation::Karus);
    let viewer_id = h.viewer;
    form_party(&mut h, &[viewer_id, near]);
    let mut full = Inventory::new();
    let slots = (0..).map_while(|index| SlotRef::new(Container::Inventory, index));
    for (serial, at) in (1_000..).zip(slots) {
        let filler = ItemInstance::plain(ItemSerial(serial), ItemId(FILLER), 1, 0);
        full.place(at, filler, false).unwrap();
    }
    h.instance.player_mut(h.viewer).unwrap().inventory = full;
    h.input(a_draw_runs());
    h.update();
    let _ = coins_by_taker(&mut jobs);
    kill(&mut h, victim);
    h.ack();
    assert!(matches!(
        h.instance.player(victim).unwrap().player.unit.life,
        Life::Dead { .. }
    ));
    let coins = coins_by_taker(&mut jobs);
    assert_eq!(
        coins,
        [(character(&h, near), 1)],
        "vacuum guard: the member with room takes its coin; the killer none"
    );
}
