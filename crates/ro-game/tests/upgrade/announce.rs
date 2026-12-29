//! The announcement of a high upgrade (K301 (2), K309 (5); Phase 8 Task 27): a success to +9 or higher
//! hands one top banner for every clan socket to the side services after its commit, and nothing else
//! does: a success below +9, a failure, a refused commit, or the switch off (`[items]
//! announce_rare_drops`).

use ro_content::upgrade::{CostRow, RateRow, UpgradeRows};
use ro_content::{Content, Item, ItemDef, ItemGear, UpgradeRate};
use ro_game::gm::{GmNotice, GmNoticeScope, UPGRADE_TARGET};
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_protocol::enums::EShoutItemInfoType;
use ro_util::{Gold, ItemId, ItemSerial};
use tokio::sync::mpsc;

use super::fixture::*;

/// The next grades of the bracers of the tests (the numbers follow `BRACERS_7`).
const BRACERS_8: ItemId = ItemId(201_004_008);
const BRACERS_9: ItemId = ItemId(201_004_009);
const BRACERS_9_NAME: &str = "Warrior Leather Bracers (+9)";
/// The chance of +8 to +9 in the test rows: the roll 0 succeeds, the roll 10,000 fails.
const CHANCE_8: i32 = 5_000;
const FEE_8: i64 = 20_000;

fn bracers(id: ItemId, name: &str) -> ItemDef {
    let mut def = ItemDef::from_item(Item {
        item_id: id,
        extension_number: 0,
        name: name.to_owned(),
        kind: 210,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 20,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: BRACERS_DURATION,
        countable: 0,
    });
    def.gear = ItemGear {
        quality: 1,
        ..ItemGear::default()
    };
    def
}

/// The tests' content with the +8 and +9 bracers and the common scroll's row from +8.
fn to_nine() -> Content {
    content_with(|builder| {
        builder
            .item_def(bracers(BRACERS_8, "Warrior Leather Bracers (+8)"))
            .item_def(bracers(BRACERS_9, BRACERS_9_NAME))
            .upgrades(UpgradeRows {
                rates: vec![RateRow {
                    group: 1,
                    class: 1,
                    grade: 8,
                    sub_grade: 0,
                    scroll: COMMON_SCROLL,
                    rate: UpgradeRate {
                        base: CHANCE_8,
                        booster: 1_000,
                    },
                }],
                costs: vec![CostRow {
                    scroll: COMMON_SCROLL,
                    class: 1,
                    grade: 8,
                    sub_grade: None,
                    gold: Gold(FEE_8),
                }],
                ..UpgradeRows::default()
            })
    })
}

/// The +8 bracers in slot 0 and a common scroll in slot 1.
fn bracers_8() -> [(u16, ItemInstance); 2] {
    [
        (
            0,
            ItemInstance::plain(ItemSerial(1), BRACERS_8, 1, BRACERS_DURATION),
        ),
        (1, held(2, COMMON_SCROLL, 1)),
    ]
}

/// The banners handed to the side services, with the switch `on`.
fn listen(s: &mut Smith, on: bool) -> mpsc::Receiver<GmNotice> {
    let (tx, rx) = mpsc::channel(8);
    s.h.instance.set_gm_notices(tx);
    s.h.instance.set_rare_drop_announcements(on);
    rx
}

/// The item number in slot 0, if any.
fn slot_0(s: &Smith) -> Option<i32> {
    s.state().iter().find(|row| row.0 == 0).map(|row| row.2)
}

