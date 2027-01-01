//! The committed catalog and the full import (full data).

use std::collections::BTreeMap;
use std::path::Path;

use ro_codegen::legacy::text::guard_hits;
use ro_codegen::model::{Dir, RepTy, Status};
use ro_codegen::{Severity, load, validate};

use crate::common::b;

// ---------------------------------------------------------------- full data

/// The committed catalog after the full import.
fn load_after_full_import() -> ro_codegen::Catalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    load(&root, &b("2026-12-04")).unwrap()
}

#[test]
#[ignore = "full data; run by the phase0-acceptance script"]
fn full_counts() {
    let c = load_after_full_import();
    assert_eq!(
        c.rpcs.iter().filter(|r| r.direction == Dir::C2S).count(),
        359 + 7 + 1 // seven of the calls of client build 2026-12-17, Server_PossesRiverSlot of 2026-12-23
    );
    assert_eq!(c.rpcs.iter().filter(|r| r.implemented_in_node).count(), 31);
    // 847 RPCs of the class net caches, plus the one ChatAreaMaradon_C takes from its parent, plus
    // the two server-to-portal beacon records written by hand in Phase 2 Task 16b
    // (`rpcs/mmo_online_beacon_client_server.toml`), which have no net cache index.
    // Client build 2026-12-17 brought 17 more, written by hand; this build has no index for them. Phase 6
    // Task 17 wrote the one RPC of the hired merchant's own class, MerchantProxy_C.MultiCastPazarPreview, from
    // the client file (commit ea87eb0ee); its index in this build is derived from its parent's net cache.
    // Client build 2026-12-23 (17.0.1) brought two more, written by hand from its object dump:
    // Client_PossesRiverMessage and Server_PossesRiverSlot. Phase 11 BATCH21-L wrote BP_PortalGate_C.SpawnInit by hand
    // (RE c3ed68fb5); its index comes from the build layers of 2026-12-17 and 2026-12-23, none in this build.
    assert_eq!(c.rpcs.len(), 850 + 17 + 1 + 2 + 1);
    let (beacon, cached): (Vec<_>, Vec<_>) = c
        .rpcs
        .iter()
        .partition(|r| r.class == "MMOOnlineBeaconClientServer");
    assert_eq!(beacon.len(), 2);
    assert!(beacon.iter().all(|r| r.index.is_none()));
    // The 17 of 2026-12-17, the 2 of 2026-12-23 and the portal gate's SpawnInit have no index in this build.
    assert_eq!(
        cached.iter().filter(|r| r.index.is_none()).count(),
        17 + 2 + 1
    );
    // 11 imported classes and the 13 written by hand (see HAND_WRITTEN): in Phase 1 the generic
    // `Actor` RepLayout (G-P1-02) and the four classes the server exports by path (G-P1-06), in
    // Phase 3 Task 17 the spawned NPCs' `BP_NPC_Base_C` and the loot box `DropBox_C`, in Phase 4
    // Task 11b the anvil `Bp_Anvil_C`, Task 13 the pet `Pet_C`, in Phase 5 Task 15b the gathering
    // nodes' `NativeObjectBaseActor_C`, in Phase 6 Task 17 the hired merchant `MerchantProxy_C`, in Phase 9 the bases of
    // Titan's Arena `FiveClansTownArena_C` and the castle war's doors `BP_CastleDefenseWarInteractableDoor_C`; in Phase 11
    // BATCH21-L the Death Valley portal gates `BP_PortalGate_C` with its Toxic, Lava01 and Void children and the
    // monument `RocoMoniment_Base_C`.
    assert_eq!(c.udp_classes.len(), 11 + 13 + 5);
    let phase1: Vec<&str> = c
        .udp_classes
        .iter()
        .filter(|k| k.phase == Some(1))
        .map(|k| k.name.as_str())
        .collect();
    assert_eq!(
        phase1,
        [
            "Actor",
            "BP_BehaviorComponent_C",
            "ChatAreaMaradon_C",
            "MMOGame_C",
            "MMOHud_C",
            "MMOPlayerController_C",
            "MMOPlayerState_C",
            "MerchantProxyLite_C",
            "ModularPlayerCharacter_C",
            "NPC_C",
            "SocialGameState_C",
            "SpectatorPawn",
            "WorldSettings"
        ]
    );
    // The implementation matrix (K112, Task 39b) owns 22 RPCs in Phase 1; the capture-derived set
    // of the import had 37. AntiCheatMessageToClient, Client_ReceiveSystemMessage and
    // Client_UpdateSequentialDetails are not sent by Phase 1; under K115 the ten RPCs Phase 1
    // sends or answers with placeholder content, the logged hardware report and the unverified
    // spectator update are stubs of later phases.
    assert_eq!(c.rpcs.iter().filter(|r| r.phase == Some(1)).count(), 22);
    let nmt_phase1: Vec<&str> = c
        .nmt
        .iter()
        .filter(|m| m.phase == Some(1))
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(
        nmt_phase1,
        // NMT_Upgrade joined Phase 1 with the implementation matrix (K112): the server sends it.
        [
            "Hello",
            "Welcome",
            "Upgrade",
            "Challenge",
            "Netspeed",
            "Login",
            "Join"
        ]
    );
    let verified_nmt = c
        .nmt
        .iter()
        .filter(|m| m.meta.status == Status::Verified)
        .count();
    assert_eq!(verified_nmt, 7);
    // Untyped blueprint parameters, counted once per declaring function: 27 arrays without
    // element, 22 enums without enum, 6 FText, 1 ambiguous enum. All guessed.
    let mut untyped_bp = std::collections::BTreeSet::new();
    for r in &c.rpcs {
        // `class-net-field-tables.json: <declaring class>.<function>, flags …`
        let owner = r
            .meta
            .source
            .split(": ")
            .nth(1)
            .unwrap()
            .split(',')
            .next()
            .unwrap();
        for p in r
            .params
            .iter()
            .filter(|p| matches!(p.ty.element(), RepTy::Unresolved(_)))
        {
            assert_eq!(p.status, Some(Status::Guessed), "{owner} {}", p.name);
            if owner.split('.').next().unwrap().ends_with("_C") {
                untyped_bp.insert((owner, p.name.as_str()));
            }
        }
    }
    // 56 at the import; Phase 2 typed SocialSystemComponent_C.Client_ReceiveSystemMessage.SystemMessageType
    // (commit a063269f, Task 16) and ModularPlayerCharacter_C.ServerSaveShortCut.SkillShortCut
    // (array:struct:SKILLSHOTCUT, commit d725ace6, Task 11) by hand, which left 54. Phase 3 Task 2
    // (commit 4fb92313, K124) typed four enum parameters of ModularPlayerCharacter_C from the
    // live-read batch (blockers.md R3-11): ClinetDeatNotice.DeadNoticeType, DeatNation and
    // KillerNation, and EquipItemRepair.equipSlotIndex, which leaves 50. Phase 3 Task 17 typed the
    // arrays of the Phase 3 rows from live reads and the static pak export (blockers.md R3-03, R3-04,
    // "Array inner types (Task 17 C-1)"); seven declaring functions lose their untyped array
    // (OpenLootContainer.ItemsArray, SendServerShopBuying.BuyingPacket,
    // SendServerShopSelling.SellingPacket, UpdateInventory.ItemsArray,
    // UpdateSortInventory.NewInventory and the ArenaLocation of the two NPC area multicasts), which
    // leaves 43. SendSkillPoint.SkillPoint stays counted: its NPC_C copy (phase 8) is untyped.
    // Phase 3 Task 30 typed OpenLootContainer.Name as ftext_empty (the G-P3-35 ruling; ftext_source since
    // P9-278), which
    // leaves 42. Phase 4 Task 11b typed four upgrade parameters of ModularPlayerCharacter_C (commit
    // 2b21f1c9): ServerUprageItemBp.SlotScrollArray and PriceType, ClinetUprageItemSonuc.ScrollSlotArray
    // and Client_UpgradeResultCallback.ResultCode, which leaves 38. Phase 4 Task 10 typed six trade
    // parameters declared on MMOPlayerCharacter_C (commit 926958a2): ClinetTradeItemlerVerildi.NewInv
    // and the TradeType of SendServerTradeTarget, ServerTradeAgree, ServerTradeDecide, ServerTradeReady
    // and TradeKabulPencere, which leaves 32. Phase 4 Task 35 typed the SlotItem of ServerHideArmor and
    // of MultiCastHideArmor (commit 6b00bfc9), which leaves 30. Phase 4 Task 38c typed the ArenaLocation
    // of NPC_C.MultiCastAgreeAlanSkill (declared on BP_NPC_Base_C) as array:vector (commit 1bfc855b4),
    // which leaves 29. Phase 5 typed AddInfoLogWindow.LogString as ftext_source (its bytes are in the
    // engine source, commit 7262cd0b), which leaves 28, and Phase 5 Task 1 typed
    // UpdateCompletedQuestInfo.CompletedQuestsData as array:struct:QuestStatusCPP (commit 1f43e2c9),
    // which leaves 27. Phases 6 and 7 typed the parameters of their records since (the parties, the clans, the
    // market, the events), which leaves the nine of p7-test14: SendSkillPoint.SkillPoint,
    // ClientPartyListTarget.Level, ServerPartyListTarget.Level, GlobalMessageClinet.MessageLog, LootError.Failed,
    // UpdateInventoryBanka.ItemsArray, GiftWidget.Gift and RoomType, Update_DM_LeaderBoard.LeaderBoard. Phase 9
    // group G2 typed Update_DM_LeaderBoard.LeaderBoard, which leaves 8, and group G4 typed GiftWidget.Gift
    // (struct EventGift) and RoomType (commit e7e07429c), which leaves 6. The live reflection of build 3794
    // typed the two FText the server sends, ClientPartyListTarget.Level and GlobalMessageClinet.MessageLog, as
    // ftext_source (Phase 9 live rows), which leaves 4; ServerPartyListTarget.Level stays: the client
    // chooses its text form. K403/K404 typed LootError.Failed as ftext_source (commit 007871987, P9-504),
    // which leaves 3.
    assert_eq!(untyped_bp.len(), 3, "{untyped_bp:#?}");
    // The engine declares the movement bytes uint8: plain and established (udp-fixes.toml).
    let mv = c
        .rpcs
        .iter()
        .find(|r| r.class == "ModularPlayerCharacter_C" && r.name == "ServerMove")
        .unwrap();
    let mode = mv
        .params
        .iter()
        .find(|p| p.name == "ClientMovementMode")
        .unwrap();
    assert_eq!(
        (mode.ty.clone(), mode.status),
        (RepTy::Int(ro_codegen::model::IntTy::U8), None)
    );
    // Build values are no constants (R-PROTO-11): the constants importer finds none, so its file
    // holds no record. The 103 constants of the catalog are written by hand: 44 of the UDP packet
    // layer (catalog/udp/packet.toml, Phase 1 Task 8, commit e0cc9c0) and the 57 TCP frame kinds
    // (catalog/tcp/frame_types.toml, K94 P3; Phase 2 added s2c 0x38, commit 6473578, Task 25,
    // s2c 0x24, commit 9eebb93, Task 23, and s2c 0x27/0x27, Task 29; Phase 3 Task 19 added s2c
    // 0x30/0x01 and 0x30/0x00, commit b3b1636; Phase 3 Task 22 added s2c 0x29/0x01, 0x29/0x03,
    // 0x34/0x00 and 0x34/0x01, Task 24 s2c 0x15/0x02 and 0x06, Task 25 s2c 0x20, 0x25/0x01 and
    // 0x81/0x03, Task 28 s2c 0x23, 0x11 and 0x08/0x03, Task 25b s2c 0x21, the final review s2c 0x26,
    // commit 519716ce; Phase 4 Task 23 added s2c 0x10 and 0x16, Task 13 s2c 0x33,
    // Task 35 s2c 0x27/0x29, Task 33 s2c 0x83, commit 5374f8155, Task 38c s2c 0x25/0x02, commit
    // fcbd5d0e5); Phase 5 Task 7 the party's s2c 0x27 membership and seeking records (commit 4592c4c78) and Task 3
    // the two rune socket results (206edcf91), Phase 6 the clan's membership record (2f979327d), the merchant
    // state 0x84/0x06 (fef75ae50) and Task 7 the party's 0x08/0x04 member skill removal (f7222567f) and 0x27/0x31
    // target (56349f543), Phase 7 the event notice, its score and the squad signal (71b08c571, aeaf1621a): 57; a
    // value that varies by build is `per_build` and lives in the build layer (validated below). Phase 9 group G7
    // added s2c 0x25/0x03 and 0x81/0x01 (d22ef0c16): 59; group G8 the frame kinds of s2c 0x08/0x05, 0x08/0x06 and
    // 0x08/0x07 (4034ff599): 62; Phase 11 BATCH23-P the frame kind of s2c 0x81/0x04 magic_trigger_execute: 63.
    let constants_file = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/udp/constants.toml"),
    )
    .unwrap();
    assert!(
        !constants_file.contains("[[constant]]"),
        "build values are no constants (R-PROTO-11)"
    );
    assert_eq!(c.constants.len(), 44 + 63);
    let errors: Vec<_> = validate(&c)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

