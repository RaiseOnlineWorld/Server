//! Phase 3 TCP catalog records (plan Phase 3 Task 16): round trip and malformed input (R-PROTO-8)
//! of every zone TCP record Phase 3 owns: each constructed payload decodes as its record and
//! encodes back byte for byte; every truncation, a trailing byte, a bad enum value, a `bool8`
//! out of range and a broken constant are errors, never panics. The c2s 0x06 basic-attack request,
//! the c2s 0x18 state flags with the sit request, both forms of the c2s 0x19 cast and the s2c 0x19
//! cast phase are checked field by field.
//!
//! Values are constructed; the shapes follow the official captures (`docs/phase-3/blockers.md`,
//! `docs/phase-3/official-session-mining.md`), never their content (R-PROTO-9). The captured frames
//! themselves are compared in `tcp_phase3_golden.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType, SkillFailedType};
use ro_protocol::{Dir, TcpMessage, decode_tcp, matrix};
use std::collections::BTreeSet;

/// The Phase 3 record whose layout waits for session B or an R3-01 closure (plan pre-flight M16):
/// it is not checked here.
const WAITING: [&str; 1] = ["tcp:0x12:stat_pair_weight_report"];

/// A little-endian payload builder.
struct B(Vec<u8>);

impl B {
    fn op(opcode: u8) -> Self {
        Self(vec![opcode])
    }
    fn sub(opcode: u8, sub: u8) -> Self {
        Self(vec![opcode, sub])
    }
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn i32(mut self, v: i32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u64(mut self, v: u64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn i64(mut self, v: i64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f32(mut self, v: f32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f64(mut self, v: f64) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    /// A text with its u16 byte-count prefix.
    fn text(self, s: &str) -> Self {
        let len = u16::try_from(s.len()).unwrap();
        let mut b = self.u16(len);
        b.0.extend(s.as_bytes());
        b
    }
    fn zeros(mut self, n: usize) -> Self {
        self.0.extend(std::iter::repeat_n(0, n));
        self
    }
    /// An `InventorySlotInfo` as the 0x29 results send it (104 bytes): the item, four rune
    /// sockets, the serial, the flag and the struct's tail.
    fn slot_info(self, item: i32, amount: i32, slot: i32, durability: i32, serial: i64) -> Self {
        let mut b = self
            .i32(item)
            .i32(amount)
            .i32(slot)
            .i32(durability)
            .i32(0)
            .i32(0);
        for socket in 0..4u8 {
            // isSlotEmpty, isSlotOpen, SlotType (ERuinType), alignment, SlotValue, LimitedSlot,
            // RuinFlag, two alignment bytes, RuinExpirationTime.
            b = b
                .u8(1)
                .u8(u8::from(socket == 0))
                .u8(socket)
                .u8(0)
                .i32(0)
                .u8(0)
                .u8(0)
                .u16(0)
                .i32(0);
        }
        b.i64(serial).u8(0).zeros(7)
    }
    /// One slot of the s2c 0x30/0x01 move result (73 bytes).
    fn move_slot(self, item: i32, amount: i32, slot: i32, serial: i64) -> Self {
        let mut b = self
            .i32(amount)
            .u8(0)
            .i32(8000)
            .i32(0)
            .i32(item)
            .i32(0)
            .i64(serial)
            .i32(slot);
        for socket in 0..4u8 {
            // isSlotEmpty, isSlotOpen, SlotType, SlotValue, LimitedSlot, RuinFlag, expiration.
            b = b.u8(1).u8(0).u8(socket).u8(0).u8(0).u8(0).i32(0);
        }
        b
    }
    fn done(self) -> Vec<u8> {
        self.0
    }
}

/// One payload of a Phase 3 record, the record it must decode as, and single-byte changes that
/// make it malformed (offset in the payload, opcode at 0; a bad enum value, a `bool8` that is
/// neither 0 nor 1, a broken constant).
struct Case {
    dir: Dir,
    record: &'static str,
    bytes: Vec<u8>,
    bad: Vec<(usize, u8)>,
}

fn case(dir: Dir, record: &'static str, bytes: Vec<u8>, bad: &[(usize, u8)]) -> Case {
    Case {
        dir,
        record,
        bytes,
        bad: bad.to_vec(),
    }
}

/// The value one past the largest member of `ReplicationType` (its `_MAX` entry, refused).
const BAD_REGISTRY: u8 = 4;

fn cases() -> Vec<Case> {
    use Dir::{C2S, S2C};
    let monster = 0x0000_018c_u64;
    let player = 0x5000_0001_u64;
    let skill = 30_156_912_u32;
    let skill_i = i32::try_from(skill).unwrap();
    vec![
        case(
            C2S,
            "tcp:0x03:actor_self_setup_complete",
            B::sub(0x03, 0x0a).u8(0).u64(player).done(),
            &[],
        ),
        // [0x06][kind 1][attacker][registry 1][target][is_random][is_unlock_value].
        case(
            S2C,
            "tcp:0x06:player_attack_event",
            B::op(0x06)
                .u8(1)
                .u64(player)
                .u8(1)
                .u64(monster)
                .u8(1)
                .u8(1)
                .done(),
            &[(10, BAD_REGISTRY), (10, 0xee)],
        ),
        // [0x06][request_flag 1][registry 1][u64 target]: 11 bytes (R3-06, S34).
        case(
            C2S,
            "tcp:0x06:basic_attack_request",
            B::op(0x06).u8(1).u8(1).u64(monster).done(),
            &[(2, BAD_REGISTRY), (2, 0xee)],
        ),
        // [0x08][0x03][character id][UserStatus][UserStatusBehaviour].
        case(
            S2C,
            "tcp:0x08:party_member_status_update",
            B::sub(0x08, 0x03).u32(42).u8(2).u8(0).done(),
            &[(6, 5), (7, 4)],
        ),
        // The buff end: slot flag 4, the skill, the buff type.
        case(
            S2C,
            "tcp:0x11:bp_u8_u32_u8_update",
            B::op(0x11).u8(4).u32(skill).u8(6).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x14:actor_skill_effect",
            B::op(0x14).u64(monster).u8(1).u32(skill).u8(36).done(),
            &[(9, BAD_REGISTRY)],
        ),
        // [0x15][sub][scope][i32 change][u16 + name][event_flag][registry][actor][hp].
        case(
            S2C,
            "tcp:0x15:name_message_hp_2",
            B::sub(0x15, 0x02)
                .u8(1)
                .i32(-20)
                .text("Chicken")
                .u8(0)
                .u8(0)
                .u64(monster)
                .u32(0)
                .done(),
            &[(7, 0xff)],
        ),
        case(
            C2S,
            "tcp:0x16:send_remove_skill_lock",
            B::op(0x16).u32(skill).done(),
            &[],
        ),
        // The c2s 0x18 records: the sub-opcode byte is the state flag; 0x02 is the sit request.
        case(C2S, "tcp:0x18:actor_state_flag_00", vec![0x18, 0x00], &[]),
        case(C2S, "tcp:0x18:actor_state_flag_01", vec![0x18, 0x01], &[]),
        case(C2S, "tcp:0x18:sit_down_request", vec![0x18, 0x02], &[]),
        case(C2S, "tcp:0x18:stand_up_request", vec![0x18, 0x03], &[]),
        case(
            S2C,
            "tcp:0x18:actor_state_flag_broadcast",
            B::op(0x18).u8(2).u64(player).done(),
            &[],
        ),
        // c2s 0x19 mode 1: [phase][1][skill][u64 target][registry][f64 x][f64 y][f64 z], 40 bytes
        // (E2E-A m-2: the 24 bytes are the Location vector, any f64, so no byte of it is refused).
        case(
            C2S,
            "tcp:0x19:skill_cast",
            B::op(0x19)
                .u8(1)
                .u8(1)
                .u32(skill)
                .u64(monster)
                .u8(1)
                .f64(1520.5)
                .f64(-3310.25)
                .f64(118.0)
                .done(),
            &[(1, 0), (1, 11), (1, 14), (2, 5), (15, BAD_REGISTRY)],
        ),
        // c2s 0x19 mode 2: [phase][2][skill][x][y][z], 31 bytes.
        case(
            C2S,
            "tcp:0x19:skill_cast",
            B::op(0x19)
                .u8(3)
                .u8(2)
                .u32(skill)
                .f64(1520.5)
                .f64(-3310.25)
                .f64(118.0)
                .done(),
            &[(1, 0), (2, 0), (2, 5)],
        ),
        // s2c 0x19 with a target: [registry][phase][caster][skill][x][y][z][1][registry][target].
        case(
            S2C,
            "tcp:0x19:skill_cast_phase_broadcast",
            B::op(0x19)
                .u8(0)
                .u8(1)
                .u64(player)
                .u32(skill)
                .f64(0.0)
                .f64(0.0)
                .f64(0.0)
                .u8(1)
                .u8(1)
                .u64(monster)
                .done(),
            &[(1, BAD_REGISTRY), (2, 0), (2, 11)],
        ),
        // s2c 0x19 of a self cast: no target block (the flag is 2, as captured).
        case(
            S2C,
            "tcp:0x19:skill_cast_phase_broadcast",
            B::op(0x19)
                .u8(0)
                .u8(3)
                .u64(player)
                .u32(skill)
                .f64(0.0)
                .f64(0.0)
                .f64(0.0)
                .u8(2)
                .done(),
            &[(2, 0)],
        ),
        case(
            S2C,
            "tcp:0x20:magic_attack_result",
            B::op(0x20).u8(0).u8(1).i32(skill_i).done(),
            &[(1, 2), (2, 2)],
        ),
        case(
            C2S,
            "tcp:0x21:server_player_magic_attack_arrow_targeted",
            B::sub(0x21, 0x01).i32(skill_i).u64(monster).u8(1).done(),
            &[(14, BAD_REGISTRY)],
        ),
        case(
            C2S,
            "tcp:0x21:server_player_magic_attack_arrow_no_target",
            B::sub(0x21, 0x02).i32(skill_i).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x21:magic_attack_arrow_apply",
            B::op(0x21)
                .u8(0)
                .u64(player)
                .i32(skill_i)
                .u8(1)
                .u8(1)
                .u64(monster)
                .done(),
            &[(1, BAD_REGISTRY), (14, 2), (15, BAD_REGISTRY)],
        ),
        case(
            S2C,
            "tcp:0x21:magic_attack_arrow_apply",
            B::op(0x21).u8(0).u64(player).i32(skill_i).u8(0).done(),
            &[(1, BAD_REGISTRY)],
        ),
        // The buff-cancel request: [0x22][u32 skill] (official session 2026-12-12).
        case(
            C2S,
            "tcp:0x22:buff_cancel_request",
            B::op(0x22).u32(skill).done(),
            &[],
        ),
        // [actor][realm][skill][kind][stun][speed][duration].
        case(
            S2C,
            "tcp:0x23:magic_type4_damage",
            B::op(0x23)
                .u64(player)
                .u8(0)
                .i32(skill_i)
                .u8(6)
                .u8(1)
                .f32(150.0)
                .f32(10_000.0)
                .done(),
            &[(15, 2)],
        ),
        case(
            S2C,
            "tcp:0x25:magic_type3_time_damage_self",
            B::sub(0x25, 0x01).i32(skill_i).done(),
            &[],
        ),
        // 0x26 without and with the skill location.
        case(
            S2C,
            "tcp:0x26:ai_play_montage",
            B::op(0x26).u8(0).u64(monster).u8(1).u8(0).i32(2).done(),
            &[(1, 2)],
        ),
        case(
            S2C,
            "tcp:0x26:ai_play_montage",
            B::op(0x26)
                .u8(1)
                .u64(monster)
                .u8(1)
                .u8(0)
                .i32(1)
                .i32(skill_i)
                .f64(10.0)
                .f64(20.0)
                .f64(30.0)
                .done(),
            &[(1, 2)],
        ),
        // c2s 0x29: [item][EquipmentType 6 WeaponRight].
        case(
            C2S,
            "tcp:0x29:send_unequip_item",
            B::sub(0x29, 0x00).i32(146_110_047).u8(6).done(),
            &[(6, 0xee)],
        ),
        case(
            C2S,
            "tcp:0x29:send_equip_item",
            B::sub(0x29, 0x01).i32(18).u8(6).done(),
            &[(6, 0xee)],
        ),
        // s2c 0x29/0x01: [skip][the inventory slot][the equipped item], 211 bytes.
        case(
            S2C,
            "tcp:0x29:equip_item_result",
            B::sub(0x29, 0x01)
                .u8(0)
                .slot_info(0, 0, 18, 0, 0)
                .slot_info(146_110_047, 1, 6, 8488, 7)
                .done(),
            &[(2, 2), (3 + 24, 2), (3 + 104 + 24 + 2, 0xee)],
        ),
        // s2c 0x29/0x03: [the item back in the bag], 106 bytes.
        case(
            S2C,
            "tcp:0x29:unequip_item_result",
            B::sub(0x29, 0x03)
                .slot_info(146_110_047, 1, 18, 8488, 7)
                .done(),
            &[(2 + 24, 2), (2 + 24 + 2, 0xee)],
        ),
        case(
            C2S,
            "tcp:0x30:server_move_inventory_stack",
            B::op(0x30).i32(17).i32(18).done(),
            &[],
        ),
        case(S2C, "tcp:0x30:inventory_refresh", vec![0x30, 0x00], &[]),
        // s2c 0x30/0x01: [new][old] then both slots, 156 bytes.
        case(
            S2C,
            "tcp:0x30:inventory_move_stack_result",
            B::sub(0x30, 0x01)
                .i32(17)
                .i32(18)
                .move_slot(391_010_000, 101, 17, 9)
                .move_slot(0, 0, 18, 0)
                .done(),
            &[(14, 0xee), (10 + 33, 2), (10 + 73 + 4, 0xee)],
        ),
        // [slot][durability][slot type 2]: the weapon after a hit.
        case(
            S2C,
            "tcp:0x34:item_durability_update_self",
            B::sub(0x34, 0x00).u8(6).i32(10_528).u8(2).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x81:magic_trigger_update_charge",
            B::sub(0x81, 0x03).i32(3).i32(2).done(),
            &[],
        ),
    ]
}

/// The records that left phase 3, each moved to phase 8 pending evidence (K121 U-1,
/// `docs/phase-3/row-triage.md`; K363 carried eleven of them on to phase 9, K366 (5), and K386
/// and K398 (1) sent them back as never sent: [`SENT_BACK_BY_K398`]): s2c 0x13/0x01 and 0x34/0x01 (Task 22: no official stream holds
/// one); s2c 0x07 `hp_set`/`mp_set` and s2c 0x15/0x01, 0x15/0x03 (Task 24: never captured, the
/// official server sends the own HP as s2c 0x15/0x02 and 0x08/0x00); s2c 0x84/0x02 (Task 29: never
/// captured, the official sit is carried by s2c 0x18); and the ten the final review moved (K171 (5),
/// `docs/phase-3/pending-rows.md`; s2c 0x16, the tenth, is a Phase 4 row since Task 23, s2c 0x25/0x02 since Task 38c): s2c 0x25 sub 3
/// (never captured, G-P3-87), s2c 0x81 subs 1, 2 and 4 (never captured, G-P3-85) and the four s2c
/// 0x84 HP and MP records (never captured; a monster's HP travels as its UDP `hp`, G-P3-47). Their
/// codecs still round-trip and refuse a cut, a trailing byte and a broken byte.
fn moved_cases() -> Vec<Case> {
    use Dir::S2C;
    let monster = 0x0000_018c_u64;
    let skill_i = 30_156_912_i32;
    let mut out = vec![
        case(S2C, "tcp:0x13:char_state_full_init", full_init(), &[]),
        case(
            S2C,
            "tcp:0x34:item_durability_update_actor",
            B::sub(0x34, 0x01).u64(0x18c).u8(6).i32(10_528).u8(2).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x07:hp_set",
            B::sub(0x07, 0x00).u32(2989).u32(4154).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x07:mp_set",
            B::sub(0x07, 0x01).u32(860).u32(3336).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x15:name_message_hp_1",
            B::sub(0x15, 0x01)
                .u8(1)
                .i32(-566)
                .text("Stalker")
                .u8(0)
                .u8(0)
                .u64(monster)
                .u32(2330)
                .done(),
            &[(7, 0xff)],
        ),
        case(
            S2C,
            "tcp:0x15:name_message_mp",
            B::sub(0x15, 0x03)
                .u8(0)
                .i32(800)
                .text("Chicken")
                .u8(0)
                .u64(monster)
                .u32(1828)
                .done(),
            &[(7, 0xff)],
        ),
        // [actor][registry][PlayerResHpType 1 sitting].
        case(
            S2C,
            "tcp:0x84:actor_res_hp_type_update",
            B::sub(0x84, 0x02).u64(0x5000_0001).u8(0).u8(1).done(),
            // 25: the first value beyond PlayerResHpType's _MAX 24 of client 17.0.1 (catalog/enums/rise/character.toml)
            &[(10, BAD_REGISTRY), (11, 25)],
        ),
        case(
            S2C,
            "tcp:0x25:magic_type3_stun_time_damage_actor",
            B::sub(0x25, 0x03).u64(monster).u8(1).i32(skill_i).done(),
            &[(10, BAD_REGISTRY)],
        ),
        case(
            S2C,
            "tcp:0x81:magic_trigger_update_base",
            B::sub(0x81, 0x01).i32(3).done(),
            &[],
        ),
        case(
            S2C,
            "tcp:0x81:magic_trigger_clear",
            B::sub(0x81, 0x02).u8(1).i32(skill_i).text("Caster").done(),
            &[(7, 0xff)],
        ),
        case(
            S2C,
            "tcp:0x81:magic_trigger_execute",
            B::sub(0x81, 0x04).u8(1).i32(3).text("Target").done(),
            // 2: the execution type, 0xff no value of EMagicTriggerExecutionTypes (P11-061, RE dc1bf1758).
            &[(2, 0xff), (7, 0xff)],
        ),
    ];
    for (sub, record) in [
        (0x00, "tcp:0x84:actor_hp_update"),
        (0x01, "tcp:0x84:actor_hp_update_alt"),
        (0x03, "tcp:0x84:actor_mp_update"),
        (0x04, "tcp:0x84:actor_mp_update_alt"),
    ] {
        out.push(case(
            S2C,
            record,
            B::sub(0x84, sub)
                .u64(monster)
                .u8(1)
                .i32(16_480)
                .i32(15_000)
                .done(),
            &[(10, BAD_REGISTRY)],
        ));
    }
    out
}

/// The moved records that K363 carried on from phase 8 to phase 9 (K366 (5)): the official server
/// sends them; Phase 9 researches and builds them (`docs/superpowers/plans/2026-12-22-phase-8-hardening.md`,
/// "Carried to Phase 9").
/// K386 closed the five 0x84 records of the list as never sent and put them back in phase 8, and K398 (1)
/// closed the six left (never in the six official sessions of 2026-12-22 to 2026-12-26 nor in the 15
/// before, although their trigger happened there): each is a phase 8 row again with its `never_sent`
/// decision (the matrix audit M2, 2026-12-28).
const SENT_BACK_BY_K398: [&str; 6] = [
    "tcp:0x13:char_state_full_init",
    "tcp:0x34:item_durability_update_actor",
    "tcp:0x07:hp_set",
    "tcp:0x07:mp_set",
    "tcp:0x15:name_message_hp_1",
    "tcp:0x15:name_message_mp",
];

/// The moved records K383 carried to phase 9, open at the close of phase 8 (P9-533): the stun damage
/// and the three magic trigger records.
const K383_CARRIED: [&str; 4] = [
    "tcp:0x25:magic_type3_stun_time_damage_actor",
    "tcp:0x81:magic_trigger_clear",
    "tcp:0x81:magic_trigger_execute",
    "tcp:0x81:magic_trigger_update_base",
];

/// The K383 rows K408 (2) moved on to phase 11 at the close of Phase 9: still not implemented and tested.
const MOVED_TO_PHASE_ELEVEN: [&str; 2] = [
    "tcp:0x81:magic_trigger_clear",
    "tcp:0x81:magic_trigger_execute",
];

#[test]
fn the_moved_records_roundtrip() {
    let mut moved = BTreeSet::new();
    let mut sent_back = 0;
    let mut k383 = 0;
    for c in moved_cases() {
        check(&c);
        // The record is a phase 8 row now (the move of its `phase` in the catalog, or K398's never
        // sent), or a phase 9 row when K383 carried it on.
        let want = if SENT_BACK_BY_K398.contains(&c.record) {
            let row = ro_protocol::refusal::never_sent()
                .iter()
                .find(|n| n.record == c.record)
                .unwrap_or_else(|| panic!("{}: not in the never_sent table", c.record));
            assert_eq!(row.decision, "K398", "{}", c.record);
            sent_back += 1;
            8
        } else if K383_CARRIED.contains(&c.record) {
            k383 += 1;
            if MOVED_TO_PHASE_ELEVEN.contains(&c.record) {
                11
            } else {
                9
            }
        } else {
            8
        };
        assert_eq!(
            matrix::record(c.record).map(|r| r.phase),
            Some(want),
            "{}",
            c.record
        );
        moved.insert(c.record);
    }
    // Vacuum guard: the seven records Tasks 22, 24 and 29 moved and eight of the final review's ten ran
    // (s2c 0x16 and 0x25/0x02 went on to phase 4: `the_records_taken_back_to_phase_four_roundtrip`);
    // K363 carried eleven of them on to phase 9, K386 put the five 0x84 records back in phase 8 and
    // K398 (1) the six others.
    assert_eq!(moved.len(), 15, "{moved:?}");
    assert_eq!(sent_back, SENT_BACK_BY_K398.len());
    assert_eq!(k383, K383_CARRIED.len());
}

/// The records Phase 4 took back from phase 8: the released skill lock (s2c 0x16) and the owner's stealth
/// notice (s2c 0x10) by Task 23, the stun of a player (s2c 0x25/0x02) by Task 38c.
#[test]
fn the_records_taken_back_to_phase_four_roundtrip() {
    let released = case(
        Dir::S2C,
        "tcp:0x16:skill_lock_removed_broadcast",
        B::op(0x16).u64(0x5000_0001).u8(0).u32(30_156_912).done(),
        &[(9, BAD_REGISTRY)],
    );
    let notice = case(
        Dir::S2C,
        "tcp:0x10:stealth_skill_notice",
        B::op(0x10).u8(1).u32(30_161_082).done(),
        &[(1, 4)],
    );
    let stunned = case(
        Dir::S2C,
        "tcp:0x25:magic_type3_stun_actor",
        B::sub(0x25, 0x02)
            .u64(0x5000_0001)
            .u8(0)
            .i32(30_161_097)
            .done(),
        &[(10, BAD_REGISTRY)],
    );
    let mut refused = 0;
    for c in [released, notice, stunned] {
        refused += check(&c);
        assert_eq!(
            matrix::record(c.record).map(|r| r.phase),
            Some(4),
            "{}",
            c.record
        );
    }
    assert_eq!(refused, 3, "vacuum guard");
}

/// s2c 0x13/0x01: six totals, five base stats with their item and skill bonus, 13 resistances
/// and weapon masteries, 19 percentages, bonuses and the gear score (199 bytes).
fn full_init() -> Vec<u8> {
    let mut b = B::sub(0x13, 0x01)
        .u32(1332)
        .u32(341)
        .u32(3000)
        .u32(250)
        .u32(4154)
        .u32(3336);
    for (base, item) in [(255, 45), (152, 56), (55, 0), (75, 8), (50, 0)] {
        b = b.u8(base).u32(item).u32(0);
    }
    for v in 0..13u32 {
        b = b.u32(v);
    }
    for v in 0..18u32 {
        b = b.u32(100 + v);
    }
    b.u32(1989).done()
}

fn decode(dir: Dir, bytes: &[u8]) -> TcpMessage {
    decode_tcp(dir, bytes).unwrap_or_else(|e| panic!("{bytes:02x?}: {e}"))
}

fn record_of(msg: &TcpMessage) -> &'static str {
    matrix::tcp_record(msg)
        .expect("every record is a matrix row")
        .id
}

/// The checks of one case: it decodes as its record and encodes back to the same bytes; every
/// truncation, a trailing byte and each of its single-byte changes are errors, never panics.
/// Returns the number of single-byte refusals that ran.
fn check(c: &Case) -> usize {
    let msg = decode(c.dir, &c.bytes);
    assert_eq!(record_of(&msg), c.record, "{:02x?}", c.bytes);
    let mut back = Vec::new();
    msg.encode(&mut back).unwrap();
    assert_eq!(back, c.bytes, "{}", c.record);
    for cut in 1..c.bytes.len() {
        assert!(
            decode_tcp(c.dir, &c.bytes[..cut]).is_err(),
            "{} cut at {cut}",
            c.record
        );
    }
    let mut trailing = c.bytes.clone();
    trailing.push(0);
    assert!(
        decode_tcp(c.dir, &trailing).is_err(),
        "{} trailing",
        c.record
    );
    // A bad enum value, a bool8 out of range, a broken constant.
    for (at, value) in &c.bad {
        let mut bad = c.bytes.clone();
        assert_ne!(bad[*at], *value, "{} offset {at}: no change", c.record);
        bad[*at] = *value;
        assert!(
            decode_tcp(c.dir, &bad).is_err(),
            "{} offset {at} = {value:#04x}",
            c.record
        );
    }
    c.bad.len()
}

#[test]
fn every_phase_three_record_roundtrips_and_refuses_malformed_input() {
    let mut tested = BTreeSet::new();
    let mut refused = 0;
    for c in cases() {
        refused += check(&c);
        tested.insert(c.record);
    }
    // Vacuum guard: the single-byte refusals ran (52 until the final review moved nine of them
    // with their records on to phase 8, K171 (5); they run in `the_moved_records_roundtrip`).
    assert!(refused >= 40, "{refused}");
    // Every Phase 3 TCP record of the matrix is a case here, but the one that waits (M16).
    let phase_three: BTreeSet<&str> = matrix::tcp_keys()
        .iter()
        .map(|(_, _, _, id)| *id)
        .filter(|id| matrix::record(id).is_some_and(|r| r.phase == 3))
        .filter(|id| !WAITING.contains(id))
        .collect();
    assert_eq!(tested, phase_three);
    // 43 since Task 22 moved `char_state_full_init` and `item_durability_update_actor` and Task 24
    // moved `hp_set`, `mp_set`, `name_message_hp_1` and `name_message_mp` to phase 8 (their own test
    // below); 42 since Task 29 moved `actor_res_hp_type_update`; 32 since the final review moved
    // s2c 0x16, the two s2c 0x25 stun records, three s2c 0x81 trigger records and four s2c 0x84
    // HP and MP records on to phase 8 pending evidence (K171 (5)).
    assert!(tested.len() >= 32, "{}", tested.len());
}

#[test]
fn the_basic_attack_request_names_its_target() {
    // R3-06 as revised on 2026-12-12: [0x06][0x01][registry u8 = 1][u64 target], 11 bytes.
    let bytes = B::op(0x06).u8(1).u8(1).u64(0x18c).done();
    assert_eq!(bytes.len(), 11);
    let TcpMessage::BasicAttackRequest(m) = decode(Dir::C2S, &bytes) else {
        panic!("not the basic-attack request");
    };
    assert_eq!(
        (m.request_flag, m.target_registry, m.target_actor_id),
        (1, ReplicationType::AiRep, 0x18c)
    );
    // The server's attack event of the same opcode stays its own record.
    let event = B::op(0x06).u8(1).u64(7).u8(1).u64(0x18c).u8(1).u8(1).done();
    assert!(matches!(
        decode(Dir::S2C, &event),
        TcpMessage::PlayerAttackEvent(_)
    ));
    assert!(decode_tcp(Dir::C2S, &event).is_err());
}

#[test]
fn the_state_flag_records_carry_their_value_and_the_sit_request_is_two() {
    for (flag, record) in [
        (0, "tcp:0x18:actor_state_flag_00"),
        (1, "tcp:0x18:actor_state_flag_01"),
        (2, "tcp:0x18:sit_down_request"),
        (3, "tcp:0x18:stand_up_request"),
    ] {
        assert_eq!(record_of(&decode(Dir::C2S, &[0x18, flag])), record);
    }
    assert!(matches!(
        decode(Dir::C2S, &[0x18, 0x02]),
        TcpMessage::SitDownRequest(_)
    ));
    // No other flag was captured: the client never sends one, and the decoder refuses it.
    for flag in 4..=u8::MAX {
        assert!(decode_tcp(Dir::C2S, &[0x18, flag]).is_err(), "{flag}");
    }
    // The broadcast copies the flag with the actor it belongs to.
    let TcpMessage::ActorStateFlagBroadcast(m) = decode(Dir::S2C, &B::op(0x18).u8(2).u64(9).done())
    else {
        panic!("not the broadcast");
    };
    assert_eq!((m.state_flag, m.actor_id), (2, 9));
}

#[test]
fn a_cast_carries_its_phase_and_the_form_of_its_mode() {
    // Mode 1: the target and the Location vector, zero for the captured priest skills; mode 2:
    // the location.
    let targeted = B::op(0x19)
        .u8(1)
        .u8(1)
        .u32(30_156_912)
        .u64(0x18c)
        .u8(1)
        .zeros(24)
        .done();
    assert_eq!(targeted.len(), 40);
    let TcpMessage::SkillCast(m) = decode(Dir::C2S, &targeted) else {
        panic!("not a cast");
    };
    assert_eq!(m.phase, MagicOpcodeBluePrint::MagicCasting);
    assert_eq!(m.cast_mode, MagicSendType::Target);
    assert_eq!(m.skill_id, 30_156_912);
    assert_eq!(
        (m.target_actor_id, m.target_registry),
        (Some(0x18c), Some(ReplicationType::AiRep))
    );
    assert_eq!(
        (m.target_pos_x, m.target_pos_y, m.target_pos_z),
        (None, None, None)
    );
    assert_eq!(
        (
            m.target_location_x,
            m.target_location_y,
            m.target_location_z
        ),
        (Some(0.0), Some(0.0), Some(0.0))
    );

    let located = B::op(0x19)
        .u8(3)
        .u8(2)
        .u32(30_156_665)
        .f64(0.0)
        .f64(0.0)
        .f64(0.0)
        .done();
    assert_eq!(located.len(), 31);
    let TcpMessage::SkillCast(m) = decode(Dir::C2S, &located) else {
        panic!("not a cast");
    };
    assert_eq!(m.phase, MagicOpcodeBluePrint::MagicEffecting);
    assert_eq!(m.cast_mode, MagicSendType::TargetLocation);
    assert_eq!((m.target_actor_id, m.target_registry), (None, None));
    assert_eq!(m.target_pos_x, Some(0.0));
    assert_eq!(m.target_location_x, None);

    // A mode 1 cast with the length of a mode 2 cast, and the reverse, are malformed.
    let mut short = located.clone();
    short[2] = 1;
    assert!(decode_tcp(Dir::C2S, &short).is_err());
    let mut long = targeted.clone();
    long[2] = 2;
    assert!(decode_tcp(Dir::C2S, &long).is_err());
}

/// E2E-A m-2: the mode 1 cast a rogue's Quick Shot (magic 30160188) sent to our local server on
/// 2026-12-16 (`logs/wire.log.2026-12-16`, refused then as a broken constant). Its 24 bytes after
/// the target are the Location vector, here the aimed world point; the frame decodes byte for byte
/// and encodes back unchanged. Local E2E data of our own server: no official session, no name.
#[test]
fn a_quick_shot_cast_carries_its_aimed_point() {
    let frame: [u8; 40] = [
        0x19, 0x01, 0x01, 0x3c, 0x35, 0xcc, 0x01, 0xcc, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01, 0x00, 0x00, 0x00, 0x60, 0xcf, 0xdb, 0x03, 0x41, 0x00, 0x00, 0x00, 0x00, 0xad, 0xae,
        0xd0, 0x40, 0x00, 0x00, 0x00, 0x00, 0x0d, 0xdb, 0x92, 0x40,
    ];
    let TcpMessage::SkillCast(m) = decode(Dir::C2S, &frame) else {
        panic!("not a cast");
    };
    assert_eq!(m.phase, MagicOpcodeBluePrint::MagicCasting);
    assert_eq!(m.cast_mode, MagicSendType::Target);
    assert_eq!(m.skill_id, 30_160_188);
    assert_eq!(
        (m.target_actor_id, m.target_registry),
        (Some(0x6cc), Some(ReplicationType::AiRep))
    );
    // The exact doubles of the frame (no tolerance, R-TEST-4): about (162681.92, 17082.70,
    // 1206.76) uu.
    assert_eq!(
        (
            m.target_location_x,
            m.target_location_y,
            m.target_location_z
        ),
        (
            Some(f64::from_bits(0x4103_dbcf_6000_0000)),
            Some(f64::from_bits(0x40d0_aead_0000_0000)),
            Some(f64::from_bits(0x4092_db0d_0000_0000)),
        )
    );
    assert_eq!(
        (m.target_pos_x, m.target_pos_y, m.target_pos_z),
        (None, None, None)
    );
    let mut back = Vec::new();
    TcpMessage::SkillCast(m).encode(&mut back).unwrap();
    assert_eq!(back, frame);
}

/// Review M-1, gap G-P3-32: what the decoder takes beyond the captured casts, pinned so that a
/// change is seen. Modes 3 and 4 were never captured and decode as the 7-byte form; every
/// `MagicOpcodeBluePrint` member is a phase; a mode 2 location may be any f64. The cast handler
/// (Task 25) refuses all three.
#[test]
fn the_cast_decoder_is_wider_than_the_captured_casts() {
    for mode in [3u8, 4] {
        let bytes = B::op(0x19).u8(1).u8(mode).u32(30_156_912).done();
        let TcpMessage::SkillCast(m) = decode(Dir::C2S, &bytes) else {
            panic!("not a cast");
        };
        assert_eq!(
            (m.target_actor_id, m.target_registry, m.target_pos_x),
            (None, None, None),
            "mode {mode}"
        );
        // A longer frame of these modes is refused (exact consumption).
        let mut longer = bytes.clone();
        longer.extend([0; 24]);
        assert!(decode_tcp(Dir::C2S, &longer).is_err(), "mode {mode}");
    }
    let casting = B::op(0x19)
        .u8(1)
        .u8(2)
        .u32(1)
        .f64(0.0)
        .f64(0.0)
        .f64(0.0)
        .done();
    for phase in [2u8, 4, 5, 6, 7, 8, 9, 10, 12, 13] {
        let mut other = casting.clone();
        other[1] = phase;
        assert!(decode_tcp(Dir::C2S, &other).is_ok(), "phase {phase}");
    }
    let nan = B::op(0x19)
        .u8(1)
        .u8(2)
        .u32(1)
        .f64(f64::NAN)
        .f64(f64::INFINITY)
        .f64(0.0)
        .done();
    let TcpMessage::SkillCast(m) = decode(Dir::C2S, &nan) else {
        panic!("not a cast");
    };
    assert!(m.target_pos_x.is_some_and(f64::is_nan));
    assert_eq!(m.target_pos_y, Some(f64::INFINITY));
    // The mode 1 Location vector likewise (E2E-A m-2): any f64 decodes, the handler refuses a
    // value that is not finite.
    let nan = B::op(0x19)
        .u8(1)
        .u8(1)
        .u32(1)
        .u64(0x18c)
        .u8(1)
        .f64(0.0)
        .f64(f64::NEG_INFINITY)
        .f64(f64::NAN)
        .done();
    let TcpMessage::SkillCast(m) = decode(Dir::C2S, &nan) else {
        panic!("not a cast");
    };
    assert_eq!(m.target_location_y, Some(f64::NEG_INFINITY));
    assert!(m.target_location_z.is_some_and(f64::is_nan));
}

#[test]
fn the_cast_phase_broadcast_carries_a_skill_and_the_phase() {
    let bytes = B::op(0x19)
        .u8(0)
        .u8(3)
        .u64(7)
        .u32(30_156_665)
        .f64(0.0)
        .f64(0.0)
        .f64(0.0)
        .u8(1)
        .u8(1)
        .u64(0x18c)
        .done();
    assert_eq!(bytes.len(), 49);
    let TcpMessage::SkillCastPhaseBroadcast(m) = decode(Dir::S2C, &bytes) else {
        panic!("not the cast phase broadcast");
    };
    assert_eq!(m.actor_type, ReplicationType::PlayerRep);
    assert_eq!(m.phase, MagicOpcodeBluePrint::MagicEffecting);
    assert_eq!((m.caster_actor_id, m.skill_id), (7, 30_156_665));
    assert_eq!(m.secondary_target_actor_id, Some(0x18c));
}

#[test]
fn the_skill_result_carries_the_failure_reason() {
    let TcpMessage::MagicAttackResult(m) = decode(Dir::S2C, &[0x20, 0, 1, 0x70, 0x28, 0xcc, 0x01])
    else {
        panic!("not the result");
    };
    assert!(!m.is_success);
    assert_eq!(m.failed_type, SkillFailedType::RangeFailed);
    assert_eq!(m.skill_no, 0x01cc_2870);
}

#[test]
fn a_name_message_carries_the_signed_change() {
    // A hit of 566 on a monster left at 2330 HP (official session 2026-12-12 section 2 shape).
    let bytes = B::sub(0x15, 0x02)
        .u8(1)
        .i32(-566)
        .text("Stalker")
        .u8(0)
        .u8(0)
        .u64(0x18c)
        .u32(2330)
        .done();
    let TcpMessage::NameMessageHp2(m) = decode(Dir::S2C, &bytes) else {
        panic!("not the name message");
    };
    assert_eq!((m.attached_value, m.hp), (-566, 2330));
}
