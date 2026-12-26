//! Golden test of the remote player records on zone TCP (Phase 2 Task 20, R-PROTO-8, R-TEST-3/4)
//! against the reference session of `tests/golden/2026-12-04/tcp-frames.jsonl` (capture
//! `zone-20261204-141121-multi`): every captured s2c 0x03/0x05 player entry, every captured s2c
//! 0x03/0x06 entry of a player outside clans and parties, and every captured s2c 0x29/0x02 is
//! written again by a [`Player`] built from the captured values and compared field for field (the
//! generated types; their byte form is the codec's, checked by `ro-protocol::phase2_tcp_golden`).
//! The values are constructed from the decoded capture, never copied into the server
//! (R-PROTO-9). No tolerance.
//!
//! Not compared: the 37 0x03/0x06 entries of players in a clan or a party; the server has no clans
//! or parties until Phase 6 and writes the catalog's "none" values (counted below).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{player, warrior_row};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::{AbnormalType, ItemSlot, Player, RuneSlot, SlotFill};
use ro_game::unit::ActorId;
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, UnitType};
use ro_protocol::tcp::{
    ActorSpawnCompactRemoteListEntries, ActorSpawnFullListEntries,
    ActorSpawnFullListEntriesCharacterFullBodyEquipSlots, EquipItemVisualMulticast,
};
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{CharacterId, ItemId, ItemSerial};

/// The reference session (its copies on other capture interfaces are not counted twice).
const SESSION: &str = "zone-20261204-141121-multi";
/// The captured player entries of the 0x03/0x05 answers.
const FULL_ENTRIES: usize = 72;
/// The captured 0x03/0x06 entries, and those of players outside clans and parties.
const COMPACT_ENTRIES: usize = 72;
const COMPACT_WITHOUT_CLAN: usize = 35;
/// The captured 0x29/0x02 frames.
const VISUALS: usize = 14;

struct Captured {
    full: Vec<ActorSpawnFullListEntries>,
    compact: Vec<ActorSpawnCompactRemoteListEntries>,
    visuals: Vec<EquipItemVisualMulticast>,
}

fn captured() -> Captured {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut out = Captured {
        full: Vec::new(),
        compact: Vec::new(),
        visuals: Vec::new(),
    };
    for r in &fx.records {
        if r["dir"] != "s2c" || !r["source_ref"].as_str().unwrap().starts_with(SESSION) {
            continue;
        }
        let bytes = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let Ok(msg) = decode_tcp(Dir::S2C, &bytes) else {
            continue;
        };
        let msg = match msg {
            TcpMessage::ZlibEnvelopeS2c(envelope) => *envelope.compressed_block,
            other => other,
        };
        match msg {
            TcpMessage::ActorSpawnFullList(list) => out.full.extend(
                list.entries
                    .into_iter()
                    .filter(|e| e.character.unit_type == UnitType::UnitPlayer),
            ),
            TcpMessage::ActorSpawnCompactRemoteList(list) => out.compact.extend(list.entries),
            TcpMessage::EquipItemVisualMulticast(v) => out.visuals.push(v),
            _ => {}
        }
    }
    out
}

fn i32_of(v: u32) -> i32 {
    i32::from_le_bytes(v.to_le_bytes())
}

fn flag(b: u8) -> bool {
    assert!(b <= 1, "flag byte {b}");
    b == 1
}

fn text(s: &AnsiString) -> String {
    String::from_utf8(s.as_bytes().to_vec()).unwrap()
}

fn rune(flags: i32, value: i32, limits: i32, expire: i32) -> (RuneSlot, u8, [u8; 2]) {
    let f = flags.to_le_bytes();
    let l = limits.to_le_bytes();
    (
        RuneSlot {
            is_empty: flag(f[0]),
            is_open: flag(f[1]),
            kind: ERuinType::try_from(f[2]).unwrap(),
            value,
            limited: ERuinLimitedSlotType::try_from(l[0]).unwrap(),
            flag: ERuinFlagType::try_from(l[1]).unwrap(),
            expiration_time: expire,
        },
        f[3],
        [l[2], l[3]],
    )
}