/// The files of `catalog/udp` written by hand, not by these importers (each says so in its header).
const HAND_WRITTEN: [&str; 23] = [
    // Session-level observations (Phase 0 Task 6).
    "facts.toml",
    // The UDP packet layer below the channels (Phase 1 Task 8, commit e0cc9c0).
    "packet.toml",
    // The generic Actor RepLayout of every actor class (G-P1-02, commit 06ff17f).
    "classes/actor.toml",
    // Classes the server exports by path (G-P1-06, commit 88413af).
    "classes/bp_behavior_component_c.toml",
    "classes/mmo_game_c.toml",
    "classes/mmo_hud_c.toml",
    "classes/spectator_pawn.toml",
    // The portal beacon's GM user-info replies, outside the client's net tables (Phase 2 Task 16b).
    "rpcs/mmo_online_beacon_client_server.toml",
    // The spawned NPCs' archetype and the loot box (Phase 3 Task 17): no class net cache table of
    // the prototype holds them.
    "classes/bp_npc_base_c.toml",
    "classes/dropbox_c.toml",
    // The anvil `ShowAnvilFx` names by path (Phase 4 Task 11b): the server opens none.
    "classes/bp_anvil_c.toml",
    // The pet's archetype (Phase 4 Task 13).
    "classes/pet_c.toml",
    // The gathering nodes (Phase 5 Task 15b): in no table of the prototype.
    "classes/native_object_base_actor_c.toml",
    // The hired merchant (Phase 6 Task 17): in no table of the prototype either.
    "classes/merchant_proxy_c.toml",
    "rpcs/merchant_proxy_c.toml",
    // The bases of Titan's Arena (Phase 9, RE-TA-6): in no table of the prototype.
    "classes/five_clans_town_arena_c.toml",
    // The castle war's doors (Phase 9, CW-DOOR): in no table of the prototype.
    "classes/bp_castle_defense_war_interactable_door_c.toml",
    // The Death Valley portal gates and the monument (Phase 11 BATCH21-L, RE c3ed68fb5): in no table of the prototype.
    "classes/bp_portal_gate_c.toml",
    "classes/bp_portal_gate_lava01_c.toml",
    "classes/bp_portal_gate_toxic_c.toml",
    "classes/bp_portal_gate_void_c.toml",
    "classes/roco_moniment_base_c.toml",
    "rpcs/bp_portal_gate_c.toml",
];

