//! The members' worn durations on the party frames (Phase 9, K383; plan Phase 6 Task 7; `ro_game::party::durations`):
//! a member whose worn armour or weapon changes tells the other members here, s2c 0x08/0x05 per armour slot and
//! 0x08/0x06 with both weapons, at most once a second per member (`guessed`).

use super::*;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::EquipmentType;
use ro_protocol::tcp::{PartyMemberEquipDuration, PartyMemberWeaponDurations};
use ro_util::{ItemId, ItemSerial};

/// A helmet and a sword (test values in the official shape).
const HELMET: ItemId = ItemId(800_450_000);
const SWORD: ItemId = ItemId(110_110_001);

/// The player `id` wears `item` with `duration` in `slot` (set directly: no record).
fn wear(w: &mut Wire, id: PlayerId, slot: EquipmentType, serial: i64, item: ItemId, duration: i32) {
    let at = SlotRef::new(Container::Equipment, u16::from(u8::from(slot))).unwrap();
    let instance = ItemInstance::plain(ItemSerial(serial), item, 1, duration);
    w.h.instance
        .player_mut(id)
        .unwrap()
        .inventory
        .place(at, instance, false)
        .unwrap();
}

/// The duration records the viewer's client got since the last look.
async fn durations(w: &mut Wire) -> Vec<TcpMessage> {
    w.h.tcp
        .drain()
        .await
        .into_iter()
        .filter(|msg| {
            matches!(
                msg,
                TcpMessage::PartyMemberEquipDuration(_) | TcpMessage::PartyMemberWeaponDurations(_)
            )
        })
        .collect()
}

// covers: tcp:0x08:party_member_equip_duration tcp:0x08:party_member_weapon_durations
#[tokio::test]
async fn a_members_worn_durations_reach_the_others_once_a_second() {
    let mut w = wire().await;
    let (bea_id, dan_id) = (w.beside("Bea"), w.beside("Dan"));
    let (me, bea) = (w.viewer(), w.member(bea_id));
    w.changed(&view(1, &[&bea, &me]), PartyCause::Joined, &me);
    w.h.tcp.drain().await;
    let bea_wire = u32::try_from(bea.player_id).unwrap();
    let viewer = w.h.viewer;

    // A stranger's change and the viewer's own are not told to the viewer.
    wear(&mut w, dan_id, EquipmentType::Head, 1, HELMET, 900);
    wear(&mut w, viewer, EquipmentType::Head, 2, HELMET, 900);
    w.h.update();
    assert_eq!(durations(&mut w).await, []);

    wear(&mut w, bea_id, EquipmentType::Head, 3, HELMET, 880);
    w.h.update();
    assert_eq!(
        durations(&mut w).await,
        [TcpMessage::PartyMemberEquipDuration(
            PartyMemberEquipDuration {
                character_id: bea_wire,
                equipment_slot: EquipmentType::Head,
                item_num: 800_450_000,
                duration: 880,
            }
        )]
    );

    // A change within the second waits for it.
    wear(&mut w, bea_id, EquipmentType::WeaponRight, 4, SWORD, 500);
    w.h.update();
    assert_eq!(durations(&mut w).await, [], "within the second");
    w.h.clock.advance(Duration::from_secs(1));
    w.h.update();
    assert_eq!(
        durations(&mut w).await,
        [TcpMessage::PartyMemberWeaponDurations(
            PartyMemberWeaponDurations {
                character_id: bea_wire,
                weapon_right_duration: 500,
                weapon_right_item_num: 110_110_001,
                weapon_left_duration: 0,
                weapon_left_item_num: 0,
            }
        )]
    );
}
