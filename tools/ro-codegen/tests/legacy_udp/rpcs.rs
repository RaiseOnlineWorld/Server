//! RPCs.

use ro_codegen::legacy::rpc::{RpcSources, convert_rpc};
use ro_codegen::model::{Dir, IntTy, RepTy, RpcParam, Status};

use crate::{channel_map, param, rpc, rpc_sources, sample, sample_enums, sample_rpcs};

// ---------------------------------------------------------------- RPCs

#[test]
fn untyped_bp_param_is_guessed() {
    let import = sample_rpcs();
    // Blueprint parameters the dump leaves untyped: an enum without its enum, an array without its
    // element. They keep the raw property class and are guessed.
    let trade = rpc(&import, "ModularPlayerCharacter_C", "SendServerTradeTarget");
    let p = param(trade, "TradeType");
    assert_eq!(p.ty, RepTy::Unresolved("EnumProperty".into()));
    assert_eq!(p.status, Some(Status::Guessed));
    assert!(p.note.as_deref().unwrap().contains("enum"), "{:?}", p.note);
    let given = rpc(
        &import,
        "ModularPlayerCharacter_C",
        "ClinetTradeItemlerVerildi",
    );
    let p = param(given, "NewInv");
    assert_eq!(p.ty, RepTy::Unresolved("ArrayProperty".into()));
    assert_eq!(p.status, Some(Status::Guessed));
    // Vacuum guard: the sample has untyped blueprint parameters, and every one is guessed.
    let untyped: Vec<&RpcParam> = import
        .rpcs
        .iter()
        .flat_map(|r| r.params.iter())
        .filter(|p| matches!(p.ty.element(), RepTy::Unresolved(_)))
        .collect();
    assert!(untyped.len() >= 2, "{untyped:?}");
    assert!(untyped.iter().all(|p| p.status == Some(Status::Guessed)));
    // A typed enum keeps its width and is not guessed.
    let helmet = rpc(&import, "ModularPlayerCharacter_C", "ServerHideHelmet");
    let p = param(helmet, "SlotItem");
    assert_eq!(p.ty, RepTy::Enum("EquipmentType".into()));
    assert_eq!((p.bits, p.status), (Some(8), None));
    // A byte parameter whose enum the dump does not give keeps 8 bits, guessed.
    let jewelry = rpc(
        &import,
        "ModularPlayerCharacter_C",
        "Client_JewelryUpgradeResult",
    );
    let p = param(jewelry, "MainItemSlot");
    assert_eq!(
        (p.ty.clone(), p.status),
        (RepTy::Int(IntTy::U8), Some(Status::Guessed))
    );
    // Unless the engine source decides it (udp-fixes.toml [[param_type]]): TEnumAsByte<ETravelType>.
    let travel = rpc(&import, "MMOPlayerController_C", "ClientTravelInternal");
    let p = param(travel, "TravelType");
    assert_eq!(p.ty, RepTy::Enum("ETravelType".into()));
    assert_eq!((p.bits, p.status), (Some(2), None));
    assert!(
        p.note.as_deref().unwrap().contains("PlayerController.h"),
        "{:?}",
        p.note
    );
}

#[test]
fn keyword_parameter_takes_its_enum_name() {
    let import = sample_rpcs();
    let r = rpc(
        &import,
        "ModularPlayerCharacter_C",
        "Client_JewelryUpgradeResult",
    );
    let p = param(r, "UpgradeRequestType");
    assert_eq!(p.client_name.as_deref(), Some("Type"));
    assert_eq!(p.ty, RepTy::Enum("EUpgradeRequestType".into()));
    assert_eq!(p.bits, Some(2));
}

#[test]
fn registry_and_value_matrix_fill_the_rpcs() {
    let import = sample_rpcs();
    let ack = rpc(
        &import,
        "MMOPlayerController_C",
        "ServerAcknowledgePossession",
    );
    assert_eq!(ack.direction, Dir::C2S);
    assert_eq!(ack.reliable, Some(true));
    assert!(ack.implemented_in_node);
    assert!(ack.index.is_none(), "the index belongs to the build layer");
    let layer = import
        .layer
        .iter()
        .find(|l| l.name == "ServerAcknowledgePossession")
        .unwrap();
    assert_eq!(layer.index, 68);
    // A stub of the registry: not implemented in Node.
    let helmet = rpc(&import, "ModularPlayerCharacter_C", "ServerHideHelmet");
    assert_eq!(helmet.direction, Dir::C2S);
    assert!(!helmet.implemented_in_node);
    let cap = rpc(&import, "MMOPlayerController_C", "ClientCapBandwidth");
    assert_eq!(cap.direction, Dir::S2C);
    assert!(!cap.implemented_in_node);
    let p = param(cap, "Cap");
    assert_eq!(p.meaning, "connection CurrentNetSpeed");
    assert_eq!(p.value_source.as_deref(), Some("session:netSpeed"));
    // Every c2s RPC of the sample is in the sample registry and the other way round.
    let c2s = import
        .rpcs
        .iter()
        .filter(|r| r.direction == Dir::C2S)
        .count();
    let node = import.rpcs.iter().filter(|r| r.implemented_in_node).count();
    assert_eq!((c2s, node), (5, 4), "{:#?}", import.warnings);
    // Only the rows of the fix table for classes outside the sample warn.
    let other: Vec<_> = import
        .warnings
        .iter()
        .filter(|w| !w.starts_with("udp-fixes.toml"))
        .collect();
    assert!(other.is_empty(), "{other:#?}");
}

