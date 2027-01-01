//! The layers of `catalog/builds/` (R-PROTO-11, spec section 18.4): each one gives a catalog without
//! errors, and that of 2026-12-17 (decision K238 (3)) agrees with the recording of that build.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ro_codegen::generate::generate_to_string;
use ro_codegen::model::{RepField, Rpc, TcpField, UdpClass};
use ro_codegen::{Catalog, Severity, ValidationError, load, validate};
use ro_util::ClientBuild;

const OLD: &str = "2026-12-04";
const NEW: &str = "2026-12-17";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalog(build: &str) -> Catalog {
    load(&root().join("catalog"), &ClientBuild::new(build).unwrap()).unwrap()
}

fn client_name(r: &Rpc) -> &str {
    r.client_name.as_ref().unwrap_or(&r.name)
}

fn rpc<'a>(c: &'a Catalog, class: &str, name: &str) -> &'a Rpc {
    let mut rows = c.rpcs.iter().filter(|r| r.class == class);
    rows.find(|r| client_name(r) == name)
        .unwrap_or_else(|| panic!("no {class}.{name}"))
}

fn class<'a>(c: &'a Catalog, name: &str) -> &'a UdpClass {
    c.udp_classes.iter().find(|x| x.name == name).unwrap()
}

fn handles(c: &UdpClass) -> Vec<(&str, u32)> {
    let row = |f: &'_ RepField| f.handle.map(u32::from);
    let fields = c.fields.iter();
    fields
        .filter_map(|f| Some((f.name.as_str(), row(f)?)))
        .collect()
}

#[test]
fn every_build_layer_gives_a_catalog_without_errors() {
    let mut builds = BTreeSet::new();
    for entry in std::fs::read_dir(root().join("catalog/builds")).unwrap() {
        let build = entry.unwrap().file_name().into_string().unwrap();
        let c = catalog(&build);
        let errors: Vec<ValidationError> = validate(&c)
            .into_iter()
            .filter(|f| f.severity() == Severity::Error)
            .collect();
        assert_eq!(errors, [], "{build}");
        let files = generate_to_string(&c).unwrap();
        assert!(files.rust.len() > 20, "{build}: vacuum guard");
        builds.insert(build);
    }
    assert!(builds.contains(OLD) && builds.contains(NEW), "{builds:?}");
}

/// The recording names 13 calls of the player's pawn with their index in the new build.
#[test]
fn the_new_layer_has_the_indexes_of_the_recorded_calls() {
    let (old, new) = (catalog(OLD), catalog(NEW));
    let path = root().join("tests/golden/2026-12-17/udp-params.jsonl");
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut moved = 0;
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let record: serde_json::Value = serde_json::from_str(line).unwrap();
        let (on, name) = (
            record["class"].as_str().unwrap(),
            record["rpc"].as_str().unwrap(),
        );
        let row = rpc(&new, on, name);
        assert_eq!(
            row.index.map(u64::from),
            record["field_index"].as_u64(),
            "{on}.{name}"
        );
        let before = rpc(&old, on, name);
        assert_eq!(
            row.params, before.params,
            "{on}.{name}: the layout is the same"
        );
        moved += usize::from(row.index != before.index);
        *seen.entry(name.to_owned()).or_default() += 1;
    }
    assert_eq!((seen.len(), seen.values().sum::<usize>()), (13, 71));
    assert_eq!(moved, 71, "all of them moved");
}

