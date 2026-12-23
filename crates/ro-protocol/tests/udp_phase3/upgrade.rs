//! The parameter blocks of the upgrade RPCs (Phase 4 Task 11b): each round trips, every shorter prefix
//! and every enum value outside its enum are refused, and each is an implemented phase 4 row. The wire
//! form is written from the catalog types; `ShowAnvilFx` also has its captured bytes
//! (`ro-game::upgrade`).

use super::*;

/// The slots `1, 2, 31` as a byte array.
const LAID: [W; 5] = [
    W::Send,
    W::Int(3, 16),
    W::Int(1, 8),
    W::Int(2, 8),
    W::Int(31, 8),
];
/// An item number.
const ITEM: W = W::Int(201_004_007, 32);

/// `ItemRuinSlot`: four closed runes, the second with the value 7.
fn runes() -> Vec<W> {
    let mut spec = vec![W::Send];
    for value in [0, 7, 0, 0] {
        spec.extend([
            W::Bool(false),
            W::Bool(true),
            W::Enum(1, 6, Some(45)),
            W::Int(value, 32),
            W::Enum(1, 3, None),
            W::Enum(1, 2, None),
            W::Int(0, 32),
        ]);
    }
    spec
}

fn upgrade_cases() -> Vec<Case> {
    use modular_player_character_c as pawn;
    use social_system_component_c as social;

    let with = |mut case: Case, parts: &[&[W]]| {
        case.spec = parts.concat();
        case
    };
    let byte = |value| [W::Send, W::Int(value, 8)];
    let int = |value| [W::Send, W::Int(value, 32)];
    let item = [W::Send, ITEM];
    // `EUpgradeRequestType`, `EGameUpgradeErrorCodes` and `SpinBoardPriceType` with a code of their
    // width that names no variant.
    let kind = [W::Send, W::Enum(2, 2, None)];
    let code = [W::Send, W::Enum(13, 4, Some(15))];
    let currency = [W::Send, W::Enum(1, 3, Some(7))];
    let anvil = [W::Send, W::Obj(1477)];
    let runes = runes();
    vec![
        with(
            case!(pawn::ServerUprageItemBpParams, []),
            &[
                &byte(1),
                &byte(4),
                &LAID,
                &anvil,
                &currency,
                &int(50_000_000),
                &[W::Send, W::F64(0.5)],
            ],
        ),
        with(
            case!(pawn::ServerJewelryUpgradeRequestParams, []),
            &[&kind, &byte(4), &item, &LAID, &LAID],
        ),
        with(
            case!(pawn::ServerRewindableUpgradeRequestParams, []),
            &[&kind, &byte(4), &item, &LAID, &anvil],
        ),
        with(
            case!(pawn::ClientUpgradeResultCallbackParams, []),
            &[&item, &code, &runes],
        ),
        with(
            case!(pawn::ClinetUprageItemSonucParams, []),
            &[&[W::Bool(true)], &byte(4), &item, &LAID, &runes, &byte(1)],
        ),
        with(
            case!(pawn::ClinetUprageItemPreviewParams, []),
            &[&item, &runes],
        ),
        with(case!(pawn::ClinetUprageErrorParams, []), &[&byte(4)]),
        with(case!(pawn::ShowAnvilFxParams, []), &[&anvil, &byte(1)]),
        with(
            case!(pawn::ClientJewelryUpgradeResultParams, []),
            &[&kind, &byte(4), &code, &item, &int(8_700)],
        ),
        with(
            case!(pawn::ClientRewindableUpgradeResultParams, []),
            &[&kind, &byte(4), &code, &item, &item],
        ),
        with(
            case!(social::GetUpgradeRequiredDatasServerParams, []),
            &[&item, &int(379_221_000), &[W::Bool(true)]],
        ),
        with(
            case!(social::ClientResultUpgradeRequiredDatasParams, []),
            &[
                &[W::Bool(true), W::Bool(false), W::Send, W::Int(1, 16)],
                &[
                    W::Int(379_221_000, 32),
                    W::Int(370_014_000, 32),
                    W::Int(2, 32),
                    W::Int(0, 32),
                    W::Int(0, 32),
                    W::Int(40_000, 32),
                    ITEM,
                ],
            ],
        ),
    ]
}

#[test]
fn the_upgrade_rows_round_trip() {
    let mut checked = 0;
    let mut refused_enums = 0;
    for case in upgrade_cases() {
        let name = format!("{}.{}", case.class, case.name);
        let (bytes, n) = write(&case.spec);
        let mut r = BitReader::new(&bytes, n);
        let back = (case.roundtrip)(&mut r).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(r.position(), n, "{name}: bits left");
        let m = back.num_bits();
        assert_eq!(
            bits_of(&back.finish(false), m),
            bits_of(&bytes, n),
            "{name}"
        );
        for k in 0..n {
            assert!(
                (case.roundtrip)(&mut BitReader::new(&bytes, k)).is_err(),
                "{name}: the first {k} bits decode"
            );
        }
        for (at, piece) in case.spec.iter().enumerate() {
            if let W::Enum(_, width, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, width, None);
                let (bytes, n) = write(&spec);
                let result = (case.roundtrip)(&mut BitReader::new(&bytes, n));
                assert!(
                    matches!(result, Err(DecodeError::InvalidEnum { .. })),
                    "{name}: code {bad} decodes"
                );
                refused_enums += 1;
            }
        }
        let record = matrix::record(&format!("rpc:{name}")).unwrap();
        assert_eq!(record.phase, 4, "{name}");
        checked += 1;
    }
    assert_eq!((checked, refused_enums), (12, 16), "vacuum guard");
}
