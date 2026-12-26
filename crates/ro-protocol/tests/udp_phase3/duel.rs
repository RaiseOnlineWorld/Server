//! The duel RPCs and the anger gauge (Phase 7 Tasks 19 and 20, `docs/phase-7/re-duel.md`). None was
//! captured, so there is no byte golden; the values are constructed (R-PROTO-9).

use super::*;

/// Each row round trips; every shorter prefix and a `DualWinnerMode` outside the enum are refused. The
/// three guessed bytes are 8 bits: their native parameters name no enum.
// covers: rpc:MMOPlayerController_C.ClinetCommandModeCancel rpc:MMOPlayerController_C.ClinetCommandModeIsAgree
// covers: rpc:MMOPlayerController_C.ClinetCommandModeStart rpc:MMOPlayerController_C.ClinetCommandStop
// covers: rpc:MMOPlayerController_C.ClinetPvPCommandModeStartBeginUI rpc:MMOPlayerController_C.ClinetPvPCommandModeStartUI
// covers: rpc:MMOPlayerController_C.ClinetSendMessageType rpc:MMOPlayerController_C.ServerCommandModeAccept
// covers: rpc:MMOPlayerController_C.ServerCommandModeCancel rpc:MMOPlayerController_C.ServerCommandModeIsAgree
// covers: rpc:MMOPlayerController_C.ServerCommandModePvpTradeOkey rpc:MMOPlayerController_C.ServerCommandModePvpTradeReady
// covers: rpc:ModularPlayerCharacter_C.MulticatCommandModeStop rpc:ModularPlayerCharacter_C.ClinetUpdateAngerGauge
#[test]
fn the_duel_rows_round_trip() {
    use mmo_player_controller_c as pc;
    use modular_player_character_c as pawn;
    let mode = [W::Send, W::Enum(2, 2, Some(3))];
    let cases = [
        case!(pc::ClinetCommandModeCancelParams, []),
        case!(
            pc::ClinetCommandModeIsAgreeParams,
            [W::Send, W::Obj(77), W::Send, W::Str("Asker")]
        ),
        case!(
            pc::ClinetCommandModeStartParams,
            [
                W::Send,
                W::Obj(77),
                W::Send,
                W::F64(-103_610.5),
                W::F64(-2_891.0),
                W::F64(-56.25),
            ]
        ),
        case!(pc::ClinetCommandStopParams, []),
        case!(
            pc::ClinetPvPCommandModeStartBeginUiParams,
            [W::Send, W::Obj(77)]
        ),
        case!(
            pc::ClinetPvPCommandModeStartUiParams,
            [W::Send, W::Int(5, 8)]
        ),
        case!(
            pc::ClinetSendMessageTypeParams,
            [W::Send, W::Int(1, 8), W::Send, W::Int(8, 8)]
        ),
        case!(pc::ServerCommandModeAcceptParams, [W::Send, W::Obj(78)]),
        case!(pc::ServerCommandModeCancelParams, []),
        case!(pc::ServerCommandModeIsAgreeParams, [W::Send, W::Obj(78)]),
        case!(
            pc::ServerCommandModePvpTradeOkeyParams,
            [
                W::Send,
                W::Int(0xFFFF_FFFF, 32),
                W::Send,
                W::Int(1_000_000, 64),
            ]
        ),
        case!(pc::ServerCommandModePvpTradeReadyParams, []),
        case!(
            pawn::MulticatCommandModeStopParams,
            [W::Send, W::Obj(77), W::Send, W::Obj(78), mode[0], mode[1]]
        ),
        case!(pawn::ClinetUpdateAngerGaugeParams, [W::Send, W::Int(5, 8)]),
    ];
    let mut refused_enums = 0;
    for case in &cases {
        let id = format!("rpc:{}.{}", case.class, case.name);
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(r.position(), n, "{id}: bits left");
        let m = back.num_bits();
        assert_eq!(bits_of(&back.finish(false), m), bits_of(&bytes, n), "{id}");
        for k in 0..n {
            assert!(
                (case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err(),
                "{id}: {k} bits"
            );
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, bits, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, bits, None);
                let (bytes, n) = write(&spec);
                assert!(
                    matches!(
                        (case.roundtrip)(&mut BitReader::new(&bytes, n)),
                        Err(DecodeError::InvalidEnum { .. })
                    ),
                    "{id}"
                );
                refused_enums += 1;
            }
        }
        let row = matrix::record(&id).unwrap();
        assert_ne!(row.impl_state, matrix::Impl::None, "{id}");
    }
    assert_eq!(refused_enums, 1, "vacuum guard");
}