/// An equipment record of a captured entry as the player's slot.
fn slot(r: &ActorSpawnFullListEntriesCharacterFullBodyEquipSlots) -> ItemSlot {
    let runes = [
        rune(
            r.ruin1_flags,
            r.ruin1_slot_value,
            r.ruin1_limit_flags,
            r.ruin1_expire_time,
        ),
        rune(
            r.ruin2_flags,
            r.ruin2_slot_value,
            r.ruin2_limit_flags,
            r.ruin2_expire_time,
        ),
        rune(
            r.ruin3_flags,
            r.ruin3_slot_value,
            r.ruin3_limit_flags,
            r.ruin3_expire_time,
        ),
        rune(
            r.ruin4_flags,
            r.ruin4_slot_value,
            r.ruin4_limit_flags,
            r.ruin4_expire_time,
        ),
    ];
    let lo = r.serial_num_low.to_le_bytes();
    let hi = r.serial_num_high.to_le_bytes();
    let fp = r.flag_and_pad.to_le_bytes();
    let tf = r.tail_fill64.to_le_bytes();
    ItemSlot {
        item_num: r.item_num,
        amount: r.amount,
        slot_number: r.slot_number,
        duration: r.duration,
        remaining_rental_time: r.remaining_rental_time,
        expiration_time: r.expiration_time,
        runes: runes.map(|(rune, _, _)| rune),
        serial: i64::from_le_bytes([lo[0], lo[1], lo[2], lo[3], hi[0], hi[1], hi[2], hi[3]]),
        flag: fp[0],
        fill: SlotFill {
            after_rune_kind: runes.map(|(_, k, _)| k),
            after_rune_flag: runes.map(|(_, _, f)| f),
            tail: [fp[1], fp[2], fp[3], tf[0], tf[1], tf[2], tf[3]],
        },
    }
}

/// A player whose state is the captured 0x03/0x05 entry's, and the entry's equipment records as
/// captured (with the alignment bytes the official server copies from memory): the canonical
/// inventory holds no such bytes, so the golden hands the records to the writer.
fn from_full_entry(e: &ActorSpawnFullListEntries) -> (Player, Vec<ItemSlot>) {
    let mut p = player(&warrior_row(), 1);
    p.actor_id = ActorId::new(e.actor_id).unwrap();
    let c = &e.character;
    p.unit.max_health = i32_of(c.max_hp);
    p.unit.health = i32_of(c.hp);
    p.unit.mana = i32_of(c.mana);
    p.unit.max_mana = i32_of(c.max_mana);
    p.nation = c.nation;
    let b = c
        .full_body
        .as_ref()
        .expect("a player entry has the full body");
    p.class = b.player_class;
    p.level = i32::from(b.level);
    p.race = b.race;
    assert_eq!(b.skin_race, u8::from(b.race), "the skin race is the race");
    p.authority = b.authority;
    p.display.gm_mode_type = b.gm_mode_type;
    p.activity.posture = b.res_hp_type;
    p.abnormal_type = AbnormalType::from_wire(b.is_blinking).unwrap();
    p.display.invisibility_type = b.invisibility_type;
    p.activity.merchant = b.merchant_state;
    p.activity.team = b.team_id;
    p.display.is_player_helper = flag(b.is_player_helper);
    let ap = &mut p.appearance;
    ap.skin_color_index = i16::from(b.skin_color_index);
    ap.eye_index = i16::from(b.eye_index);
    ap.hair_index = i16::from(b.hair_index);
    ap.hair_color = i32_of(b.hair_rgb);
    ap.lip_edge_color = i32_of(b.lip_edge_rgb);
    ap.lip_center_color = i32_of(b.lip_center_rgb);
    ap.eye_shadow_color = i32_of(b.eye_shadow_rgb);
    ap.eyelash_color = i32_of(b.eye_lash_rgb);
    ap.head_tattoo_image_index = i16::from(b.head_tattoo_image_index);
    ap.tattoo_color = i32_of(b.tattoo_rgb);
    ap.eye_color = i32_of(b.eye_rgb);
    ap.mask_scalar = i16::from(b.mask_scalar);
    ap.fade_distance = i16::from(b.fade_distance);
    ap.morph_array = b.skin_morph_array.clone();
    let equipment: Vec<ItemSlot> = b.equip_slots.iter().map(slot).collect();
    p.weight.maximum = i32_of(b.max_weight);
    p.weight.carried = i32_of(b.item_weight);
    p.activity.mount_item = i32_of(b.mount_item_num);
    p.display.helmet_hidden = flag(b.is_helmet_hidden);
    p.display.armor_hidden = flag(b.is_armor_hidden);
    p.display.wings_hidden = flag(b.is_wings_hidden);
    p.display.helmet_hidden_equip = flag(b.is_helmet_hidden_equip);
    p.display.anim_fx_id = b.anim_fx_id;
    p.awake_level = i32::from(b.awake_level);
    (p, equipment)
}

