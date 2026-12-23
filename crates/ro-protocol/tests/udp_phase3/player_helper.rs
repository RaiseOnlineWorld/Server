//! The parameter blocks of the player helper RPCs (Phase 4 Task 33) and its s2c 0x83. The captured
//! answers are written byte for byte in `ro-game::helper_golden`.

use super::*;
use ro_protocol::enums::FmmoPlayerHelperStartMode as Mode;
use ro_protocol::tcp::PlayerHelperStartResult;
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp};

fn helper_cases() -> Vec<Case> {
    use character_helper_component_c as helper;
    let mut status = vec![
        W::Send,
        W::Enum(2, 2, Some(3)),
        W::Send,
        W::Int(638_538_264_008_770_000, 64),
        W::Int(638_538_264_008_770_000, 64),
    ];
    status.extend([338, 0, 117, 455, 0, 0, 0, 0, 205].map(|value| W::Int(value, 32)));
    status.extend([W::Bool(false), W::Bool(false)]);
    let mut cases = vec![
        case!(helper::ClinetGetStatusParams, []),
        case!(helper::ServerGetStatusParams, [W::Bool(true)]),
        case!(helper::StartHelperServerParams, [W::Bool(true)]),
        case!(helper::SetParytTargetServerParams, [W::Send, W::Obj(53)]),
        case!(
            mmo_player_controller_c::ServerPlayerHelperUpdateParams,
            [W::Send, W::Int(31, 8)]
        ),
        case!(
            modular_player_character_c::ChangePlayerHelperParams,
            [W::Bool(true)]
        ),
    ];
    cases[0].spec = status;
    cases
}

/// Each row round trips, every shorter prefix and a mode outside its enum are refused, and each is an
/// implemented phase 4 row.
// covers: rpc:CharacterHelperComponent_C.ClinetGetStatus rpc:CharacterHelperComponent_C.ServerGetStatus
// covers: rpc:CharacterHelperComponent_C.StartHelperServer rpc:CharacterHelperComponent_C.SetParytTargetServer
// covers: rpc:MMOPlayerController_C.ServerPlayerHelperUpdate rpc:ModularPlayerCharacter_C.ChangePlayerHelper
#[test]
fn the_player_helper_rows_round_trip() {
    let mut refused_enums = 0;
    let cases = helper_cases();
    for case in &cases {
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r)
            .unwrap_or_else(|e| panic!("{}.{}: {e}", case.class, case.name));
        assert_eq!(r.position(), n, "{}.{}: bits left", case.class, case.name);
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n));
        for k in 0..n {
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, width, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, width, None);
                let (bytes, n) = write(&spec);
                let result = (case.roundtrip)(&mut BitReader::new(&bytes, n));
                assert!(matches!(result, Err(DecodeError::InvalidEnum { .. })));
                refused_enums += 1;
            }
        }
        let id = format!("rpc:{}.{}", case.class, case.name);
        assert_eq!(matrix::record(&id).map(|r| r.phase), Some(4), "{id}");
    }
    assert_eq!((cases.len(), refused_enums), (6, 1), "vacuum guard");
}

// covers: tcp:0x83:player_helper_start_result
#[test]
fn a_start_result_round_trips_and_a_malformed_one_is_refused() {
    let result = PlayerHelperStartResult {
        new_is_start: true,
        error_message: AnsiString::from_ascii("ab").unwrap(),
        mode: Mode::PremiumMode,
        free_begin: AnsiString::from_ascii("2024.06.12-22.00.00").unwrap(),
        premium_begin: AnsiString::from_ascii("2024.06.12-22.00.00").unwrap(),
        helper_free_current_minutes: 1,
        helper_free_limit: 2,
        helper_power_total_minutes: 3,
        helper_premium_current_minutes: 4,
        helper_premium_limit: 5,
        helper_premium_power_current_minutes: 6,
        helper_premium_power_limit: 7,
        helper_total_daily_minutes: 8,
        helper_total_minutes: 9,
        is_active: false,
        is_update: true,
    };
    let message = TcpMessage::PlayerHelperStartResult(result);
    let mut bytes = Vec::new();
    message.encode(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 87);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), message);
    for k in 1..bytes.len() {
        assert!(decode_tcp(Dir::S2C, &bytes[..k]).is_err(), "{k} bytes");
    }
    // The mode follows the opcode, the flag and the text.
    let mut wrong = bytes.clone();
    assert_eq!(wrong[6], 1);
    wrong[6] = 3;
    assert!(decode_tcp(Dir::S2C, &wrong).is_err());
    bytes.push(0);
    assert!(decode_tcp(Dir::S2C, &bytes).is_err(), "a byte too many");
}
