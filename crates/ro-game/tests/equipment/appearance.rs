//! The appearance requests (plan Phase 4 Task 31; `docs/phase-4/re-appearance.md` B10): the helmet,
//! costume helmet, armour and wings flags change the player's display state, which its 0x03 entry
//! carries, and come back as their mirror on the own pawn and on the pawn every observer holds; the
//! cape's bonus source is kept without a mirror; a value no client sends changes nothing.

use super::*;
use ro_protocol::enums::SkinUsedBonusType;
use ro_protocol::rpcs::modular_player_character_c as pawn;

use ro_game::appearance::AppearanceRpc;
use ro_game::player::Display;

/// The client calls the pawn RPC `rpc` on the viewer's pawn (one tick).
fn pawn_rpc<R: ro_protocol::rep::Rpc>(h: &mut Harness, rpc: &R) {
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[ue_client::call(
            rpc,
            &ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    h.send(&[bunch]);
}

/// The next mirror of a kind may go out.
fn next_mirror(w: &mut Wire) {
    w.h.clock.advance(ro_game::appearance::MIRROR_INTERVAL);
    w.h.ack();
}

fn display(w: &Wire) -> Display {
    w.player().display
}

/// The mirrors written on `channel` since `mark`: (helmet, costume helmet, wings).
fn mirrors(
    h: &Harness,
    mark: usize,
    channel: u32,
) -> (
    Vec<pawn::MultiCastHideHelmetParams>,
    Vec<pawn::HelmetHidingEquipMulticastParams>,
    Vec<pawn::MultiCastHideWingParams>,
) {
    (
        h.calls_since(mark, channel),
        h.calls_since(mark, channel),
        h.calls_since(mark, channel),
    )
}

/// The flags of the player's 0x03 entry for other viewers: (helmet, wings, costume helmet).
fn entry_flags(w: &Wire) -> (u8, u8, u8) {
    let entry = w.player().remote_full_entry().unwrap();
    let body = entry.character.full_body.unwrap();
    (
        body.is_helmet_hidden,
        body.is_wings_hidden,
        body.is_helmet_hidden_equip,
    )
}

// covers: rpc:ModularPlayerCharacter_C.ServerHideHelmet rpc:ModularPlayerCharacter_C.MultiCastHideHelmet
#[tokio::test]
async fn hiding_the_helmet_is_kept_and_mirrored_on_the_own_pawn() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    // `Conv_BoolToInt(!IsHelmetHiddden)` 0: hidden (the engine does not send the zero).
    pawn_rpc(
        &mut w.h,
        &pawn::ServerHideHelmetParams {
            item_id: None,
            slot_item: Some(EquipmentType::Head),
        },
    );
    w.h.ack();
    assert!(display(&w).helmet_hidden);
    assert_eq!(entry_flags(&w), (1, 0, 0));
    let (helmet, costume, wings) = mirrors(&w.h, mark, channel);
    assert_eq!(helmet.len(), 1);
    assert_eq!(
        (helmet[0].item_id.unwrap_or(0), helmet[0].slot_item),
        (0, Some(EquipmentType::Head))
    );
    assert!(costume.is_empty() && wings.is_empty());
    // Shown again (1): the mirror says so, and an unchanged flag is mirrored again.
    for _ in 0..2 {
        next_mirror(&mut w);
        pawn_rpc(
            &mut w.h,
            &pawn::ServerHideHelmetParams {
                item_id: Some(1),
                slot_item: Some(EquipmentType::Head),
            },
        );
        w.h.ack();
    }
    assert!(!display(&w).helmet_hidden);
    let (helmet, _, _) = mirrors(&w.h, mark, channel);
    let shown: Vec<i32> = helmet.iter().map(|m| m.item_id.unwrap_or(0)).collect();
    assert_eq!(shown, [0, 1, 1]);
}

// covers: rpc:ModularPlayerCharacter_C.HelmetHidingEquip_Server rpc:ModularPlayerCharacter_C.HelmetHidingEquip_Multicast
#[tokio::test]
async fn hiding_the_costume_helmet_is_kept_and_mirrored() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    pawn_rpc(
        &mut w.h,
        &pawn::HelmetHidingEquipServerParams {
            item_id: None,
            slot_item: Some(EquipmentType::CospHelmet),
        },
    );
    w.h.ack();
    assert!(display(&w).helmet_hidden_equip && !display(&w).helmet_hidden);
    assert_eq!(entry_flags(&w), (0, 0, 1));
    let (helmet, costume, _) = mirrors(&w.h, mark, channel);
    assert!(helmet.is_empty());
    assert_eq!(costume.len(), 1);
    assert_eq!(
        (costume[0].item_id.unwrap_or(0), costume[0].slot_item),
        (0, Some(EquipmentType::CospHelmet))
    );
}

