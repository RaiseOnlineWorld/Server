//! Unit tests of the open converter (`super`): the tapes are built with the generated codecs.

use super::*;
use ro_protocol::enums::ENetRole;
use ro_protocol::udp::NpcCRep;

/// A loot box's open tape as the official server sends it: the roles, the monster as instigator,
/// the owner's name and party.
fn box_tape(owner: FString, party: i32) -> (Vec<u8>, usize) {
    let mut v = DropBoxCRep::default();
    v.remote_role.set(ENetRole::RoleSimulatedProxy);
    v.role.set(ENetRole::RoleAuthority);
    v.instigator.set(ObjectRef::new(41));
    v.owner_id.set(owner);
    v.owner_party.set(party);
    let mask = FieldMask::of_names(
        DropBoxCRep::CLASS,
        &["RemoteRole", "Role", "Instigator", "OwnerID", "OwnerParty"],
    )
    .unwrap();
    write_tape(&v, &mask).unwrap()
}

fn open(class: &'static ClassInfo, (tape, tape_bits): (Vec<u8>, usize)) -> CapturedOpen {
    CapturedOpen {
        session: 0,
        frame: 7,
        class,
        checksum: class.checksum,
        package: None,
        spawn: [true, true, false, false],
        tape,
        tape_bits,
    }
}

/// A spawned NPC's open tape: the fields the official opens carry.
fn npc_tape() -> (Vec<u8>, usize) {
    let mut v = BpNpcBaseCRep::default();
    v.b_hidden.set(false);
    v.remote_role.set(ENetRole::RoleSimulatedProxy);
    v.role.set(ENetRole::RoleAuthority);
    v.owner.set(ObjectRef::new(12));
    v.controller.set(ObjectRef::new(12));
    v.instigator.set(ObjectRef::new(11));
    v.hp.set(20);
    v.max_hp.set(20);
    v.spawn_s_sid.set(55006);
    v.i_rep.set(1_234);
    let mask = FieldMask::of_names(
        BpNpcBaseCRep::CLASS,
        &[
            "bHidden",
            "RemoteRole",
            "Owner",
            "Role",
            "Instigator",
            "Controller",
            "IRep",
            "hp",
            "MaxHp",
            "SpawnSSid",
        ],
    )
    .unwrap();
    write_tape(&v, &mask).unwrap()
}

#[test]
fn a_spawned_npc_tape_is_kept_as_captured() {
    let captured = open(BpNpcBaseCRep::CLASS, npc_tape());
    let mut s = Sanitizer::new();
    let mut owners = BTreeMap::new();
    let out = sanitize_open(&captured, &mut s, &mut owners).unwrap();
    assert_eq!((out.bytes, out.bits), (captured.tape, captured.tape_bits));
    assert!(out.replaced.is_empty());
    assert!(owners.is_empty());
}

#[test]
fn a_loot_box_owner_gets_a_same_length_name_in_place() {
    let captured = open(DropBoxCRep::CLASS, box_tape(FString::new("Testname"), -1));
    let mut s = Sanitizer::new();
    let mut owners = BTreeMap::new();
    let out = sanitize_open(&captured, &mut s, &mut owners).unwrap();
    assert_eq!(out.bits, captured.tape_bits);
    assert_eq!(out.replaced, ["OwnerID"]);
    let mut r = BitReader::new(&out.bytes, out.bits);
    let back = DropBoxCRep::read_props(&mut r, &mut AnyRefs).unwrap();
    let name = back.values.owner_id.value().unwrap().to_text().unwrap();
    assert_eq!(name.len(), 8);
    // The fixed name form of eight bytes: no letter case or class of the original survives.
    assert_eq!(name, "nxxxxxx1");
    assert_eq!(back.values.owner_party.value(), Some(&-1));
    assert_eq!(back.values.instigator.value().unwrap().net_guid, 41);
    // Only the name's 64 bits changed.
    let (from, to) = changed_range(&captured.tape, &out.bytes, out.bits).unwrap();
    assert!(to - from <= 64, "{from}..{to}");
    // The original is gone at every bit offset; the scan sees it in the captured tape.
    let mut report = LeakReport::default();
    leak::scan(&s, &out.bytes, true, &mut report);
    assert!(report.is_clean(), "{report:?}");
    leak::scan(&s, &captured.tape, true, &mut report);
    assert!(!report.is_clean(), "the scan does not see the original");
    // The same owner's next box gets the same name.
    let second = open(DropBoxCRep::CLASS, box_tape(FString::new("Testname"), 299));
    let again = sanitize_open(&second, &mut s, &mut owners).unwrap();
    let mut r = BitReader::new(&again.bytes, again.bits);
    let back2 = DropBoxCRep::read_props(&mut r, &mut AnyRefs).unwrap();
    assert_eq!(back2.values.owner_id.value(), back.values.owner_id.value());
    assert_eq!(owners.len(), 1);
}