fn files_below(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(d) = pending.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    out
}

#[test]
#[ignore = "full data; run by the phase0-acceptance script"]
fn rerunning_the_import_reproduces_the_committed_catalog() {
    // The legacy sources of the committed catalog (the Node prototype, read-only).
    let p = &crate::common::legacy_root();
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let dir = tempfile::tempdir().unwrap();
    let (out, build) = (dir.path().join("udp"), dir.path().join("build"));
    let enums = catalog.join("enums");
    let map = p.join("data/udp-channel-map.json");
    let u = ro_codegen::legacy::udp::import_udp(
        &ro_codegen::legacy::udp::UdpPaths {
            class_net: &p.join("data/class-net-field-tables.json"),
            cmd: &p.join("data/replayout-cmd-tables.json"),
            handle_values: Some(&p.join("data/handle-value-matrix.json")),
            static_classes: &p.join("data/static-actor-classes.json"),
            dump: &p.join("docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl"),
            sdk: &p.join("docs/RiseOnline-Win64-Shipping_SDK-Ingame.h"),
            channel_map: &map,
        },
        &enums,
        &out,
        &build,
    )
    .unwrap();
    let r = ro_codegen::legacy::rpc::import_rpc(
        &ro_codegen::legacy::rpc::RpcPaths {
            registry: &p.join("data/c2s-rpc-registry.json"),
            values: &p.join("data/rpc-value-matrix.json"),
            class_net: &p.join("data/class-net-field-tables.json"),
            rpc_types: &p.join("data/rpc-param-types-live.json"),
            sequence: &p.join("docs/pc-rpc-sequence.md"),
            channel_map: &map,
        },
        &enums,
        &out,
        &build,
    )
    .unwrap();
    ro_codegen::legacy::nmt::import_nmt(
        &p.join("docs/nmt-wire-formats.md"),
        &p.join("data/nmt-corpus.jsonl"),
        &out,
    )
    .unwrap();
    ro_codegen::legacy::constants::import_constants(
        &p.join("data/static-actor-classes.json"),
        &out,
    )
    .unwrap();
    // Every row of the fix table still matches (K36).
    for w in u.warnings.iter().chain(&r.warnings) {
        assert!(!w.contains("matched nothing"), "{w}");
    }
    let mut committed = files_below(&catalog.join("udp"));
    for file in HAND_WRITTEN {
        assert!(committed.remove(file).is_some(), "{file}");
    }
    // Every difference between the rerun and the committed files must be a listed hand edit
    // (tests/fixtures/legacy/hand-edits.txt, each traced to its commit or decision).
    let imported = files_below(&out);
    assert_eq!(
        imported.keys().collect::<Vec<_>>(),
        committed.keys().collect::<Vec<_>>()
    );
    let mut actual = std::collections::BTreeSet::new();
    for (file, text) in &imported {
        actual.extend(crate::common::legacy::differences(
            &format!("udp/{file}"),
            text,
            &committed[file],
        ));
    }
    let listed = crate::common::legacy::committed_hand_edits()
        .into_iter()
        .filter(|e| e.starts_with("udp/"))
        .collect();
    let (base_actual, base_listed) = (actual, listed);
    // The build layer, the same way: its hand-written `packet.toml` (Phase 1 Task 8, commit
    // e0cc9c0) and `facts.toml` (the relevancy values of the class default objects, Phase 2
    // Task 16, commits a063269f and 30bd9842) apart, every difference is a listed hand edit.
    let imported = files_below(&build);
    let mut committed = files_below(&catalog.join("builds/2026-12-04/udp"));
    for file in ["packet.toml", "facts.toml"] {
        assert!(committed.remove(file).is_some(), "{file}");
    }
    assert_eq!(
        imported.keys().collect::<Vec<_>>(),
        committed.keys().collect::<Vec<_>>()
    );
    let mut actual = std::collections::BTreeSet::new();
    for (file, text) in &imported {
        actual.extend(crate::common::legacy::differences(
            &format!("udp-build/{file}"),
            text,
            &committed[file],
        ));
    }
    let listed = crate::common::legacy::committed_hand_edits()
        .into_iter()
        .filter(|e| e.starts_with("udp-build/"))
        .collect();
    // Both lists are written before either is asserted, so one run shows every difference.
    crate::common::legacy::write_actual("udp", &base_actual);
    crate::common::legacy::write_actual("udp-build", &actual);
    crate::common::legacy::assert_only_hand_edits(&base_actual, &base_listed);
    crate::common::legacy::assert_only_hand_edits(&actual, &listed);
}

/// `client_name = "Name_2_<32 hex digits>"`: the name the editor gives a blueprint struct member. It is
/// compiled into the client, not a captured value.
fn is_bp_member_name(line: &str) -> bool {
    line.strip_prefix("client_name = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .and_then(|name| name.rsplit_once('_'))
        .is_some_and(|(_, guid)| guid.len() == 32 && guid.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[test]
fn committed_udp_files_pass_the_secret_guard() {
    let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    let mut files = files_below(&catalog.join("udp"));
    // Written by hand in Task 6 (session-level observations), not by these converters.
    files.remove("facts.toml");
    files.extend(files_below(&catalog.join("builds/2026-12-04/udp")));
    assert!(files.len() >= 20, "{:?}", files.keys());
    let mut lines = 0;
    for (file, text) in &files {
        for line in text.lines().filter(|l| !is_bp_member_name(l)) {
            lines += 1;
            assert!(guard_hits(line).is_empty(), "{file}: {line}");
        }
    }
    assert!(lines > 10_000, "{lines}");
}