// covers: rpc:ModularPlayerCharacter_C.ServerhideWing rpc:ModularPlayerCharacter_C.MultiCastHideWing
#[tokio::test]
async fn hiding_the_wings_is_kept_and_mirrored() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    // 0 (the engine does not send the zero): hidden, as the observers' `HideWingClient` reads the
    // mirror (`IsWingsHiddden = (Item == 0)`).
    pawn_rpc(&mut w.h, &pawn::ServerhideWingParams { item_id: None });
    w.h.ack();
    assert!(display(&w).wings_hidden);
    assert_eq!(entry_flags(&w), (0, 1, 0));
    // The value of an official login (1): shown.
    next_mirror(&mut w);
    pawn_rpc(&mut w.h, &pawn::ServerhideWingParams { item_id: Some(1) });
    w.h.ack();
    assert!(!display(&w).wings_hidden);
    assert_eq!(entry_flags(&w), (0, 0, 0));
    let (helmet, costume, wings) = mirrors(&w.h, mark, channel);
    let echoed: Vec<i32> = wings.iter().map(|m| m.item_id.unwrap_or(0)).collect();
    assert_eq!(echoed, [0, 1], "the mirror echoes the value as received");
    assert!(helmet.is_empty() && costume.is_empty());
}

/// Eighty toggles in one tick (Phase 4 Task 20, I-4): the first tick shows the last of them, the ones of the
/// same second wait and become one mirror, again the last; every kind has its own pace.
#[tokio::test]
async fn a_flood_of_toggles_is_mirrored_once_a_second_with_the_last_value() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    let viewer = w.h.viewer;
    let mark = w.h.client.delivered.len();
    let toggles = |w: &mut Wire, last: i32| {
        for n in 0..80 {
            w.h.instance.appearance_request(
                viewer,
                &AppearanceRpc::Wings(pawn::ServerhideWingParams {
                    item_id: Some((n + last + 1) % 2),
                }),
            );
        }
        w.h.ack();
    };
    let shown = |w: &Wire| -> Vec<i32> {
        let (_, _, wings) = mirrors(&w.h, mark, channel);
        wings.iter().map(|m| m.item_id.unwrap_or(0)).collect()
    };
    toggles(&mut w, 0);
    assert_eq!(shown(&w), [0]);
    toggles(&mut w, 1);
    assert_eq!(shown(&w), [0], "the second is not over");
    assert!(!display(&w).wings_hidden, "the state follows at once");
    w.h.instance.appearance_request(
        viewer,
        &AppearanceRpc::Helmet(pawn::ServerHideHelmetParams {
            item_id: None,
            slot_item: Some(EquipmentType::Head),
        }),
    );
    w.h.ack();
    let (helmet, _, _) = mirrors(&w.h, mark, channel);
    assert_eq!(helmet.len(), 1, "another kind does not wait");
    next_mirror(&mut w);
    assert_eq!(shown(&w), [0, 1]);
}

/// The client keeps one hidden flag for the armour and the costume over it (N-1): of requests for both, the
/// last one asked for is the last one shown, whatever slot it names.
#[tokio::test]
async fn the_armour_and_the_costume_share_one_mirror() {
    let mut w = wire().await;
    w.set_items(&[(equip_at(4), ItemInstance::plain(ItemSerial(1), RING, 1, 1))]);
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    let ask = |w: &mut Wire, slot, item_id| {
        let request = pawn::ServerHideArmorParams {
            item_id,
            slot_item: Some(slot),
        };
        pawn_rpc(&mut w.h, &request);
    };
    ask(&mut w, EquipmentType::Torso, None);
    // Both wait for the second: the costume hidden, then the armour shown.
    ask(&mut w, EquipmentType::CospBreast, None);
    ask(&mut w, EquipmentType::Torso, Some(RING.0));
    next_mirror(&mut w);
    next_mirror(&mut w);
    assert!(!display(&w).armor_hidden);
    let shown: Vec<(i32, Option<EquipmentType>)> =
        w.h.calls_since::<pawn::MultiCastHideArmorParams>(mark, channel)
            .iter()
            .map(|m| (m.item_id.unwrap_or(0), m.slot_item))
            .collect();
    assert_eq!(
        shown,
        [
            (0, Some(EquipmentType::Torso)),
            (RING.0, Some(EquipmentType::Torso))
        ]
    );
}

