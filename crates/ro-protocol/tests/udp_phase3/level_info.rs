//! P9-157 / P9-158 (`docs/phase-9/re-p9-157-158-level-info-skillpoint.md`): the parameter shapes of
//! `ClinetSendPlayerLevel`, `SendMyInfo` and `SendSkillPoint` as the client's handlers decode them
//! (catalog net-field tables). Each block is built from typed values and must encode to the bits the
//! shape gives, field by field, in the client's order (R-PROTO-9: constructed values).

use super::*;

/// The raw encoding of a parameter block, as `write` gives a spec: its bytes and its bit count.
fn encoded(encode: impl FnOnce(&mut BitWriter) -> Result<(), EncodeError>) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    encode(&mut w).expect("a constructed value encodes");
    let n = w.num_bits();
    (w.finish(false), n)
}

/// P9-157: `MMOPlayerState_C.ClinetSendPlayerLevel(ID: i32, NewPlayerLvel: u8, NewPlayerAwakeLvel: u8)`.
#[test]
fn clinet_send_player_level_is_an_i32_id_then_the_level_and_the_awake_level_as_bytes() {
    let value = mmo_player_state_c::ClinetSendPlayerLevelParams {
        id: Some(7_i32),
        new_player_lvel: Some(60_u8),
        new_player_awake_lvel: Some(3_u8),
    };
    let expected = write(&[
        W::Send,
        W::Int(7, 32),
        W::Send,
        W::Int(60, 8),
        W::Send,
        W::Int(3, 8),
    ]);
    assert_eq!(encoded(|w| value.encode(w)), expected);
    assert_eq!(expected.1, 3 + 32 + 8 + 8, "vacuum guard: the three fields");
}

/// P9-158: `ModularPlayerCharacter_C.SendMyInfo(StatSta, StatStr, StatCha, StatDex, StatInt: u8,
/// exp, MaxExp: FString, StatPoint: i32)`: the five base stats as bytes, the experience and its
/// maximum as strings, the free stat points as an `i32`.
#[test]
fn send_my_info_is_five_stat_bytes_two_experience_strings_and_the_stat_points_as_i32() {
    let value = modular_player_character_c::SendMyInfoParams {
        stat_sta: Some(60_u8),
        stat_str: Some(70_u8),
        stat_cha: Some(15_u8),
        stat_dex: Some(30_u8),
        stat_int: Some(20_u8),
        exp: Some(FString::new("12345")),
        max_exp: Some(FString::new("99999")),
        stat_point: Some(3_i32),
    };
    let expected = write(&[
        W::Send,
        W::Int(60, 8),
        W::Send,
        W::Int(70, 8),
        W::Send,
        W::Int(15, 8),
        W::Send,
        W::Int(30, 8),
        W::Send,
        W::Int(20, 8),
        W::Send,
        W::Str("12345"),
        W::Send,
        W::Str("99999"),
        W::Send,
        W::Int(3, 32),
    ]);
    assert_eq!(encoded(|w| value.encode(w)), expected);
    assert!(
        expected.1 > 8 + 5 * 8 + 32,
        "vacuum guard: the eight fields"
    );
}

/// P9-158: `ModularPlayerCharacter_C.SendSkillPoint(SkillPoint: TArray<u8>, Class: u8)`: one byte
/// per skill category, then the class.
#[test]
fn send_skill_point_is_one_byte_per_category_then_the_class_byte() {
    let points: Vec<u8> = vec![5, 0, 12, 1];
    let value = modular_player_character_c::SendSkillPointParams {
        skill_point: Some(points.clone()),
        class: Some(1_u8),
    };
    let mut spec = vec![W::Send, W::Int(4, 16)];
    spec.extend(points.iter().map(|p| W::Int(u64::from(*p), 8)));
    spec.extend([W::Send, W::Int(1, 8)]);
    let expected = write(&spec);
    assert_eq!(encoded(|w| value.encode(w)), expected);
    assert_eq!(
        expected.1,
        1 + 16 + 4 * 8 + 1 + 8,
        "vacuum guard: four categories and the class"
    );
}