/// A player whose identity is the captured 0x03/0x06 entry's (no clan, no party).
fn from_compact_entry(e: &ActorSpawnCompactRemoteListEntries) -> Player {
    let mut p = player(&warrior_row(), 1);
    p.actor_id = ActorId::new(e.actor_id).unwrap();
    p.name = text(&e.name);
    p.session.session_idx = e.session_idx;
    p.session.start_time_s = e.start_time;
    p.session.from_previous_level = flag(e.from_previous_level);
    p.ranks.personal = e.personal_rank;
    p.ranks.knights = e.knights_rank;
    p.ranks.player = e.player_rank;
    p.ranks.king_title = e.player_king_title_id;
    p.character = CharacterId(i64::from(e.player_character_id));
    p.verify_rank = i16::from(e.verify_rank);
    p
}

#[tokio::test]
async fn remote_spawn_entry_matches_capture() {
    let cap = captured();
    let fx = load_fixture("2026-12-04", "tcp-frames");

    // 0x03/0x05: every player entry, the blinking arrival's included.
    assert_eq!(cap.full.len(), FULL_ENTRIES);
    let mut blinking = 0;
    let mut normal = 0;
    for (i, captured) in cap.full.iter().enumerate() {
        let (player, equipment) = from_full_entry(captured);
        let ours = player.remote_full_entry_with(&equipment).unwrap();
        assert_eq!(&ours, captured, "0x03/0x05 player entry {i}");
        // G-Q-50 (Task 38b M-1): the arriving player blinks (4); every player already in the zone
        // carries the normal abnormal type (1).
        let abnormal = captured.character.full_body.as_ref().unwrap().is_blinking;
        if ours.inner_sub == 0 {
            blinking += 1;
            assert_eq!(abnormal, AbnormalType::Blinking.wire(), "entry {i}");
        } else {
            normal += 1;
            assert_eq!(abnormal, AbnormalType::Normal.wire(), "entry {i}");
        }
    }
    assert_eq!(blinking, 1, "the arriving player that blinks (frame 6756)");
    assert_eq!(normal, FULL_ENTRIES - 1);

    // 0x03/0x06: the entries of players outside clans and parties.
    assert_eq!(cap.compact.len(), COMPACT_ENTRIES);
    let none = player(&warrior_row(), 1).remote_spawn_entry().unwrap();
    let mut compared = 0;
    for (i, captured) in cap.compact.iter().enumerate() {
        let social = (
            captured.player_clan_id,
            captured.clan_authority,
            captured.clan_name.as_bytes(),
            captured.player_party_id,
            captured.player_clan_grade,
            captured.player_cape_skin_id,
            captured.clan_alliance_id,
        );
        let without = (
            none.player_clan_id,
            none.clan_authority,
            none.clan_name.as_bytes(),
            none.player_party_id,
            none.player_clan_grade,
            none.player_cape_skin_id,
            none.clan_alliance_id,
        );
        if social != without {
            continue;
        }
        let ours = from_compact_entry(captured).remote_spawn_entry().unwrap();
        assert_eq!(&ours, captured, "0x03/0x06 entry {i}");
        compared += 1;
    }
    assert_eq!(compared, COMPACT_WITHOUT_CLAN);

    // 0x29/0x02: the item of the slot, or the empty record.
    assert_eq!(cap.visuals.len(), VISUALS);
    for (i, captured) in cap.visuals.iter().enumerate() {
        let mut p = player(&warrior_row(), 1);
        p.actor_id = ActorId::new(captured.actor_id).unwrap();
        if captured.item_id != 0 {
            // The worn item of the canonical inventory: the writer reads it from there.
            let at = SlotRef::new(
                Container::Equipment,
                u16::from(u8::from(captured.equip_slot_type)),
            )
            .unwrap();
            let worn = ItemInstance::plain(
                ItemSerial(1),
                ItemId(captured.item_id),
                1,
                captured.duration,
            );
            p.inventory.place(at, worn, false).unwrap();
        }
        assert_eq!(
            &p.equipment_visual(captured.equip_slot_type),
            captured,
            "0x29/0x02 frame {i}"
        );
    }
    assert_non_vacuous(
        FULL_ENTRIES + compared + VISUALS,
        &Fixture {
            records: Vec::new(),
            min_samples: fx
                .min_samples
                .min(FULL_ENTRIES + COMPACT_WITHOUT_CLAN + VISUALS),
        },
    );
}