/// An armour asked for and taken off before its mirror goes out is not shown.
#[tokio::test]
async fn an_armour_taken_off_meanwhile_is_not_mirrored() {
    let mut w = wire().await;
    w.set_items(&[(equip_at(4), ItemInstance::plain(ItemSerial(1), RING, 1, 1))]);
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    for item_id in [None, Some(RING.0)] {
        pawn_rpc(
            &mut w.h,
            &pawn::ServerHideArmorParams {
                item_id,
                slot_item: Some(EquipmentType::Torso),
            },
        );
    }
    w.set_items(&[]);
    next_mirror(&mut w);
    let sent =
        w.h.calls_since::<pawn::MultiCastHideArmorParams>(mark, channel);
    assert_eq!(sent.len(), 1, "the first alone: {sent:?}");
}

/// The three requests of a login with the value `item_id`, each with its sender's slot.
fn login_requests(item_id: Option<i32>) -> [AppearanceRpc; 3] {
    [
        AppearanceRpc::Helmet(pawn::ServerHideHelmetParams {
            item_id,
            slot_item: Some(EquipmentType::Head),
        }),
        AppearanceRpc::Wings(pawn::ServerhideWingParams { item_id }),
        AppearanceRpc::CostumeHelmet(pawn::HelmetHidingEquipServerParams {
            item_id,
            slot_item: Some(EquipmentType::CospHelmet),
        }),
    ]
}

#[tokio::test]
async fn a_late_observer_sees_everything_shown_after_a_login_that_sends_ones() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    assert_eq!(entry_flags(&w), (0, 0, 0), "shown before any request");
    for rpc in &login_requests(Some(1)) {
        w.h.instance.appearance_request(viewer, rpc);
        w.h.ack();
        assert_eq!(entry_flags(&w), (0, 0, 0), "{}", rpc.name());
    }
}

#[tokio::test]
async fn a_late_observer_sees_what_was_sent_as_zero_hidden() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    let expected = [(1, 0, 0), (1, 1, 0), (1, 1, 1)];
    for (rpc, flags) in login_requests(None).iter().zip(expected) {
        w.h.instance.appearance_request(viewer, rpc);
        w.h.ack();
        assert_eq!(entry_flags(&w), flags, "{}", rpc.name());
    }
}

/// The armour request names the item the others see: the costume (slot 18) while one is worn, else
/// the armour (slot 4), and 0 to hide it. The mirror carries the same two values.
// covers: rpc:ModularPlayerCharacter_C.ServerHideArmor rpc:ModularPlayerCharacter_C.MultiCastHideArmor
#[tokio::test]
async fn hiding_the_armour_is_kept_and_mirrored() {
    let armour = |w: &Wire| w.player().remote_full_entry().unwrap().character.full_body;
    let flag = |w: &Wire| armour(w).unwrap().is_armor_hidden;
    for (slot, index) in [(EquipmentType::Torso, 4), (EquipmentType::CospBreast, 18)] {
        let mut w = wire().await;
        // The kind of the worn item does not matter here: the ring stands for the armour.
        w.set_items(&[(
            equip_at(index),
            ItemInstance::plain(ItemSerial(1), RING, 1, 1),
        )]);
        let channel = w.h.pawn_channel();
        let mark = w.h.client.delivered.len();
        assert_eq!(flag(&w), 0, "vacuum guard: shown");
        let mut flags = Vec::new();
        for item_id in [None, Some(RING.0), Some(RING.0)] {
            next_mirror(&mut w);
            let request = pawn::ServerHideArmorParams {
                item_id,
                slot_item: Some(slot),
            };
            pawn_rpc(&mut w.h, &request);
            w.h.ack();
            flags.push(flag(&w));
        }
        assert_eq!(flags, [1, 0, 0]);
        let sent: Vec<(i32, Option<EquipmentType>)> =
            w.h.calls_since::<pawn::MultiCastHideArmorParams>(mark, channel)
                .iter()
                .map(|m| (m.item_id.unwrap_or(0), m.slot_item))
                .collect();
        assert_eq!(
            sent,
            [(0, Some(slot)), (RING.0, Some(slot)), (RING.0, Some(slot))]
        );
    }
}