#[test]
fn fix_rows_that_match_nothing_are_reported() {
    // The sample has no SocialSystemComponent_C: its rename rows match nothing (K36: after a client
    // patch such a row must be revisited).
    let import = sample_rpcs();
    let unmatched = |what: &str| {
        import
            .warnings
            .iter()
            .any(|w| w.contains(what) && w.contains("matched nothing"))
    };
    assert!(unmatched(
        "[[rpc_rename]] SocialSystemComponent_C.ClientUpdatePlayerAuthority"
    ));
    assert!(unmatched(
        "[[rename]] SocialSystemNativeComponet.Server_GmGiveRewardItem.Flag"
    ));
    assert!(unmatched("[[param_type]] Character.*"));
    // Used rows are not reported.
    assert!(!unmatched("PlayerController.ClientTravelInternal"));
}

#[test]
fn meanings_lose_frame_citations() {
    let scrub = ro_codegen::legacy::text::scrub_observations;
    assert_eq!(
        scrub(
            "ExternalTitleBonuses from king title — pcap frame 1620 (reply to c2s 1612              GetServerQuest), data/character-records.extra.json"
        ),
        "ExternalTitleBonuses from king title"
    );
    // An opcode after c2s is no frame.
    assert_eq!(
        scrub("answer to c2s 0x03 (sub 1)"),
        "answer to c2s 0x03 (sub 1)"
    );
}

#[test]
fn registry_entry_without_rpc_stops_the_import() {
    let (net, val, ty) = (
        sample("class-net-field-tables-sample.json"),
        sample("rpc-value-matrix-sample.json"),
        sample("rpc-param-types-live-sample.json"),
    );
    let reg = r#"{"rpcs": [{"class": "MMOPlayerController_C", "name": "ServerNoSuchCall",
        "fieldIndex": 1, "reliable": true, "semantic": null, "status": "stub"}]}"#;
    let error = convert_rpc(&rpc_sources(&net, reg, &val, &ty), &sample_enums())
        .unwrap_err()
        .to_string();
    assert!(error.contains("ServerNoSuchCall"), "{error}");
}

const SEQUENCE: &str = "\
# PlayerController / own-pawn RPC sequence

## Sequence (test)

| pcap frame | ch | R/U | RPC (field index) | params (pcap) | server now |
|---|---|---|---|---|---|
| 1 | 3 | R | ClientSetHUD (49) | NewHUDClass | sent |
| 2 | 3 | R | ClientRestart (41), ClientCapBandwidth (20) 1 | | sent |
| 3 | 43 | U | property update Pawn (Cmd 17) | | |
| c2s 4 | 43 | R | GetServerQuest → ChangeAbilty (172) | | |

## Other

| 9 | 3 | R | ClientTravelInternal (60) | | |
";

#[test]
fn phase1_rpcs_follow_the_sequence_table() {
    let (net, reg, val, ty) = (
        sample("class-net-field-tables-sample.json"),
        sample("c2s-rpc-registry-sample.json"),
        sample("rpc-value-matrix-sample.json"),
        sample("rpc-param-types-live-sample.json"),
    );
    let map = channel_map(&[
        (3, 10, "MMOPlayerController_C"),
        (43, 11, "ModularPlayerCharacter_C"),
    ]);
    let src = RpcSources {
        sequence: Some(SEQUENCE),
        channel_map: Some(&map),
        ..rpc_sources(&net, &reg, &val, &ty)
    };
    let import = convert_rpc(&src, &sample_enums()).unwrap();
    let mut phase1: Vec<String> = import
        .rpcs
        .iter()
        .filter(|r| r.phase == Some(1))
        .map(|r| format!("{}.{}", r.class, r.name))
        .collect();
    phase1.sort();
    assert_eq!(
        phase1,
        [
            "MMOPlayerController_C.ClientCapBandwidth",
            "MMOPlayerController_C.ClientRestart",
            "MMOPlayerController_C.ClientSetHUD",
            "ModularPlayerCharacter_C.ChangeAbilty",
            "ModularPlayerCharacter_C.GetServerQuest",
        ]
    );
    // A field index that contradicts the class net cache stops the import.
    let wrong = SEQUENCE.replace("ClientSetHUD (49)", "ClientSetHUD (50)");
    let src = RpcSources {
        sequence: Some(&wrong),
        ..src
    };
    let error = convert_rpc(&src, &sample_enums()).unwrap_err().to_string();
    assert!(error.contains("field index 50"), "{error}");
}
