//! Enums, constants, facts and the build.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_protocol::enums::{ENetRole, EResult, ESigned, Eclanyetki};

#[test]
fn enums_convert_from_and_to_every_wire_type_they_use() {
    assert_eq!(ENetRole::try_from(3u8), Ok(ENetRole::RoleAuthority));
    assert_eq!(ENetRole::try_from(4u8), Err(4));
    assert_eq!(ENetRole::try_from(2i32), Ok(ENetRole::RoleAutonomousProxy));
    assert_eq!(ENetRole::try_from(1u64), Ok(ENetRole::RoleSimulatedProxy));
    assert_eq!(u64::from(ENetRole::RoleAuthority), 3);
    assert_eq!(ESigned::try_from(-1i8), Ok(ESigned::Minus));
    assert_eq!(i8::from(ESigned::Minus), -1);
    assert_eq!(
        Eclanyetki::try_from(4u8),
        Err(4),
        "the _MAX entry is no value"
    );
    assert_eq!(Eclanyetki::try_from(3i32), Ok(Eclanyetki::None));
}

#[test]
fn a_second_name_for_a_value_is_an_associated_constant() {
    assert_eq!(EResult::SUCCESS, EResult::Ok);
    assert_eq!(EResult::try_from(0u16), Ok(EResult::Ok));
    assert_eq!(EResult::try_from(2u16), Err(2));
}

#[test]
fn constants_facts_and_the_build() {
    assert_eq!(ro_protocol::CLIENT_BUILD, "2026-12-04");
    assert_eq!(ro_protocol::facts::TCP_ZLIB_LEVEL, 6);
    assert_eq!(ro_protocol::facts::TCP_FRAME_STX, 0x7419);
    assert_eq!(ro_protocol::facts::TCP_ZLIB_MODE, "compress2-oneshot");
    assert_eq!(ro_protocol::constants::LARGEST_U64, u64::MAX);
    assert_eq!(ro_protocol::constants::SMALLEST_I64, i64::MIN);
    assert_eq!(ro_protocol::constants::PLATFORM_NAME, "EOS");
}