/// An item the player does not wear in the slot, or another slot: nothing changes, nobody is told.
#[tokio::test]
async fn an_armour_the_player_does_not_wear_is_not_shown() {
    let mut w = wire().await;
    w.set_items(&[
        (equip_at(4), ItemInstance::plain(ItemSerial(1), RING, 1, 1)),
        (inv(1), ItemInstance::plain(ItemSerial(2), SWORD, 1, 900)),
    ]);
    let hide = pawn::ServerHideArmorParams {
        item_id: None,
        slot_item: Some(EquipmentType::Torso),
    };
    pawn_rpc(&mut w.h, &hide);
    w.h.ack();
    assert!(display(&w).armor_hidden, "vacuum guard: a proper request");
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    for (item_id, slot_item) in [
        (Some(SWORD.0), Some(EquipmentType::Torso)),
        (Some(RING.0), Some(EquipmentType::CospBreast)),
        (Some(-1), Some(EquipmentType::Torso)),
        (None, Some(EquipmentType::Head)),
        (Some(RING.0), None),
    ] {
        pawn_rpc(
            &mut w.h,
            &pawn::ServerHideArmorParams { item_id, slot_item },
        );
        w.h.ack();
        assert!(display(&w).armor_hidden, "{item_id:?} {slot_item:?}");
    }
    let sent =
        w.h.calls_since::<pawn::MultiCastHideArmorParams>(mark, channel);
    assert!(sent.is_empty(), "{sent:?}");
}

// covers: rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType
#[tokio::test]
async fn the_capes_bonus_source_is_kept_without_a_mirror() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    assert_eq!(display(&w).cape_bonus, None, "vacuum guard: not named yet");
    let mark = w.h.client.delivered.len();
    // P9-601: the king's bonus of a player that is not the king, and the skin's without a clan cape skin, are
    // refused; nothing is kept.
    for kind in [
        SkinUsedBonusType::UseKingBonus,
        SkinUsedBonusType::UseSkinBonus,
    ] {
        pawn_rpc(
            &mut w.h,
            &pawn::ChangeCapeSkinBonusTypeParams {
                new_used_type: Some(kind),
            },
        );
        w.h.ack();
        assert_eq!(display(&w).cape_bonus, None, "{kind:?}");
    }
    let viewer = w.h.viewer;
    w.h.instance.player_mut(viewer).unwrap().king_title = Some(ro_content::KingTitleId::KING);
    pawn_rpc(
        &mut w.h,
        &pawn::ChangeCapeSkinBonusTypeParams {
            new_used_type: Some(SkinUsedBonusType::UseKingBonus),
        },
    );
    w.h.ack();
    assert_eq!(
        display(&w).cape_bonus,
        Some(SkinUsedBonusType::UseKingBonus)
    );
    // The live call of 2026-12-21: the value 0 arrives absent.
    pawn_rpc(
        &mut w.h,
        &pawn::ChangeCapeSkinBonusTypeParams {
            new_used_type: None,
        },
    );
    w.h.ack();
    assert_eq!(
        display(&w).cape_bonus,
        Some(SkinUsedBonusType::UseItemBonus)
    );
    let (helmet, costume, wings) = mirrors(&w.h, mark, channel);
    assert!(helmet.is_empty() && costume.is_empty() && wings.is_empty());
}

