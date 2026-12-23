//! Property codecs of the replicated classes (Task 14, G-P1-02): which classes get a `<Class>Rep`,
//! the handle order of the flattened RepLayout and the element handles of arrays, on the committed
//! catalog and on synthetic catalogs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use std::path::Path;

use common::{META, b, errors, load_files, warnings};
use ro_codegen::generate::{class_has_codec, generate_to_string, handles_per_element};
use ro_codegen::model::{
    MovementQuantization, RepTy, RotatorQuantization, UdpClass, VectorQuantization,
};
use ro_codegen::{Catalog, ValidationError, load};

/// The 8 replicated classes of Phase 1 and the component sub-objects they open.
const PHASE_1_CLASSES: [&str; 10] = [
    "ChatAreaMaradon_C",
    "MMOPlayerController_C",
    "MMOPlayerState_C",
    "MerchantProxyLite_C",
    "ModularPlayerCharacter_C",
    "NPC_C",
    "SocialGameState_C",
    "WorldSettings",
    "CharacterHelperComponent_C",
    "SocialSystemComponent_C",
];

fn committed() -> Catalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    load(&root, &b("2026-12-04")).unwrap()
}

fn class<'c>(c: &'c Catalog, name: &str) -> &'c UdpClass {
    c.udp_classes
        .iter()
        .find(|k| k.name == name)
        .unwrap_or_else(|| panic!("class {name} is not in the catalog"))
}

fn handle(class: &UdpClass, field: &str) -> u16 {
    class
        .fields
        .iter()
        .find(|f| f.name == field)
        .and_then(|f| f.handle)
        .unwrap_or_else(|| panic!("{}.{field} has no handle", class.name))
}

#[test]
fn every_phase1_class_has_a_codec() {
    let c = committed();
    for name in PHASE_1_CLASSES {
        let k = class(&c, name);
        assert!(!k.fields.is_empty(), "{name} has no fields (vacuous)");
        assert!(class_has_codec(&c, k), "{name} has no property codec");
    }
    let generated = generate_to_string(&c).unwrap();
    let coverage = &generated.docs["coverage.md"];
    for name in PHASE_1_CLASSES.iter().take(8) {
        let entry = format!("- udp_class `{name}`:");
        let start = coverage
            .find(&entry)
            .unwrap_or_else(|| panic!("coverage has no phase 1 entry for {name}"));
        let rest = &coverage[start + entry.len()..];
        let end = rest.find("\n- ").unwrap_or(rest.len());
        assert!(
            !rest[..end].contains("no codec"),
            "coverage still lists {name} without a codec: {}",
            &rest[..end]
        );
        let file = format!(
            "udp/{}.rs",
            ro_codegen::ident::snake(name).expect("class names are identifiers")
        );
        assert!(
            generated.rust.contains_key(&file),
            "{file} was not generated"
        );
    }
}

#[test]
fn handle_order_is_root_first() {
    let c = committed();
    let actor = class(&c, "Actor");
    assert_eq!(actor.fields.len(), 15);
    let pawn = class(&c, "ModularPlayerCharacter_C");
    // AActor: the same 15 commands, handles 1..=15, at the start of every Phase 1 actor class.
    for name in PHASE_1_CLASSES.iter().take(8) {
        let k = class(&c, name);
        for (i, f) in actor.fields.iter().enumerate() {
            let at = &k.fields[i];
            assert_eq!(
                (&at.name, at.handle),
                (&f.name, f.handle),
                "{name} field {i}"
            );
            assert_eq!(f.handle, Some(u16::try_from(i + 1).unwrap()));
        }
        // The catalog lists the fields in handle order, without gaps.
        let handles: Vec<u16> = k
            .fields
            .iter()
            .filter(|f| !f.absent)
            .map(|f| f.handle.unwrap())
            .collect();
        let expected: Vec<u16> = (1..=u16::try_from(handles.len()).unwrap()).collect();
        assert_eq!(handles, expected, "{name}");
    }
    // APawn before ACharacter before the fields declared by the game.
    let pawn_fields = [
        "RemoteViewPitch16",
        "RemoteViewPitch",
        "PlayerState",
        "Controller",
    ];
    let character_fields = [
        "ReplicatedBasedMovement.BaseID",
        "ReplicatedMovementMode",
        "JumpMaxCount",
        "RepRootMotion.AuthoritativeRootMotion",
        "RepRootMotion.LinearVelocity",
    ];
    let game_fields = [
        "m_bInvisibilityType",
        "IRep",
        "hp",
        "MaxHp",
        "mana",
        "MaxMana",
    ];
    let max = |names: &[&str]| names.iter().map(|n| handle(pawn, n)).max().unwrap();
    let min = |names: &[&str]| names.iter().map(|n| handle(pawn, n)).min().unwrap();
    assert!(handle(pawn, "Instigator") < min(&pawn_fields));
    assert!(max(&pawn_fields) < min(&character_fields));
    assert!(max(&character_fields) < min(&game_fields));
}

