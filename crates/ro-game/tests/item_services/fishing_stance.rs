//! Fishing as a player does it, through the client's requests only (Phase 4 Task 20): the rod is equipped by
//! c2s 0x29, and whatever takes the player out of the stance ends the fishing: a stand-up, `HizliKalk`, a
//! cast, a swing, a mount, a teleport.

use ro_game::animal::AnimalEntry;
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef, TxnNotice};
use ro_game::movement::Placement;
use ro_game::player::SkillShortcut;
use ro_game::player::stats::usable_refusal;
use ro_game::teleport::{TeleportKind, teleport_within_zone};
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{
    EquipmentType, ItemFlag, MagicOpcodeBluePrint, MagicSendType, MmoFishingState, PlayerResHpType,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{SendEquipItem, SitDownRequest, SkillCast, StandUpRequest};
use ro_util::{Clock, ItemId, ItemSerial};

use crate::character::FREE_SPRINT;
use crate::fishing::{
    BAIT, CATCH, HERRING, ROD, ROD_DURATION, SHIELD, ask, at_the_shore, bait, hand, messages,
    posture, wait, watched,
};
use crate::{Services, held, inv, rows};

const STANDING: PlayerResHpType = PlayerResHpType::PlayerUserStanding;
const FISHING: PlayerResHpType = PlayerResHpType::PlayerUserIsFish;
const MOUNT: ItemId = ItemId(810_000_001);

fn rod() -> ItemInstance {
    ItemInstance {
        duration: ROD_DURATION,
        ..held(1, ROD, 1)
    }
}

fn equip(s: &mut Services, index: i32, slot: EquipmentType) {
    s.h.send_tcp(TcpMessage::SendEquipItem(SendEquipItem {
        inv_index: index,
        equip_type: slot,
    }));
}

/// At the shore, fishing.
async fn fishing() -> Services {
    let mut s = at_the_shore().await;
    s.social_rpc(&ask(CATCH));
    assert_eq!(posture(&s), FISHING, "vacuum guard");
    s
}

/// The rod goes from the bag into the hand by the client's request, and a fish is caught with it.
#[tokio::test]
async fn a_rod_equipped_by_the_client_catches_a_fish() {
    for slot in [EquipmentType::WeaponRight, EquipmentType::None] {
        let mut s = at_the_shore().await;
        s.set_items(&[(inv(0), bait(3)), (inv(1), rod())]);
        let mark = s.mark();
        s.social_rpc(&ask(CATCH));
        assert_eq!(messages(&s, mark), ["Equipment Error"], "still in the bag");
        equip(&mut s, 1, slot);
        assert_eq!(s.item(hand()).map(|held| held.item), Some(ROD));
        s.answer(Ok(()));
        s.social_rpc(&ask(CATCH));
        assert_eq!(messages(&s, mark)[1..], ["Start Fishing Mode"]);
        wait(&mut s, 11);
        wait(&mut s, 6);
        assert_eq!(
            watched(&s, mark),
            [MmoFishingState::FishWatch, MmoFishingState::FishPull]
        );
        s.next_item_job().done.send(Ok(())).unwrap();
        s.h.tick();
        let caught = s.items().iter().any(|(_, held)| held.item == HERRING);
        assert!(caught, "{slot:?}");
    }
}

/// What takes an angler out of its stance.
type End = fn(&mut Services);

#[tokio::test]
async fn whatever_stands_an_angler_up_ends_the_fishing() {
    let ends: [(&str, End); 6] = [
        ("stand up", |s| {
            s.h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
        }),
        ("HizliKalk", |s| s.pawn_rpc(&pawn::HizliKalkParams {})),
        ("cast", |s| {
            let magic = FREE_SPRINT;
            put_on_bar(s, magic.0);
            s.h.send_tcp(cast(magic.0));
            let buffs = &s.player().unit.buffs;
            assert!(
                buffs.iter().any(|b| b.magic == magic),
                "vacuum guard: it landed"
            );
        }),
        ("swing", swing),
        ("mount", |s| {
            ride(s);
            assert_eq!(s.player().activity.mount_item, MOUNT.0, "vacuum guard");
        }),
        ("teleport", |s| {
            let unit = UnitRef::Player(s.h.viewer);
            let to = Placement::at(s.h.viewer_at());
            let at = s.h.clock.now();
            let mut effects = teleport_within_zone(unit, to, TeleportKind::Town, at);
            s.h.instance.apply(&mut effects);
        }),
    ];
    for (what, end) in ends {
        let mut s = fishing().await;
        let mark = s.mark();
        end(&mut s);
        assert_eq!(posture(&s), STANDING, "{what}");
        wait(&mut s, 11);
        wait(&mut s, 6);
        assert_eq!(watched(&s, mark), [], "{what}: no fish bites");
        assert_eq!(s.item(inv(0)).unwrap().amount, 3, "{what}: no bait is used");
        // The slot is free again.
        s.player_mut().activity.mount_item = 0;
        s.social_rpc(&ask(CATCH));
        assert_eq!(posture(&s), FISHING, "{what}");
    }
}

/// A cast that is refused leaves the angler fishing: here another class's skill, on the bar.
#[tokio::test]
async fn a_refused_cast_keeps_the_angler_fishing() {
    let mut s = fishing().await;
    let [other_class, _] = crate::character::COUNTERPARTS;
    put_on_bar(&mut s, other_class.0);
    s.h.send_tcp(cast(other_class.0));
    let buffs = &s.player().unit.buffs;
    assert!(buffs.iter().all(|b| b.magic != other_class), "refused");
    assert_eq!(posture(&s), FISHING);
}

/// Bait whose time is over pays no bite, a fresh stack beside it does.
#[tokio::test]
async fn ended_bait_pays_no_bite() {
    for has_fresh in [true, false] {
        let mut s = fishing().await;
        let mark = s.mark();
        let ended = ItemInstance {
            expires_at: Some(s.now() + jiff::SignedDuration::from_secs(5)),
            ..bait(3)
        };
        let mut items = vec![(hand(), rod()), (inv(0), ended)];
        if has_fresh {
            items.push((inv(1), held(3, BAIT, 2)));
        }
        s.set_items(&items);
        // One tick: the sweep's removal of the ended stack starts first and holds it until its commit; the
        // bite does not wait for a stack that ended.
        wait(&mut s, 11);
        let bites = [MmoFishingState::FishWatch];
        assert_eq!(watched(&s, mark), bites[..usize::from(has_fresh)]);
        if has_fresh {
            assert_eq!(s.item(inv(1)).unwrap().amount, 1, "the fresh one pays");
        } else {
            assert_eq!(messages(&s, mark), ["Bait Not found"]);
        }
    }
}

/// `magic` alone on the skill bar.
fn put_on_bar(s: &mut Services, magic: i32) {
    s.player_mut().skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: magic,
    }];
}

