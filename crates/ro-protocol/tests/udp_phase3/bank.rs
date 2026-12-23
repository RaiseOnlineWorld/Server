//! The bank RPCs (Phase 4 Task 8): `ServerBankaIslem`, `SendClinetBankaIslem`, `BankaGoldIslemServer`
//! and `BankaGoldIslemClinet`. None was captured, so there is no byte golden.

use super::*;

/// One `InventorySlotInfo` with four rune slots.
fn slot_info() -> Vec<W> {
    let mut out = vec![W::Send];
    out.extend([W::Int(123_456, 32); 6]);
    for _ in 0..4 {
        out.extend([
            W::Bool(true),
            W::Bool(true),
            W::Enum(1, 6, Some(45)),
            W::Int(123_456, 32),
            W::Enum(1, 3, None),
            W::Enum(1, 2, None),
            W::Int(123_456, 32),
        ]);
    }
    out.extend([W::Int(5_000_000_000, 64), W::Int(0x5A, 8)]);
    out
}

/// Each bank row round trips, every shorter prefix and an operation outside `EBankaServer` are
/// refused, and each is an implemented phase 4 row.
// covers: rpc:ModularPlayerCharacter_C.ServerBankaIslem rpc:ModularPlayerCharacter_C.SendClinetBankaIslem
// covers: rpc:ModularPlayerCharacter_C.BankaGoldIslemServer rpc:ModularPlayerCharacter_C.BankaGoldIslemClinet
#[test]
fn the_bank_rows_round_trip() {
    const OPERATION: [W; 6] = [
        W::Send,
        W::Enum(2, 2, Some(3)),
        W::Send,
        W::Int(159, 32),
        W::Send,
        W::Int(31, 32),
    ];
    let gold = [W::Send, W::Int(2, 8), W::Send, W::Int(2_100_000_000, 64)];
    let mut cases = [
        case!(modular_player_character_c::ServerBankaIslemParams, []),
        case!(modular_player_character_c::SendClinetBankaIslemParams, []),
        case!(modular_player_character_c::BankaGoldIslemServerParams, []),
        case!(modular_player_character_c::BankaGoldIslemClinetParams, []),
    ];
    cases[0].spec = [W::Send, W::Obj(53)]
        .into_iter()
        .chain(OPERATION)
        .chain([W::Send, W::Int(9999, 32)])
        .collect();
    cases[1].spec = OPERATION
        .into_iter()
        .chain(slot_info())
        .chain(slot_info())
        .collect();
    cases[2].spec = gold.into_iter().chain([W::Send, W::Obj(53)]).collect();
    cases[3].spec = gold.into_iter().chain([W::Send, W::Int(1, 64)]).collect();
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
            assert!((case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err());
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, 2, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, 2, None);
                let (bytes, n) = write(&spec);
                let result = (case.roundtrip)(&mut BitReader::new(&bytes, n));
                assert!(
                    matches!(result, Err(DecodeError::InvalidEnum { .. })),
                    "{id}"
                );
                refused_enums += 1;
            }
        }
        let row = matrix::record(&id).unwrap();
        assert_eq!(row.phase, 4, "{id}");
        assert_ne!(row.impl_state, matrix::Impl::None, "{id}");
    }
    assert_eq!(refused_enums, 2, "vacuum guard");
}