#[test]
fn array_elements_count_the_flattened_members() {
    let c = committed();
    let ty = |class_name: &str, field: &str| {
        class(&c, class_name)
            .fields
            .iter()
            .find(|f| f.name == field)
            .unwrap()
            .ty
            .clone()
    };
    // prototype data/replayout-cmd-tables.json: numHandlesPerElement 31, 9 and 1.
    let pazar = ty("MerchantProxyLite_C", "PazarPreviewItem");
    assert_eq!(handles_per_element(&c, &pazar), Some(31));
    let channels = ty("SocialGameState_C", "zoneChannelInfo");
    assert_eq!(handles_per_element(&c, &channels), Some(9));
    let tax = ty("SocialGameState_C", "GameAHTax");
    assert_eq!(handles_per_element(&c, &tax), Some(1));
    assert_eq!(handles_per_element(&c, &RepTy::Bool), None);
}

fn one_class(fields: &str, layer: &str) -> Catalog {
    let base = format!(
        "[[struct]]\nname = \"S\"\n{META}fields = [{{ name = \"a\", type = \"u8\" }}]\n\n\
         [[struct]]\nname = \"N\"\n{META}fields = [{{ name = \"list\", type = \"array:u8\" }}]\n\n\
         [[class]]\nname = \"C\"\npath = \"/Game/C.C_C\"\n{META}fields = [{fields}]\n"
    );
    let layer = format!("[[class]]\nname = \"C\"\n{META}fields = [{layer}]\n");
    load_files(&[("a.toml", &base), ("builds/x/l.toml", &layer)]).unwrap()
}

#[test]
fn classes_without_a_tape_form_have_no_codec() {
    let check = |fields: &str, layer: &str, expected: bool| {
        let c = one_class(fields, layer);
        assert_eq!(class_has_codec(&c, class(&c, "C")), expected, "{fields}");
    };
    let handle = "{ name = \"f\", handle = 1 }";
    let movement = |rotation: &str| {
        format!(
            "{{ name = \"f\", type = \"rep_movement\", quantization = {{ location =              \"round_two_decimals\", velocity = \"round_whole_number\", rotation = \"{rotation}\" }} }}"
        )
    };
    check(&movement("byte_components"), handle, true);
    // `ue::RepMovement` is the ByteComponents form; the levels are catalog data.
    check(&movement("short_components"), handle, false);
    check("{ name = \"f\", type = \"rep_movement\" }", handle, false);
    check(
        "{ name = \"f\", type = \"root_motion_source_group\" }",
        handle,
        true,
    );
    check("{ name = \"f\", type = \"array:struct:S\" }", handle, true);
    // A struct without a net serializer is flattened into dotted fields, never one field.
    check("{ name = \"f\", type = \"struct:S\" }", handle, false);
    // An array inside an array element.
    check("{ name = \"f\", type = \"array:struct:N\" }", handle, false);
    check(
        "{ name = \"f\", type = \"unresolved:StructProperty\" }",
        handle,
        false,
    );
    // No handle in the build layer.
    check("{ name = \"f\", type = \"u8\" }", "", false);
}

#[test]
fn movement_quantization_is_catalog_data() {
    let c = committed();
    let field = |class_name: &str| {
        class(&c, class_name)
            .fields
            .iter()
            .find(|f| f.name == "ReplicatedMovement")
            .unwrap()
            .quantization
    };
    let pawn = MovementQuantization {
        location: VectorQuantization::RoundTwoDecimals,
        velocity: VectorQuantization::RoundWholeNumber,
        rotation: RotatorQuantization::ByteComponents,
    };
    let actor = MovementQuantization {
        location: VectorQuantization::RoundWholeNumber,
        ..pawn
    };
    assert_eq!(field("ModularPlayerCharacter_C"), Some(pawn));
    assert_eq!(field("NPC_C"), Some(pawn));
    for name in PHASE_1_CLASSES.iter().take(8) {
        if !name.ends_with("Character_C") && *name != "NPC_C" {
            assert_eq!(field(name), Some(actor), "{name}");
        }
    }
    let generated = generate_to_string(&c).unwrap();
    let pawn_file = &generated.rust["udp/modular_player_character_c.rs"];
    assert!(
        pawn_file.contains("pub const REPLICATED_MOVEMENT_QUANTIZATION"),
        "no quantization constant generated"
    );

    // A `rep_movement` field without levels is a warning (no codec), levels on another type an error.
    let class_file = |fields: &str| {
        format!(
            "[[class]]
name = \"C\"
path = \"/C\"
{META}fields = [{fields}]
"
        )
    };
    let missing = class_file("{ name = \"m\", type = \"rep_movement\", meaning = \"x\" }");
    assert!(
        warnings(&[("a.toml", &missing)]).contains(&ValidationError::MissingQuantization {
            class: "C".into(),
            field: "m".into(),
        })
    );
    let misplaced = class_file(
        "{ name = \"m\", type = \"u8\", meaning = \"x\", quantization = { location =          \"round_whole_number\", velocity = \"round_whole_number\", rotation = \"byte_components\" } }",
    );
    let found = errors(&[("a.toml", &misplaced)]);
    assert!(
        found
            .iter()
            .any(|e| format!("{e:?}").contains("belongs only")),
        "{found:?}"
    );
}