/// What the recording proves about the classes: the checksums, and so the handles, of all but the
/// gathering nodes and the placed NPCs are those of the old build.
#[test]
fn the_new_layer_keeps_the_checksums_the_recording_shows() {
    let (old, new) = (catalog(OLD), catalog(NEW));
    let same = [
        "BP_NPC_Base_C",
        "CharacterHelperComponent_C",
        "DropBox_C",
        "MMOPlayerController_C",
        "MMOPlayerState_C",
        "MerchantProxyLite_C",
        "ModularPlayerCharacter_C",
        "Pet_C",
        "SocialGameState_C",
        "SocialSystemComponent_C",
        "WorldSettings",
    ];
    for name in same {
        let (a, b) = (class(&old, name), class(&new, name));
        assert!(b.checksum.is_some(), "{name}");
        assert_eq!(a.checksum, b.checksum, "{name}");
        assert_eq!(handles(a), handles(b), "{name}");
    }
    assert_eq!(
        class(&new, "ModularPlayerCharacter_C").net_field_count,
        Some(318)
    );
    // The placed NPCs: six properties of their own (docs/phase-4/build-17-report.md section 4).
    let (a, b) = (class(&old, "NPC_C"), class(&new, "NPC_C"));
    assert_eq!(
        (a.checksum, b.checksum),
        (Some(0x3d06_ca97), Some(0xaf01_fc75))
    );
    let (a, b) = (handles(a), handles(b));
    assert_eq!(b[..a.len()], a[..]);
    assert_eq!(b.len(), a.len() + 6);
    assert_eq!(
        (b[a.len()], b[b.len() - 1]),
        (("GreetingsSound", 72), ("isTutorialNpc", 77))
    );
    let node = "NativeObjectBaseActor_C";
    assert_eq!(class(&old, node).checksum, Some(0x2624_4241));
    assert_eq!(class(&new, node).checksum, Some(0xf7f5_75da));
    let tail = |c: &Catalog| {
        let all = class(c, node);
        let rows = handles(all).into_iter().skip(15);
        rows.map(|(n, h)| (n.to_owned(), h)).collect::<Vec<_>>()
    };
    let row = |n: &str, h: u32| (n.to_owned(), h);
    assert_eq!(
        tail(&old),
        [row("ObjeStatus", 16), row("TurnItemCurrentCount", 17)]
    );
    assert_eq!(
        tail(&new),
        [
            row("TurnItemMaxCount", 16),
            row("ObjeStatus", 17),
            row("TurnItemCurrentCount", 18)
        ]
    );
}

/// The TCP records that grew: the new field is the last one, and only in the new build.
#[test]
fn only_the_new_build_has_the_added_tcp_fields() {
    let last = |build: &str, name: &str| {
        let c = catalog(build);
        let mut all = c.tcp.iter().flat_map(|o| &o.sub_opcodes);
        let message = all.find(|m| m.name == name).unwrap();
        // A field the build does not have stays in the struct, marked `absent`.
        let on_the_wire = |fields: &[TcpField]| fields.iter().rfind(|f| !f.absent).cloned();
        let end = on_the_wire(&message.fields).unwrap();
        // The list of players: the last field of its entry.
        on_the_wire(&end.fields).unwrap_or(end).name
    };
    for (message, before, after) in [
        ("login_request", "cipher_trailer", "login_tail"),
        ("login_result", "session_guid", "trailing_null"),
        (
            "actor_spawn_self_compact",
            "clan_alliance_id",
            "is_clan_premium",
        ),
        (
            "actor_spawn_compact_remote_list",
            "clan_alliance_id",
            "is_clan_premium",
        ),
        ("zone_info", "is_snow_war_mode_active", "trailing_zeros"),
    ] {
        assert_eq!(last(OLD, message), before, "{message}");
        assert_eq!(last(NEW, message), after, "{message}");
    }
}

/// The zone info of build 2026-12-23 ends with four more constant bytes, the little-endian 1 after the zeros (RE
/// P9-143, the recordings of 2026-12-25); the builds before end with the zeros, 2026-12-04 with the snow war flag.
#[test]
fn the_zone_info_of_2026_12_23_ends_with_the_trailing_one() {
    let tail = |build: &str| {
        let c = catalog(build);
        let mut all = c.tcp.iter().flat_map(|o| &o.sub_opcodes);
        let message = all.find(|m| m.name == "zone_info").unwrap();
        let names: Vec<String> = message.fields.iter().map(|f| f.name.clone()).collect();
        names[names.len().saturating_sub(2)..].to_vec()
    };
    assert_eq!(tail("2026-12-23"), ["trailing_zeros", "trailing_one"]);
    assert_eq!(tail(NEW), ["is_snow_war_mode_active", "trailing_zeros"]);
    assert_eq!(
        tail(OLD),
        ["castle_war_owner_alliance_only", "is_snow_war_mode_active"]
    );
}

/// Going back is one setting and a new build (K248), so the server's source compiles against both:
/// every struct member and every call of one build's code exists in the other's.
#[test]
fn both_builds_generate_the_same_names() {
    let names = |build: &str| {
        let c = catalog(build);
        let tcp: Vec<String> = c
            .tcp
            .iter()
            .flat_map(|o| &o.sub_opcodes)
            .flat_map(|m| {
                let own = |f: &TcpField| format!("{}.{}", m.name, f.name);
                let deep = m.fields.iter().flat_map(|f| f.fields.iter().map(own));
                let constant = |f: &&TcpField| f.constant.is_none();
                let top = m.fields.iter().filter(constant).map(own);
                top.chain(deep).collect::<Vec<_>>()
            })
            .collect();
        let rep: Vec<String> = c
            .udp_classes
            .iter()
            .flat_map(|x| x.fields.iter().map(|f| format!("{}.{}", x.name, f.name)))
            .collect();
        let calls: Vec<String> = c
            .rpcs
            .iter()
            .map(|r| format!("{}.{}", r.class, r.name))
            .collect();
        (tcp, rep, calls)
    };
    let (old, new) = (names(OLD), names(NEW));
    assert!(
        old.0.len() > 500 && old.1.len() > 300 && old.2.len() > 800,
        "vacuum guard"
    );
    assert_eq!(old, new);
}