/// An instant cast on oneself.
fn cast(skill: i32) -> TcpMessage {
    TcpMessage::SkillCast(SkillCast {
        phase: MagicOpcodeBluePrint::MagicCasting,
        cast_mode: MagicSendType::TargetLocation,
        skill_id: u32::try_from(skill).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(0.0),
        target_pos_y: Some(0.0),
        target_pos_z: Some(0.0),
    })
}

/// One accepted basic swing.
fn swing(s: &mut Services) {
    let me = s.h.viewer;
    let at = s.h.clock.now();
    s.h.instance.apply(&mut vec![Effect::BasicSwing {
        attacker: me,
        target: None,
        at,
        interval: std::time::Duration::from_secs(1),
        hit: None,
    }]);
}

fn ride(s: &mut Services) {
    s.player_mut().animals.entries.push(AnimalEntry {
        serial: ItemSerial(77),
        item: MOUNT,
        expires_at: None,
        flag: ItemFlag::ItemFlagNone,
    });
    let player = s.h.viewer;
    let mount = Some(MOUNT);
    s.h.instance
        .apply(&mut vec![Effect::SetMount { player, mount }]);
}

/// M-4: the client closes its sit path while mounted; a request that comes anyway is refused.
#[tokio::test]
async fn a_rider_cannot_sit() {
    let mut s = at_the_shore().await;
    ride(&mut s);
    s.h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    assert_eq!(posture(&s), STANDING);
    assert_eq!(s.violations("unexpected_message"), 1.0);
    let player = s.h.viewer;
    let mut off = vec![Effect::SetMount {
        player,
        mount: None,
    }];
    s.h.instance.apply(&mut off);
    s.h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserSitdown);
}

/// M-5: a shield counts for nothing while its wearer fishes, and counts again from the moment the fishing
/// ends.
#[tokio::test]
async fn a_shield_counts_again_after_the_fishing() {
    let mut s = at_the_shore().await;
    let left = SlotRef::new(Container::Equipment, 8).unwrap();
    s.set_items(&[
        (hand(), rod()),
        (left, held(5, SHIELD, 1)),
        (inv(0), bait(3)),
    ]);
    let content = crate::content(None, 0);
    s.player_mut().refresh_stats(&content, 0).unwrap();
    let defence = |s: &Services| s.player().derived.total_ac;
    let shielded = defence(&s);
    s.social_rpc(&ask(CATCH));
    let def = content.items.get(SHIELD).unwrap();
    assert!(
        usable_refusal(&s.player().wearer(), def).is_some(),
        "vacuum guard"
    );
    let bare = defence(&s);
    assert!(bare < shielded, "{bare} < {shielded}");
    s.h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    assert_eq!(defence(&s), shielded);
}

