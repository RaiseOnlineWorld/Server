//! The parameter blocks of the item service RPCs (Phase 4 Task 11c). None was captured, so there is no
//! byte golden.

use super::*;

fn service_cases() -> Vec<Case> {
    use mmo_player_controller_c as pc;
    use social_system_component_c as social;

    let with = |mut case: Case, parts: &[&[W]]| {
        case.spec = parts.concat();
        case
    };
    let byte = |value| [W::Send, W::Int(value, 8)];
    let int = |value| [W::Send, W::Int(value, 32)];
    let asset = [W::Send, W::Obj(53)];
    let long = |value| [W::Send, W::Int(value, 64)];
    let profession = [W::Send, W::Int(8, 5)];
    vec![
        with(
            case!(pc::ServerProtectItemParams, []),
            &[
                &int(31),
                &int(810_431_000),
                &[W::Send, W::Str("1234567890")],
            ],
        ),
        with(
            case!(pc::ClientProtectionItemResultParams, []),
            &[&int(810_431_000), &int(31), &int(12), &int(112)],
        ),
        with(
            case!(pc::ServerRecoverItemParams, []),
            &[&int(7), &int(121_210_047), &asset],
        ),
        with(
            case!(social::ServerCrossExchangeParams, []),
            &[&asset, &int(810_431_000), &byte(31), &int(810_437_000)],
        ),
        with(
            case!(social::ClientCrossExchangeResultParams, []),
            &[&byte(10), &int(810_431_000), &byte(31), &int(810_437_000)],
        ),
        with(
            case!(modular_player_character_c::ServerChangeItemV2Params, []),
            &[
                // Two slots, each 32 bits wide.
                &[W::Send, W::Int(2, 16), W::Int(3, 32), W::Int(31, 32)],
                &int(2538),
                &int(0xFFFF_FFFF),
                &[W::Bool(false)],
            ],
        ),
        // Phase 4 Task 32: crafting and dismantling. `CraftSytemType` is 5 bits wide.
        // Client 17.0.1 names the recipe (CraftingExchangeInfo, an object of class CraftingExchangeAsset).
        with(case!(social::ServerCraftingStartParams, []), &[&asset]),
        with(case!(social::ServerCraftingCancelParams, []), &[]),
        with(
            case!(social::ClientCraftingProcessStatusChangeParams, []),
            &[&[W::Bool(true)]],
        ),
        with(
            case!(social::ServerRunCraftingExchangeParams, []),
            &[&asset],
        ),
        with(
            case!(social::ClientCraftSytemXpParams, []),
            &[&profession, &long(12), &long(500)],
        ),
        with(
            case!(social::ClientCraftTimeDurationChangeParams, []),
            &[&profession, &long(639_000_000_000_000_000)],
        ),
        with(
            case!(social::ServerCraftingXpManupulationParams, []),
            &[&profession, &long(500), &byte(1)],
        ),
        with(
            case!(social::ServerRunDismantleParams, []),
            &[&asset, &int(31), &int(120_120_006)],
        ),
    ]
}

/// Each item service row round trips, every shorter prefix is refused, and each is an implemented phase 4
/// row.
// covers: rpc:MMOPlayerController_C.Server_ProtectItem rpc:MMOPlayerController_C.Client_ProtectionItemResult
// covers: rpc:MMOPlayerController_C.Server_RecoverItem rpc:ModularPlayerCharacter_C.ServerChangeItem_v2
// covers: rpc:SocialSystemComponent_C.Server_CrossExchange rpc:SocialSystemComponent_C.Client_CrossExchangeResult
// covers: rpc:SocialSystemComponent_C.Server_CraftingStart rpc:SocialSystemComponent_C.Server_CraftingCancel
// covers: rpc:SocialSystemComponent_C.Client_CraftingProcessStatusChange rpc:SocialSystemComponent_C.Server_RunCraftingExchange
// covers: rpc:SocialSystemComponent_C.Client_CraftSytemXp rpc:SocialSystemComponent_C.Client_CraftTimeDurationChange
// covers: rpc:SocialSystemComponent_C.Server_CraftingXPManupulation rpc:SocialSystemComponent_C.Server_RunDismantle
#[test]
fn the_item_service_rows_round_trip() {
    let cases = service_cases();
    assert_eq!(cases.len(), 14, "vacuum guard");
    for case in cases {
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
                "{id}: the first {k} bits decode"
            );
        }
        let row = matrix::record(&id).unwrap();
        assert_eq!(row.phase, 4, "{id}");
        assert_ne!(row.impl_state, matrix::Impl::None, "{id}");
    }
}

/// R-SEC-1: the password of a request is not printed, and its record never reaches the wire log's raw
/// bytes.
#[test]
fn the_protection_password_is_never_shown() {
    let params = mmo_player_controller_c::ServerProtectItemParams {
        itemslot: Some(3),
        required_item_id: Some(810_431_000),
        protection_password: Some(FString::new("4711")),
    };
    let shown = format!("{params:?}");
    assert!(shown.contains("810431000"), "{shown}");
    assert!(
        !shown.contains("4711") && !shown.contains("52, 55"),
        "{shown}"
    );
    let row = matrix::record("rpc:MMOPlayerController_C.Server_ProtectItem").unwrap();
    assert!(row.redacted);
}