/// The calls the new client lost keep their record and have no index: they cannot be sent.
#[test]
fn the_calls_the_new_client_lost_have_no_index() {
    let (old, new) = (catalog(OLD), catalog(NEW));
    let pawn = "ModularPlayerCharacter_C";
    for name in [
        "AddDeleteItemLogCPP",
        "MultiChangeLocamatif",
        "ServerChangeLocamatif",
        "multiCastRunMontage",
        "multiCastSetMovementMode",
        "serverRunMontage",
        "serverSetMovementMode",
    ] {
        assert!(rpc(&old, pawn, name).index.is_some(), "{name}");
        assert_eq!(rpc(&new, pawn, name).index, None, "{name}");
    }
}

/// The other way round: what came with the new client has no index in the old build, and the two
/// calls the recording shows once per login stand at their recorded places.
#[test]
fn the_new_calls_have_an_index_in_the_new_build_alone() {
    let (old, new) = (catalog(OLD), catalog(NEW));
    let only_new: Vec<&Rpc> = new
        .rpcs
        .iter()
        .filter(|r| r.index.is_some() && rpc(&old, &r.class, client_name(r)).index.is_none())
        .collect();
    // The 17 calls of 2026-12-17 and BP_PortalGate_C.SpawnInit (Phase 11 BATCH21-L), whose class came with the new client.
    assert_eq!(only_new.len(), 17 + 1);
    let controller = "MMOPlayerController_C";
    for (name, index) in [
        ("Client_StatusChangePlayerEquipmentEnabled", 111),
        ("Server_StatusChangePlayerEquipmentEnabled", 166),
    ] {
        assert_eq!(rpc(&new, controller, name).index, Some(index), "{name}");
    }
}

/// Every index of the new layer is that of the class net cache cut from the client's object dump.
#[test]
fn the_new_layer_is_the_class_net_cache_of_the_dump() {
    let path = root().join("tools/build-layer/cache-2026-12-17.json");
    let cache: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let new = catalog(NEW);
    let mut compared = 0;
    for (name, fields) in cache["classes"].as_object().unwrap() {
        let fields = fields.as_array().unwrap();
        let count = class(&new, name).net_field_count.map(usize::from);
        assert!(count.is_none() || count == Some(fields.len()), "{name}");
        for f in fields.iter().filter(|f| f["kind"] == "rpc") {
            let field = f["name"].as_str().unwrap();
            let mut rows = new.rpcs.iter().filter(|r| r.class == *name);
            if let Some(row) = rows.find(|r| client_name(r).eq_ignore_ascii_case(field)) {
                let index = row.index.map(u64::from);
                assert_eq!(index, f["index"].as_u64(), "{name}.{field}");
                compared += 1;
            }
        }
    }
    let indexed = new.rpcs.iter().filter(|r| r.index.is_some()).count();
    // The classes with indexed calls but no cache of their own: ChatAreaMaradon_C has its parent's one call;
    // MerchantProxy_C is derived from BP_NPC_Base_C's cache with its own MultiCastPazarPreview (K272 (2),
    // tools/build-layer/derive_rpcs.py), because the dump holds no object of it; so is BP_PortalGate_C with its own
    // SpawnInit (BATCH21-L, read live in client build 2026-12-23).
    let classes = cache["classes"].as_object().unwrap();
    let mut uncached: BTreeMap<&str, usize> = BTreeMap::new();
    for r in new.rpcs.iter().filter(|r| r.index.is_some()) {
        if !classes.contains_key(r.class.as_str()) {
            *uncached.entry(r.class.as_str()).or_default() += 1;
        }
    }
    assert_eq!(
        uncached,
        BTreeMap::from([
            ("BP_PortalGate_C", 1),
            ("ChatAreaMaradon_C", 1),
            ("MerchantProxy_C", 1)
        ])
    );
    assert_eq!(compared + uncached.values().sum::<usize>(), indexed);
    assert!(compared > 850, "vacuum guard: {compared}");
}