/// A double catch wears the rod twice; a rod that breaks at the first fish gives only that one.
#[tokio::test]
async fn each_fish_of_a_double_catch_wears_the_rod() {
    // One catch wears 6 or 7.
    for (duration, fish, left, ends) in [(500, 2, 486..=488, false), (5, 1, 0..=0, true)] {
        let mut s = fishing().await;
        let mark = s.mark();
        let worn = ItemInstance { duration, ..rod() };
        s.set_items(&[(hand(), worn), (inv(0), bait(3))]);
        wait(&mut s, 11);
        s.player_mut().derived.gear.set.gathering_double_drop_rate = 10_000;
        wait(&mut s, 6);
        let duration = s.item(hand()).unwrap().duration;
        assert!(left.contains(&duration), "{duration}");
        let given = rows(&s.next_item_job().record).0;
        assert_eq!(given[0].1, fish);
        s.no_item_job();
        assert_eq!(posture(&s), if ends { STANDING } else { FISHING });
        let told = messages(&s, mark);
        assert_eq!(
            told.contains(&"Your weapon is not allowed!".to_owned()),
            ends
        );
    }
}

/// The second fish of a double catch without its free weight ends the fishing; the first is given.
#[tokio::test]
async fn a_double_catch_with_room_for_one_gives_one_and_ends() {
    let mut s = fishing().await;
    let mark = s.mark();
    wait(&mut s, 11);
    // The wear of the first fish counts the weights again, so the bag is truly full: 5 are free, a fish
    // needs 5 and weighs 1.
    let content = crate::content(None, 0);
    s.player_mut().refresh_stats(&content, 0).unwrap();
    let maximum = s.player().weight.maximum;
    let ballast = held(
        9,
        crate::POTION,
        u32::try_from(maximum - 5 - 1 - 2).unwrap(),
    );
    s.set_items(&[(hand(), rod()), (inv(0), bait(2)), (inv(5), ballast)]);
    let player = s.player_mut();
    assert_eq!(player.weight.carried, maximum - 5, "vacuum guard");
    player.weight.maximum = maximum;
    player.derived.gear.set.gathering_double_drop_rate = 10_000;
    wait(&mut s, 6);
    let given = rows(&s.next_item_job().record).0;
    assert_eq!((given[0].0, given[0].1), (HERRING.0, 1));
    assert_eq!(
        messages(&s, mark),
        ["Your Inventory is full or you have exceeded weight."]
    );
    assert_eq!(posture(&s), STANDING);
}

/// While an Exchange holds the only bait the bite waits; it comes once the bait is free.
#[tokio::test]
async fn a_bite_waits_for_a_locked_bait() {
    let mut s = fishing().await;
    let mark = s.mark();
    // An Exchange that takes one bait and waits for its commit.
    let give = ro_game::item::Give {
        at: inv(0),
        count: 1,
    };
    let exchange = ro_game::item::Exchange {
        receive: Vec::new(),
        give: vec![give],
        gold_delta: 0,
        reason: ro_game::item::EconomyReason::ItemRemoval(
            ro_protocol::enums::EItemDeleteOperationType::DeleteOperationNpcSelling,
        ),
        counterpart: ro_game::item::Counterpart::None,
    };
    let id = s.h.viewer;
    let content = crate::content(None, 0);
    let player = s.player();
    let txn = ro_game::item::plan(
        &player.inventory,
        player.gold,
        &content.items,
        &s.h.instance.txn_limits(id).unwrap(),
        ro_game::item::TxnRequest {
            id: ro_game::item::TxnId::DRAFT,
            character: player.character,
            action: ro_game::item::TxnAction::Exchange(exchange),
        },
    )
    .unwrap();
    s.h.instance.apply(&mut vec![Effect::ItemTxnNoticed {
        player: id,
        txn,
        notice: TxnNotice::Changed,
    }]);
    s.h.tick();
    assert!(s.player().inventory.is_locked(inv(0)), "vacuum guard");
    wait(&mut s, 11);
    assert_eq!(watched(&s, mark), []);
    assert_eq!(posture(&s), FISHING, "it goes on waiting");
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!(watched(&s, mark), [MmoFishingState::FishWatch]);
    let left = s.item(inv(0)).unwrap();
    assert_eq!((left.item, left.amount), (BAIT, 1));
    assert_eq!(messages(&s, mark), [""; 0]);
}
