//! The announcement of a rare drop (K301 (2), K308 (5); Phase 8 Task 27, G-P4-62): the pick-up of a
//! unique item hands one top banner for every clan socket to the side services after its commit, and
//! nothing else does: a plain item, a refused pick-up, or the switch off (`[items]
//! announce_rare_drops`).

use ro_content::test_support::ContentBuilder;
use ro_content::{DropRate, DropReward, DropSlotDef, Item, ItemBase, ItemDef, RuneLayout};
use ro_game::gm::{DROP_TARGET, GmNotice, GmNoticeScope};
use ro_game::item::{Container, ItemTxnFailure};
use ro_game::loot::container::EntryState;
use ro_protocol::enums::EShoutItemInfoType;
use ro_util::ItemId;
use tokio::sync::mpsc;

use super::flow::{entries, kill, open, take};
use super::{SWORD, content, harness, next_job};
use crate::remote::Harness;

/// A unique item of build 2026-12-17 (`ITEMEXT_23`: "Dark Mamba (+1)", `ItemClass` 33).
const UNIQUE: ItemId = ItemId(119_101_201);
/// Its name.
const UNIQUE_NAME: &str = "Dark Mamba (+1)";
/// `EItemClassQuality::UniqueArmorWeapon`.
const UNIQUE_QUALITY: i32 = 33;

fn unique_item() -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: UNIQUE,
        extension_number: 0,
        name: UNIQUE_NAME.to_owned(),
        kind: 11,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 1,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 9000,
        countable: 0,
    });
    def.gear.quality = UNIQUE_QUALITY;
    def
}

/// The flow's content with `item` always dropped beside the potion, and the unique item known.
fn dropping(item: ItemId) -> ContentBuilder {
    content(move |b| {
        b.item_base(ItemBase {
            item_base_id: ItemId(UNIQUE.0 / 1000 * 1000),
            extension_number: 0,
        })
        .item_def(unique_item())
        .drop_slot(
            super::MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(item),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        )
    })
}

/// The banners handed to the side services, with the switch `on`.
fn listen(h: &mut Harness, on: bool) -> mpsc::Receiver<GmNotice> {
    let (tx, rx) = mpsc::channel(8);
    h.instance.set_gm_notices(tx);
    h.instance.set_rare_drop_announcements(on);
    rx
}

/// Kills the monster, opens the box and asks for the entry of `item` (one claim, its Exchange queued).
fn pick_up(h: &mut Harness, npc: ro_game::npc::NpcKey, item: ItemId) {
    kill(h, npc);
    let slot = entries(h, h.viewer)
        .iter()
        .position(|(listed, _, _)| *listed == item)
        .expect("the item is in the box");
    open(h);
    take(h, i32::try_from(slot).unwrap());
}

/// The pieces of `item` the viewer holds.
fn held(h: &Harness, item: ItemId) -> usize {
    h.instance
        .player(h.viewer)
        .unwrap()
        .player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, i)| i.item == item)
        .count()
}

fn name(h: &Harness) -> String {
    h.instance.player(h.viewer).unwrap().player.name.clone()
}

#[tokio::test]
async fn a_unique_pick_up_is_announced_to_everyone_after_its_commit() {
    let (mut h, npc, mut jobs) = harness(dropping(UNIQUE)).await;
    let mut banners = listen(&mut h, true);
    pick_up(&mut h, npc, UNIQUE);
    // Nothing before the commit: the item is not the player's yet.
    assert!(banners.try_recv().is_err());
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(held(&h, UNIQUE), 1);
    let character = name(&h);
    assert!(!character.is_empty(), "vacuum guard: the viewer has a name");
    let mut notice = banners.try_recv().unwrap();
    // K384 (6): the card of a box's drop (its kind and target text guessed, RE K384.1).
    let shout = notice.shout.take().expect("the shout-iteminfo card");
    assert_eq!(
        (
            shout.player_name.as_str(),
            shout.item,
            shout.kind,
            shout.target_name.as_str()
        ),
        (
            character.as_str(),
            UNIQUE,
            EShoutItemInfoType::ItemDropGood,
            DROP_TARGET
        )
    );
    assert_eq!(
        notice,
        GmNotice {
            to: GmNoticeScope::Everyone,
            text: format!(
                "{character} nadir bir eşya buldu: {UNIQUE_NAME} / {character} found a rare \
                 item: {UNIQUE_NAME}"
            ),
            top: true,
            shout: None,
        }
    );
    assert!(banners.try_recv().is_err(), "one banner");
}

#[tokio::test]
async fn a_plain_pick_up_is_not_announced() {
    let (mut h, npc, mut jobs) = harness(dropping(SWORD)).await;
    let mut banners = listen(&mut h, true);
    pick_up(&mut h, npc, SWORD);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(held(&h, SWORD), 1, "vacuum guard: the sword was picked up");
    assert!(banners.try_recv().is_err());
}

#[tokio::test]
async fn a_refused_pick_up_is_not_announced() {
    let (mut h, npc, mut jobs) = harness(dropping(UNIQUE)).await;
    let mut banners = listen(&mut h, true);
    pick_up(&mut h, npc, UNIQUE);
    next_job(&mut jobs)
        .done
        .send(Err(ItemTxnFailure::Conflict))
        .unwrap();
    h.tick();
    assert_eq!(held(&h, UNIQUE), 0);
    // Vacuum guard: the refusal was applied, the entry is offered again.
    assert!(
        entries(&h, h.viewer)
            .iter()
            .any(|(item, _, state)| *item == UNIQUE && *state == EntryState::Available)
    );
    assert!(banners.try_recv().is_err());
}

#[tokio::test]
async fn nothing_is_announced_with_the_switch_off() {
    let (mut h, npc, mut jobs) = harness(dropping(UNIQUE)).await;
    let mut banners = listen(&mut h, false);
    pick_up(&mut h, npc, UNIQUE);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(
        held(&h, UNIQUE),
        1,
        "vacuum guard: the unique item was picked up"
    );
    assert!(banners.try_recv().is_err());
}
