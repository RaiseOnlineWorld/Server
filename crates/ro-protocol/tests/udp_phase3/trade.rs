//! The player trade RPCs (Phase 4 Task 10, `docs/phase-4/re-player-trade.md`). None was captured with a
//! partner, so there is no byte golden; the values are constructed (R-PROTO-9).

use super::*;

/// One `InventorySlotInfo` with a send bit (a parameter) or without (an array element).
fn slot(sent: bool) -> Vec<W> {
    let mut out = Vec::new();
    if sent {
        out.push(W::Send);
    }
    out.extend([W::Int(42, 32); 6]);
    for _ in 0..4 {
        out.extend([
            W::Bool(false),
            W::Bool(true),
            W::Enum(1, 6, Some(45)),
            W::Int(7, 32),
            W::Enum(1, 3, None),
            W::Enum(1, 2, None),
            W::Int(9, 32),
        ]);
    }
    out.extend([W::Int(5_000_000_001, 64), W::Int(0x10, 8)]);
    out
}

/// `ETradeType` (3 bits): Normal, and a code outside the enum.
const KIND: [W; 2] = [W::Send, W::Enum(0, 3, Some(5))];

/// Each trade row round trips, every shorter prefix and a trade kind outside `ETradeType` are refused,
/// and each is an implemented phase 4 row.
// covers: rpc:ModularPlayerCharacter_C.ClinetTradeBaslatilmadi rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesOwner
// covers: rpc:ModularPlayerCharacter_C.ClinetTradeItemSuccesTarget rpc:ModularPlayerCharacter_C.ClinetTradeItemlerVerildi
// covers: rpc:ModularPlayerCharacter_C.ExchangeAgreeTradeClinetSend rpc:ModularPlayerCharacter_C.ExchangeCancelClinetSend
// covers: rpc:ModularPlayerCharacter_C.ExchangeDecideClinetSend rpc:ModularPlayerCharacter_C.SendServerTradeBLock
// covers: rpc:ModularPlayerCharacter_C.SendServerTradeTarget rpc:ModularPlayerCharacter_C.ServerTradeAgree
// covers: rpc:ModularPlayerCharacter_C.ServerTradeCancel rpc:ModularPlayerCharacter_C.ServerTradeCancelWait
// covers: rpc:ModularPlayerCharacter_C.ServerTradeDecide rpc:ModularPlayerCharacter_C.ServerTradeGold
// covers: rpc:ModularPlayerCharacter_C.ServerTradeItem rpc:ModularPlayerCharacter_C.ServerTradeItemFailedClinet
// covers: rpc:ModularPlayerCharacter_C.TradeKabulPencere rpc:ModularPlayerCharacter_C.TradeRecvGoldChangeSuccesClinet
#[test]
fn the_trade_rows_round_trip() {
    use modular_player_character_c as m;
    let int = |v: u64, bits: u32| [W::Send, W::Int(v, bits)];
    let cat = |parts: Vec<Vec<W>>| parts.into_iter().flatten().collect::<Vec<W>>();
    let mut cases = [
        case!(m::ClinetTradeBaslatilmadiParams, []),
        case!(m::ClinetTradeItemSuccesOwnerParams, []),
        case!(m::ClinetTradeItemSuccesTargetParams, []),
        case!(m::ClinetTradeItemlerVerildiParams, []),
        case!(m::ExchangeAgreeTradeClinetSendParams, []),
        case!(m::ExchangeCancelClinetSendParams, []),
        case!(m::ExchangeDecideClinetSendParams, []),
        case!(m::SendServerTradeBLockParams, [W::Bool(true)]),
        case!(m::SendServerTradeTargetParams, []),
        case!(m::ServerTradeAgreeParams, []),
        case!(m::ServerTradeCancelParams, []),
        case!(m::ServerTradeCancelWaitParams, []),
        case!(m::ServerTradeDecideParams, []),
        case!(m::ServerTradeGoldParams, []),
        case!(m::ServerTradeItemParams, []),
        case!(m::ServerTradeItemFailedClinetParams, []),
        case!(m::TradeKabulPencereParams, []),
        case!(m::TradeRecvGoldChangeSuccesClinetParams, []),
    ];
    cases[1].spec = cat(vec![slot(true), slot(true)]);
    cases[2].spec = slot(true);
    cases[3].spec = cat(vec![
        vec![W::Bool(false), W::Send, W::Int(2, 16)],
        slot(false),
        slot(false),
    ]);
    cases[4].spec = cat(vec![
        vec![W::Send, W::Obj(77)],
        KIND.to_vec(),
        int(12, 32).to_vec(),
        int(350, 32).to_vec(),
        int(900, 32).to_vec(),
        int(1, 8).to_vec(),
        int(0, 8).to_vec(),
    ]);
    cases[5].spec = int(3, 8).to_vec();
    cases[6].spec = cat(vec![int(2, 8).to_vec(), KIND.to_vec()]);
    cases[8].spec = cat(vec![vec![W::Send, W::Obj(78)], KIND.to_vec()]);
    cases[9].spec = KIND.to_vec();
    cases[12].spec = cat(vec![KIND.to_vec(), int(2, 32).to_vec()]);
    cases[13].spec = int(2_000_000_000_000, 64).to_vec();
    cases[14].spec = cat(vec![int(5, 32).to_vec(), int(9999, 32).to_vec()]);
    cases[16].spec = cat(vec![vec![W::Send, W::Obj(79)], KIND.to_vec()]);
    cases[17].spec = cat(vec![int(2, 8).to_vec(), int(1_500, 64).to_vec()]);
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
            if let W::Enum(_, 3, Some(bad)) = *piece {
                let mut spec = case.spec.clone();
                spec[at] = W::Enum(bad, 3, None);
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
    assert_eq!(refused_enums, 6, "vacuum guard");
}
