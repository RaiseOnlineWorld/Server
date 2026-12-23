//! Classes and structs.

use std::path::Path;

use ro_codegen::legacy::udp::{UdpSources, convert_udp, import_udp_with};
use ro_codegen::model::{IntTy, RepTy};
use ro_codegen::{Severity, load, validate};

use crate::common::b;
use crate::{STATIC, channel_map, convert_sample_udp, sample_enums, udp_dir, udp_texts};

// ---------------------------------------------------------------- classes and structs

#[test]
fn class_sample_splits_base_and_build_layer() {
    let t = udp_texts();
    let import = convert_sample_udp(&t, None);
    let class = import
        .classes
        .iter()
        .find(|c| c.name == "MerchantProxyLite_C")
        .unwrap();
    // Base layer: path, names and types, no build value.
    assert_eq!(
        class.path,
        "/Game/MMO/AI/MerchantProxy/MerchantProxyLite.MerchantProxyLite_C"
    );
    assert_eq!((class.checksum, class.net_field_count), (None, None));
    assert!(class.fields.iter().all(|f| f.handle.is_none()));
    let role = class
        .fields
        .iter()
        .find(|f| f.name == "RemoteRole")
        .unwrap();
    assert_eq!(role.ty, RepTy::Enum("ENetRole".into()));
    assert_eq!(role.bits, Some(3));
    assert!(!role.meaning.is_empty());
    let preview = class
        .fields
        .iter()
        .find(|f| f.name == "PazarPreviewItem")
        .unwrap();
    assert_eq!(preview.ty.to_string(), "array:struct:PazarPreview");
    // Build layer: handles, the size of the class net cache and the static actor checksum.
    let layer = import
        .layer
        .iter()
        .find(|l| l.name == "MerchantProxyLite_C")
        .unwrap();
    assert_eq!(layer.net_field_count, 16);
    assert_eq!(layer.checksum, Some(0x0102_0304));
    assert!(layer.handles.contains(&("RemoteRole".to_owned(), 5)));
    assert_eq!(layer.handles.len(), class.fields.len());
    // Written and loaded, the layer merges into the base.
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&udp_dir().join("enums"), &dir.path().join("enums"));
    let src = UdpSources {
        class_net: &t.class_net,
        cmd: &t.cmd,
        handle_values: Some(&t.handle_values),
        static_classes: STATIC,
        dump: &t.dump,
        sdk: &t.sdk,
        channel_map: None,
    };
    import_udp_with(
        &src,
        &dir.path().join("enums"),
        &dir.path().join("udp"),
        &dir.path().join("builds/2026-12-04/udp"),
    )
    .unwrap();
    let base =
        std::fs::read_to_string(dir.path().join("udp/classes/merchant_proxy_lite_c.toml")).unwrap();
    let keys = ["handle =", "checksum =", "net_field_count ="];
    assert!(keys.iter().all(|k| !base.contains(k)), "{base}");
    let c = load(dir.path(), &b("2026-12-04")).unwrap();
    let merged = c
        .udp_classes
        .iter()
        .find(|c| c.name == "MerchantProxyLite_C")
        .unwrap();
    assert_eq!(merged.checksum, Some(0x0102_0304));
    assert_eq!(merged.net_field_count, Some(16));
    let role = merged
        .fields
        .iter()
        .find(|f| f.name == "RemoteRole")
        .unwrap();
    assert_eq!(role.handle, Some(5));
    let errors: Vec<_> = validate(&c)
        .into_iter()
        .filter(|f| f.severity() == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

#[test]
fn structs_come_from_the_dump_with_sdk_elements() {
    let import = convert_sample_udp(&udp_texts(), None);
    let names: Vec<&str> = import.structs.iter().map(|s| s.name.as_str()).collect();
    // Used by a field (PazarPreview) and by RPC parameters (InventorySlotInfo), and what they
    // contain. Guid of ClientTravelInternal is a member struct too.
    for name in [
        "PazarPreview",
        "ItemRuinSlot",
        "RuinSlotDetails",
        "InventorySlotInfo",
        "Guid",
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    let preview = import
        .structs
        .iter()
        .find(|s| s.name == "PazarPreview")
        .unwrap();
    let member: Vec<String> = preview
        .fields
        .iter()
        .map(|f| format!("{} {}", f.name, f.ty))
        .collect();
    assert_eq!(
        member,
        [
            "ItemId i32",
            "Duration i32",
            "Ruin struct:ItemRuinSlot",
            "Gold i32"
        ]
    );
    let slot = import
        .structs
        .iter()
        .find(|s| s.name == "RuinSlotDetails")
        .unwrap();
    let ty = slot.fields.iter().find(|f| f.name == "SlotType").unwrap();
    assert_eq!(ty.ty, RepTy::Enum("ERuinType".into()));
    assert!(ty.bits.is_some());
    // The SDK header says uint8_t: a plain byte, not guessed.
    let info = import
        .structs
        .iter()
        .find(|s| s.name == "InventorySlotInfo")
        .unwrap();
    let flag = info.fields.iter().find(|f| f.name == "bFlag").unwrap();
    assert_eq!(
        (flag.ty.clone(), flag.status),
        (RepTy::Int(IntTy::U8), None)
    );
}

#[test]
fn phase1_classes_need_the_whole_set() {
    let t = udp_texts();
    // A required class (WorldSettings and others) is missing from the map: the rule or the map is
    // wrong.
    let map = channel_map(&[(28, 1461, "MerchantProxyLite_C")]);
    let src = UdpSources {
        class_net: &t.class_net,
        cmd: &t.cmd,
        handle_values: Some(&t.handle_values),
        static_classes: STATIC,
        dump: &t.dump,
        sdk: &t.sdk,
        channel_map: Some(&map),
    };
    let error = convert_udp(&src, &sample_enums()).unwrap_err().to_string();
    assert!(error.contains("is not opened up to frame 3822"), "{error}");
    // All required classes are opened, but the sample has no tables for them.
    let required = [
        "MMOPlayerController_C",
        "ModularPlayerCharacter_C",
        "MMOPlayerState_C",
        "SocialGameState_C",
        "WorldSettings",
        "NPC_C",
    ];
    let mut opens: Vec<(u32, u64, &str)> = required.iter().map(|c| (3, 1500, *c)).collect();
    opens.push((28, 1461, "MerchantProxyLite_C"));
    let map = channel_map(&opens);
    let src = UdpSources {
        channel_map: Some(&map),
        ..src
    };
    let error = convert_udp(&src, &sample_enums()).unwrap_err().to_string();
    assert!(error.contains("Phase 1 class"), "{error}");
}