/// G-P4-90: the cape's bonus source changes no stat. The selector is `MMOInstance_C.SelectedSkinType` (0 item, 1 skin,
/// 2 king; RE `docs/phase-11/re-p11-gp490-skinusedbonustype-reader.md` on phase-4-item), but the official recalc
/// counts the worn cape's own bonuses in its item sums whatever the source (`0x1457BF640` has no condition on it) and
/// reads the clan cape skin's row without writing a combat field (`0x145778220`,
/// `docs/phase-3/formulas-attack-defence.md` section 1.1 step 5); every bonus of `DT_CloakSkinBonusTable` is 0 (87
/// rows, builds 2026-12-04 and 2026-12-23) and no table holds a king's cape bonus. So each choice leaves the stats as
/// they are.
#[tokio::test]
async fn the_capes_bonus_source_changes_no_stat() {
    let mut w = wire().await;
    let content = Arc::clone(&w.content);
    let viewer = w.h.viewer;
    let bare = w.player().derived;
    // The kind of the worn item does not matter here: the ring stands for the cape.
    let cape = equip_at(u16::from(u8::from(ro_game::appearance::CAPE_SLOT)));
    w.set_items(&[(cape, ItemInstance::plain(ItemSerial(1), RING, 1, 1))]);
    let player = w.h.instance.player_mut(viewer).unwrap();
    player.king_title = Some(ro_content::KingTitleId::KING);
    player.refresh_stats(&content, 0).unwrap();
    let worn = player.derived;
    assert_ne!(worn, bare, "vacuum guard: the cape's own bonus counts");
    for kind in [
        SkinUsedBonusType::UseKingBonus,
        SkinUsedBonusType::UseItemBonus,
        SkinUsedBonusType::UseKingBonus,
    ] {
        pawn_rpc(
            &mut w.h,
            &pawn::ChangeCapeSkinBonusTypeParams {
                new_used_type: Some(kind),
            },
        );
        w.h.ack();
        assert_eq!(display(&w).cape_bonus, Some(kind), "{kind:?} is kept");
        let player = w.h.instance.player_mut(viewer).unwrap();
        player.refresh_stats(&content, 0).unwrap();
        assert_eq!(player.derived, worn, "{kind:?}");
    }
}

/// The s2c 0x29/0x02 records of the cape slot among `msgs`.
fn cape_visuals(msgs: &[TcpMessage]) -> Vec<ro_protocol::tcp::EquipItemVisualMulticast> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::EquipItemVisualMulticast(v)
                if v.equip_slot_type == ro_game::appearance::CAPE_SLOT =>
            {
                Some(v.clone())
            }
            _ => None,
        })
        .collect()
}

// P11-037 (G-P2-29): the official server answers every `ChangeCapeSkinBonusType` with an s2c 0x29/0x02 of
// the cape slot 22 (the worn cape, its durability, the clan cape skin), 30 to 115 ms after the call: 24 calls,
// 24 answers in the six zone entries of the official recording of 2026-12-26
// (`docs/phase-11/p11-037-cape-slot-answer.md`). Ours goes out at the pace of the mirrors.
// covers: rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType tcp:0x29:equip_item_visual_multicast
#[tokio::test]
async fn the_capes_bonus_source_is_answered_with_the_cape_slot() {
    let mut w = wire().await;
    w.h.tcp.drain().await;
    let own = w.player().actor_id.get();
    // A refused source (the king's, not the king) is answered with nothing.
    pawn_rpc(
        &mut w.h,
        &pawn::ChangeCapeSkinBonusTypeParams {
            new_used_type: Some(SkinUsedBonusType::UseKingBonus),
        },
    );
    w.h.ack();
    let refused = cape_visuals(&w.h.tcp.drain().await);
    assert!(refused.is_empty(), "{refused:?}");
    // The item's bonus (0, sent absent): answered once, on the own actor, with the empty cape slot.
    pawn_rpc(
        &mut w.h,
        &pawn::ChangeCapeSkinBonusTypeParams {
            new_used_type: None,
        },
    );
    w.h.ack();
    let answered = cape_visuals(&w.h.tcp.drain().await);
    assert_eq!(answered.len(), 1, "{answered:?}");
    assert_eq!(
        (
            answered[0].actor_id,
            answered[0].item_id,
            answered[0].duration,
            answered[0].cape_skin_id
        ),
        (own, 0, 0, 0),
        "a clanless player without a cape: the official own answer"
    );
    // A second call within the interval waits for it; then it goes out once.
    pawn_rpc(
        &mut w.h,
        &pawn::ChangeCapeSkinBonusTypeParams {
            new_used_type: None,
        },
    );
    w.h.ack();
    let early = cape_visuals(&w.h.tcp.drain().await);
    assert!(early.is_empty(), "{early:?}");
    next_mirror(&mut w);
    let later = cape_visuals(&w.h.tcp.drain().await);
    assert_eq!(later.len(), 1, "{later:?}");
}