#[tokio::test]
async fn a_success_to_nine_is_announced_to_everyone_after_its_commit() {
    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, true);
    s.set_items(&bracers_8());
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.h.ack();
    assert!(banners.try_recv().is_err(), "nothing before the commit");
    s.answer(job, Ok(()));
    assert_eq!(slot_0(&s), Some(BRACERS_9.0), "vacuum guard: the +9");
    assert_eq!(s.player().gold.0, GOLD - FEE_8);
    let character = s.player().name.clone();
    assert!(!character.is_empty(), "vacuum guard: the player has a name");
    let mut notice = banners.try_recv().unwrap();
    // K384 (6), RE K384.1: the blacksmith's card of a success carries the result.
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
            BRACERS_9,
            EShoutItemInfoType::ItemUpgradeSuccess,
            UPGRADE_TARGET
        )
    );
    assert!(shout.zone_number.0 >= shout.zone.0, "the channel's number");
    assert_eq!(
        notice,
        GmNotice {
            to: GmNoticeScope::Everyone,
            text: format!(
                "{character} bir eşyayı +9 seviyesine yükseltti: {BRACERS_9_NAME} / {character} \
                 upgraded an item to +9: {BRACERS_9_NAME}"
            ),
            top: true,
            shout: None,
        }
    );
    assert!(banners.try_recv().is_err(), "one banner");
}

#[tokio::test]
async fn a_success_below_nine_is_not_announced() {
    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, true);
    s.set_items(&[(0, held(1, BRACERS_6, 1)), (1, held(2, COMMON_SCROLL, 1))]);
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.answer(job, Ok(()));
    assert_eq!(slot_0(&s), Some(BRACERS_7.0), "vacuum guard: the +7");
    assert!(banners.try_recv().is_err());
}

#[tokio::test]
async fn a_failure_at_eight_is_not_announced() {
    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, true);
    s.set_items(&bracers_8());
    let job = s.attempt(&anvil(1, 0, &[1]), 10_000);
    s.answer(job, Ok(()));
    assert_eq!(slot_0(&s), None, "vacuum guard: the failure destroyed it");
    assert_eq!(s.player().gold.0, GOLD - FEE_8);
    assert!(banners.try_recv().is_err());
}

#[tokio::test]
async fn a_refused_commit_is_not_announced() {
    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, true);
    s.set_items(&bracers_8());
    let before = s.state();
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.answer(job, Err(ItemTxnFailure::Conflict));
    assert_eq!(
        (s.state(), s.player().gold.0),
        (before, GOLD),
        "vacuum guard: the refusal was applied, nothing changed"
    );
    assert!(banners.try_recv().is_err());
}

#[tokio::test]
async fn nothing_is_announced_with_the_switch_off() {
    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, false);
    s.set_items(&bracers_8());
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.answer(job, Ok(()));
    assert_eq!(slot_0(&s), Some(BRACERS_9.0), "vacuum guard: the +9");
    assert!(banners.try_recv().is_err());
}

/// K210 (5): when the official server sends the social component's item line is not known, so it stays
/// unsent until a capture shows a call. A success to +9, announced with its top banner, then three
/// seconds of ticks: no `Client_GetItemInfoShoutMsg`, and no other record of the table
/// (`common/never_sent.rs`).
// covers: rpc:SocialSystemComponent_C.Client_GetItemInfoShoutMsg
#[tokio::test]
async fn a_success_to_nine_sends_no_item_line() {
    // The group this test proves, read from the generated table (vacuum guard: the K210 row).
    let line = crate::unsent::rows("K210", "rpc:");
    assert_eq!(
        line,
        ["rpc:SocialSystemComponent_C.Client_GetItemInfoShoutMsg"]
    );

    let mut s = smith_with(to_nine()).await;
    let mut banners = listen(&mut s, true);
    s.set_items(&bracers_8());
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.h.ack();
    s.answer(job, Ok(()));
    let tick = std::time::Duration::from_millis(1000 / u64::from(crate::zone_join::TICK_HZ));
    for _ in 0..90 {
        s.h.clock.advance(tick);
        s.h.ack();
    }
    let tcp = s.h.tcp.drain().await;

    let seen = crate::unsent::Seen::read(&s.h, &tcp);
    // Vacuum guards: the +9 with its banner, the anvil's answer on the pawn.
    assert_eq!(slot_0(&s), Some(BRACERS_9.0));
    assert!(banners.try_recv().is_ok(), "the banner of the +9");
    assert!(
        seen.has("rpc:ModularPlayerCharacter_C.Client_UpgradeResultCallback"),
        "{:?}",
        seen.records
    );
    let checked = seen.assert_none_never_sent();
    assert!(checked >= line.len(), "{checked}");
}