#[test]
fn a_utf16_owner_gets_a_fixed_form_name_of_as_many_units() {
    let wide = FString::new("Tëstç");
    assert!(wide.utf16_units().is_some(), "a non-ASCII name is UTF-16");
    let captured = open(DropBoxCRep::CLASS, box_tape(wide, -1));
    let mut s = Sanitizer::new();
    let mut owners = BTreeMap::new();
    let out = sanitize_open(&captured, &mut s, &mut owners).unwrap();
    assert_eq!(out.bits, captured.tape_bits);
    let mut r = BitReader::new(&out.bytes, out.bits);
    let back = DropBoxCRep::read_props(&mut r, &mut AnyRefs).unwrap();
    let name = back.values.owner_id.value().unwrap();
    assert_eq!(name.utf16_units().map(<[u16]>::len), Some(6));
    assert_eq!(name.to_text().unwrap(), "nxxx1");
}

#[test]
fn a_box_without_an_owner_is_kept_and_a_bad_tape_is_refused() {
    // A later update of a box: the roles only.
    let mut v = DropBoxCRep::default();
    v.remote_role.set(ENetRole::RoleSimulatedProxy);
    v.role.set(ENetRole::RoleAuthority);
    let mask = FieldMask::of_names(DropBoxCRep::CLASS, &["RemoteRole", "Role"]).unwrap();
    let captured = open(DropBoxCRep::CLASS, write_tape(&v, &mask).unwrap());
    let mut s = Sanitizer::new();
    let mut owners = BTreeMap::new();
    let out = sanitize_open(&captured, &mut s, &mut owners).unwrap();
    assert_eq!(out.bytes, captured.tape);
    assert!(out.replaced.is_empty());

    // Garbage, a tape cut short and a tape with a bit left over are refused, never a panic.
    let garbage = open(DropBoxCRep::CLASS, (vec![0xFF; 8], 64));
    assert!(sanitize_open(&garbage, &mut s, &mut owners).is_err());
    let (bytes, bits) = box_tape(FString::new("Testname"), -1);
    let short = open(DropBoxCRep::CLASS, (bytes.clone(), bits - 3));
    assert!(sanitize_open(&short, &mut s, &mut owners).is_err());
    let mut longer = bytes;
    longer.push(0);
    let long = open(DropBoxCRep::CLASS, (longer, bits + 1));
    assert_eq!(
        sanitize_open(&long, &mut s, &mut owners).unwrap_err(),
        "bits are left after the tape"
    );
    // A class the converter does not take.
    let other = open(NpcCRep::CLASS, npc_tape());
    assert!(sanitize_open(&other, &mut s, &mut owners).is_err());
}

#[test]
fn text_fields_are_found_by_their_catalog_type() {
    let mask = FieldMask::of_names(DropBoxCRep::CLASS, &["Role", "OwnerID", "OwnerParty"]).unwrap();
    assert_eq!(texts_received(DropBoxCRep::CLASS, &mask), ["OwnerID"]);
    let every = FieldMask::first(BpNpcBaseCRep::CLASS.fields.len());
    // The spawned NPC class has no text field at all.
    assert_eq!(
        texts_received(BpNpcBaseCRep::CLASS, &every),
        [] as [&str; 0]
    );
}

#[test]
fn the_tables_name_the_fixture_and_its_counts() {
    let mut written = BTreeMap::new();
    written.insert("BP_NPC_Base_C", 3);
    written.insert("DropBox_C", 2);
    let summary = OpensConvertSummary {
        written,
        owner_names: 1,
        player_names: 1,
    };
    let options = OpensConvertOptions {
        capture: PathBuf::from("c.pcapng"),
        build: "2026-12-04".into(),
        out: PathBuf::from("out"),
        min_samples: 5,
        per_class: 3,
    };
    let text = opens_tables(&summary, "c.pcapng", &options);
    assert!(text.starts_with(&format!("\n{COMMENT}\n")));
    assert_eq!(crate::output::convention_broken(&text), None);
    let t: toml::Table = text.parse().unwrap();
    assert_eq!(t["udp-opens"]["records"].as_integer(), Some(5));
    assert_eq!(t["udp-opens"]["per_class"].as_integer(), Some(3));
    assert_eq!(
        t["udp-opens"]["records_per_class"]["DropBox_C"].as_integer(),
        Some(2)
    );
    assert_eq!(
        t["udp-opens"]["sanitization"]["owner_names"].as_integer(),
        Some(1)
    );
}