// covers: rpc:ModularPlayerCharacter_C.MultiCastHideWing rpc:ModularPlayerCharacter_C.MultiCastHideArmor
// covers: rpc:ModularPlayerCharacter_C.HelmetHidingEquip_Multicast
#[tokio::test]
async fn an_observer_gets_the_other_mirrors_too() {
    let mut w = wire().await;
    let at = w.h.viewer_at() + glam::Vec3::new(100.0, 0.0, 0.0);
    let (other, ids) = w.h.subject(at);
    w.h.update();
    w.h.update();
    let theirs = w.h.channel_of(ids.pawn);
    let mark = w.h.client.delivered.len();
    for rpc in [
        AppearanceRpc::CostumeHelmet(pawn::HelmetHidingEquipServerParams {
            item_id: None,
            slot_item: Some(EquipmentType::CospHelmet),
        }),
        AppearanceRpc::Wings(pawn::ServerhideWingParams { item_id: None }),
        AppearanceRpc::Armor(pawn::ServerHideArmorParams {
            item_id: None,
            slot_item: Some(EquipmentType::CospBreast),
        }),
    ] {
        w.h.instance.appearance_request(other, &rpc);
    }
    w.h.ack();
    let (helmet, costume, wings) = mirrors(&w.h, mark, theirs);
    assert_eq!((helmet.len(), costume.len(), wings.len()), (0, 1, 1));
    let armor =
        w.h.calls_since::<pawn::MultiCastHideArmorParams>(mark, theirs);
    assert_eq!(armor.len(), 1);
    assert_eq!(armor[0].slot_item, Some(EquipmentType::CospBreast));
}

#[tokio::test]
async fn an_observer_gets_the_mirror_on_the_players_pawn() {
    let mut w = wire().await;
    let at = w.h.viewer_at() + glam::Vec3::new(100.0, 0.0, 0.0);
    let (other, ids) = w.h.subject(at);
    w.h.update();
    w.h.update();
    let theirs = w.h.channel_of(ids.pawn);
    let own = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    w.h.instance.appearance_request(
        other,
        &AppearanceRpc::Helmet(pawn::ServerHideHelmetParams {
            item_id: None,
            slot_item: Some(EquipmentType::Head),
        }),
    );
    w.h.ack();
    let (helmet, _, _) = mirrors(&w.h, mark, theirs);
    assert_eq!(helmet.len(), 1, "on the observed pawn");
    assert_eq!(helmet[0].slot_item, Some(EquipmentType::Head));
    let (helmet, _, _) = mirrors(&w.h, mark, own);
    assert!(helmet.is_empty(), "nothing on the viewer's own pawn");
    assert!(
        w.h.instance
            .player(other)
            .unwrap()
            .player
            .display
            .helmet_hidden
    );
}

#[tokio::test]
async fn a_value_no_client_sends_changes_nothing() {
    let mut w = wire().await;
    let channel = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    let refused = [
        // `Conv_BoolToInt` makes 0 or 1 only.
        AppearanceRpc::Helmet(pawn::ServerHideHelmetParams {
            item_id: Some(2),
            slot_item: Some(EquipmentType::Head),
        }),
        AppearanceRpc::Wings(pawn::ServerhideWingParams { item_id: Some(-1) }),
        // The sender's slot constants: `Head` for the helmet, `CospHelmet` for the costume one.
        AppearanceRpc::Helmet(pawn::ServerHideHelmetParams {
            item_id: Some(1),
            slot_item: Some(EquipmentType::CospHelmet),
        }),
        AppearanceRpc::CostumeHelmet(pawn::HelmetHidingEquipServerParams {
            item_id: None,
            slot_item: None,
        }),
    ];
    let viewer = w.h.viewer;
    for rpc in &refused {
        w.h.instance.appearance_request(viewer, rpc);
    }
    w.h.ack();
    assert_eq!(display(&w), Display::default());
    let (helmet, costume, wings) = mirrors(&w.h, mark, channel);
    assert!(helmet.is_empty() && costume.is_empty() && wings.is_empty());
    // Vacuum guard: the first request with a flag the client sends is served.
    w.h.instance.appearance_request(
        viewer,
        &AppearanceRpc::Wings(pawn::ServerhideWingParams { item_id: Some(1) }),
    );
    w.h.ack();
    let (_, _, wings) = mirrors(&w.h, mark, channel);
    assert_eq!(wings.len(), 1);
}
