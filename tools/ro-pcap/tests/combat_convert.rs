//! `ro-pcap convert-combat` (Phase 3 Task 15a, T4-G1).
//!
//! The tests build a zone TCP stream with invented values (`common::combat_records`): the own
//! character record, a spawn list, and two kills. The committed fixtures of the twelve existing
//! kills are tested in `tests/combat_fixtures.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::combat_records::{
    BEAST, CHICKEN, FIRST_PLACEHOLDER, OWN_ACTOR_ID, OWN_CHARACTER_ID, OWN_NAME, STRANGER_ACTOR_ID,
    actor_flag, attack, client_0x06, durability, enc, monster, movement_state, name_message,
    own_mp, own_record, skill_hit, spawn_list, targeted_cast,
};
use common::tcp_capture::Zone;
use ro_pcap::{
    CombatConvertOptions, ConvertError, MIN_SAMPLES_COMBAT, convert_combat, load_fixture_from,
    walk_tcp,
};
use ro_protocol::enums::UnitType;
use ro_protocol::tcp::{ActorSpawnFullList, NameMessageHp2, PlayerAttackEvent};
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use std::path::{Path, PathBuf};

struct Built {
    dir: tempfile::TempDir,
    capture: PathBuf,
    manifest: PathBuf,
    out: PathBuf,
}

/// A capture with two kills and the manifest that names them. `extra` adds a record to the
/// capture and to the first kill of the manifest (a leak, a record without a rule);
/// `hp_name_of_first` is the name the first kill's HP message carries.
fn build(extra: Option<(Dir, Vec<u8>)>, hp_name_of_first: &str) -> Built {
    let mut zone = Zone::new(22_000);
    zone.s2c(&own_record());
    let spawn = zone.s2c(&spawn_list());
    // Kill 1: a basic attack.
    let select = zone.c2s(&client_0x06(CHICKEN));
    let durable = zone.s2c(&durability());
    let ack = zone.c2s(&[0x18, 0x01]);
    let hit = zone.s2c_pair(
        &name_message(1, -20, hp_name_of_first, CHICKEN, 0),
        &attack(CHICKEN),
    );
    let echo = zone.s2c(&actor_flag(OWN_ACTOR_ID));
    let mp = zone.s2c_enveloped(&own_mp());
    let stray = extra.as_ref().map(|(dir, bytes)| match dir {
        Dir::C2S => zone.c2s(bytes),
        Dir::S2C => zone.s2c(bytes),
    });
    // Kill 2: a skill with a targeted cast.
    let cast = zone.c2s(&targeted_cast(BEAST));
    let skill = zone.s2c_pair(
        &skill_hit(BEAST),
        &name_message(1, -2226, "Beast", BEAST, 0),
    );
    let file = zone.finish();

    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-synthetic.pcapng");
    std::fs::write(&capture, &file).unwrap();
    let extra_line = match (&extra, stray) {
        (Some((Dir::C2S, bytes)), Some(frame)) => format!("\"c2s {frame} {:#04x}\",\n", bytes[0]),
        (Some((Dir::S2C, bytes)), Some(frame)) => format!("\"s2c {frame} {:#04x}\",\n", bytes[0]),
        _ => String::new(),
    };
    // The records of kill 1 are listed out of capture order on purpose.
    let manifest_text = format!(
        "build = \"2026-12-04\"\ncapture = \"zone-synthetic.pcapng\"\ntag = \"synthetic\"\n\n\
         [[kill]]\nid = \"K1\"\nspawn = {spawn}\nrecords = [\n\"s2c {hit} 0x06\",\n\"c2s {select} 0x06\",\n\"s2c {durable} 0x34/0x00\",\n\"c2s {ack} 0x18/0x01\",\n\"s2c {hit} 0x15/0x02\",\n\"s2c {echo} 0x18\",\n\"s2c {mp} 0x08/0x01\",\n{extra_line}]\n\n\
         [[kill]]\nid = \"K2\"\nspawn = {spawn}\nrecords = [\n\"c2s {cast} 0x19\",\n\"s2c {skill} 0x19\",\n\"s2c {skill} 0x15/0x02\",\n]\n"
    );
    let manifest = dir.path().join("manifest-synthetic.toml");
    std::fs::write(&manifest, manifest_text).unwrap();
    let out = dir.path().join("out");
    Built {
        dir,
        capture,
        manifest,
        out,
    }
}

fn options(built: &Built, min_samples: usize) -> CombatConvertOptions {
    CombatConvertOptions {
        capture: built.capture.clone(),
        manifest: built.manifest.clone(),
        out: built.out.clone(),
        min_samples,
    }
}

fn rows(out: &Path, tag: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(out.join(format!("combat-{tag}.jsonl")))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn payload(row: &serde_json::Value) -> Vec<u8> {
    hex::decode(row["payload_hex"].as_str().unwrap()).unwrap()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The frame number of a row's `source_ref`.
fn frame_of(row: &serde_json::Value) -> u64 {
    let source = row["source_ref"].as_str().unwrap();
    source.rsplit_once('#').unwrap().1.parse().unwrap()
}

#[test]
fn a_kill_manifest_converts_and_the_attacker_is_replaced_in_place() {
    let built = build(None, "Chicken");
    let summary = convert_combat(&options(&built, 12)).unwrap();
    assert_eq!(
        summary.kills,
        [("K1".to_owned(), 8), ("K2".to_owned(), 4)],
        "the monster's spawn entry and the manifest's records"
    );
    assert_eq!(summary.records, 12);
    assert_eq!(
        (summary.actor_ids, summary.character_ids, summary.names),
        (3, 1, 0),
        "the attacker in the 0x06, the 0x18 echo and the 0x19; the character id of the 0x08"
    );
    let all = rows(&built.out, "synthetic");
    assert_eq!(all.len(), 12);

    // Per kill: the spawn entry first, then the records in capture order whatever the manifest's
    // order.
    for kill in ["K1", "K2"] {
        let mine: Vec<_> = all.iter().filter(|r| r["kill"] == kill).collect();
        assert_eq!(mine[0]["role"], "spawn");
        assert!(mine[1..].iter().all(|r| r["role"] == "record"));
        let frames: Vec<u64> = mine[1..].iter().map(|r| frame_of(r)).collect();
        assert!(frames.is_sorted(), "{kill}: {frames:?}");
    }

    // The monster's own entry only: its name and actor id are kept, the others are gone.
    let spawn: Vec<_> = all.iter().filter(|r| r["role"] == "spawn").collect();
    assert_eq!(spawn.len(), 2);
    for (row, (id, name)) in spawn.iter().zip([(CHICKEN, "Chicken"), (BEAST, "Beast")]) {
        let Ok(TcpMessage::ActorSpawnFullList(list)) = decode_tcp(Dir::S2C, &payload(row)) else {
            panic!("a spawn row is not a spawn list")
        };
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].actor_id, id);
        let short = list.entries[0].character.short_body.as_ref().unwrap();
        assert_eq!(short.player_name.to_ascii(), Some(name));
    }

    // The attacker's id is a placeholder in 0x06, 0x18 and 0x19, and nowhere is the original.
    let mut checked = 0;
    for row in &all {
        let bytes = payload(row);
        assert!(!contains(&bytes, &OWN_ACTOR_ID.to_le_bytes()), "{row}");
        assert!(!contains(&bytes, OWN_NAME.as_bytes()), "{row}");
        assert!(
            !contains(&bytes, &OWN_CHARACTER_ID.to_le_bytes()),
            "the character id is replaced: {row}"
        );
        if row["dir"] != "s2c" {
            continue;
        }
        match decode_tcp(Dir::S2C, &bytes) {
            Ok(TcpMessage::PlayerAttackEvent(m)) => {
                assert_eq!(m.attacker_actor_id, FIRST_PLACEHOLDER);
                assert_eq!(m.target_actor_id, CHICKEN);
                checked += 1;
            }
            Ok(TcpMessage::SkillCastPhaseBroadcast(m)) => {
                assert_eq!(m.caster_actor_id, FIRST_PLACEHOLDER, "one attacker, one id");
                assert_eq!(m.secondary_target_actor_id, Some(BEAST));
                checked += 1;
            }
            Ok(TcpMessage::ActorStateFlagBroadcast(m)) => {
                assert_eq!((m.state_flag, m.actor_id), (1, FIRST_PLACEHOLDER));
                checked += 1;
            }
            Ok(TcpMessage::NameMessageHp2(m)) => {
                assert!(
                    [CHICKEN, BEAST].contains(&m.actor_id),
                    "the monster is kept"
                );
                checked += 1;
            }
            _ => {}
        }
    }
    assert_eq!(checked, 5, "vacuum: 0x06, 0x18, 0x19 and two 0x15 compared");

    // The own MP update (it came in a compression envelope): the character id is another one of
    // the same digit count, the values are kept.
    let mp: Vec<_> = all.iter().filter(|r| r["opcode"] == 0x08).collect();
    assert_eq!(mp.len(), 1);
    assert_eq!(mp[0]["enveloped"], true);
    let Ok(TcpMessage::PartyMemberMpUpdate(update)) = decode_tcp(Dir::S2C, &payload(mp[0])) else {
        panic!("not an MP update")
    };
    assert_ne!(update.character_id, OWN_CHARACTER_ID);
    assert_eq!(update.character_id.to_string().len(), 6);
    assert_eq!((update.max_mp, update.mp), (1914, 1634), "values are kept");

    // Every other record is byte for byte what the capture holds.
    let raw = |dir: &str, opcode: u64| {
        all.iter()
            .find(|r| r["dir"] == dir && r["opcode"] == opcode && r["role"] == "record")
            .map(payload)
            .unwrap()
    };
    assert_eq!(
        raw("c2s", 0x06),
        client_0x06(CHICKEN),
        "a client record: raw"
    );
    assert_eq!(
        raw("c2s", 0x19),
        targeted_cast(BEAST),
        "a client record: raw"
    );
    assert_eq!(raw("c2s", 0x18), [0x18, 0x01]);
    assert_eq!(raw("s2c", 0x34), durability());
    assert_eq!(
        raw("s2c", 0x15),
        name_message(1, -20, "Chicken", CHICKEN, 0)
    );

    // The source reference is the frame that completes the record.
    assert!(all.iter().all(|r| {
        r["source_ref"]
            .as_str()
            .unwrap()
            .starts_with("zone-synthetic.pcapng#")
    }));

    // fixtures.toml: the table of the manifest's tag with the vacuum bound; the fixture loads.
    let toml_text = std::fs::read_to_string(built.out.join("fixtures.toml")).unwrap();
    let table: toml::Table = toml_text.parse().unwrap();
    assert_eq!(table["build"].as_str(), Some("2026-12-04"));
    let own = &table["combat-synthetic"];
    assert_eq!(own["min_samples"].as_integer(), Some(12));
    assert_eq!(own["records"].as_integer(), Some(12));
    assert_eq!(own["kills"].as_integer(), Some(2));
    assert_eq!(own["records_per_kill"]["K1"].as_integer(), Some(8));
    assert_eq!(
        own["sanitization"]["attacker_actor_ids"].as_integer(),
        Some(3)
    );
    assert!(own["sanitization"]["method"].as_str().is_some());
    assert!(!toml_text.contains(OWN_NAME));
    let fixture = load_fixture_from(built.dir.path(), "out", "combat-synthetic").unwrap();
    assert_eq!((fixture.records.len(), fixture.min_samples), (12, 12));

    // Deterministic, and a second run replaces its own tables only.
    let again = std::fs::read_to_string(built.out.join("combat-synthetic.jsonl")).unwrap();
    convert_combat(&options(&built, 12)).unwrap();
    assert_eq!(
        std::fs::read_to_string(built.out.join("combat-synthetic.jsonl")).unwrap(),
        again
    );
    assert_eq!(
        std::fs::read_to_string(built.out.join("fixtures.toml")).unwrap(),
        toml_text
    );
}

#[test]
fn too_few_records_or_another_capture_are_refused_and_nothing_is_written() {
    let built = build(None, "Chicken");
    assert!(matches!(
        convert_combat(&options(&built, 13)),
        Err(ConvertError::TooFewSamples {
            records: 12,
            min_samples: 13,
            ..
        })
    ));
    assert!(matches!(
        convert_combat(&options(&built, 0)),
        Err(ConvertError::ZeroMinSamples)
    ));
    let other = built.dir.path().join("another.pcapng");
    std::fs::copy(&built.capture, &other).unwrap();
    let mut wrong = options(&built, 2);
    wrong.capture = other;
    assert!(matches!(
        convert_combat(&wrong),
        Err(ConvertError::BadRecord { .. })
    ));
    assert!(!built.out.exists(), "nothing was written");
    assert_eq!(MIN_SAMPLES_COMBAT, 1);
}

#[test]
fn combat_fixture_holds_no_capture_name_or_id() {
    // A client record without a catalog layout is written as raw bytes, so the scan is its only
    // guard: one that holds the own name, the own character id or the attacker's actor id is a
    // leak. The conversion is refused and nothing is written.
    let with = |tail: &[u8]| {
        let mut record = vec![0x06, 0x01, 0x01];
        record.extend(tail);
        record
    };
    for (what, leaky) in [
        ("name", with(OWN_NAME.as_bytes())),
        ("character id", with(&OWN_CHARACTER_ID.to_le_bytes())),
        ("actor id", with(&OWN_ACTOR_ID.to_le_bytes())),
    ] {
        let built = build(Some((Dir::C2S, leaky)), "Chicken");
        let refused = convert_combat(&options(&built, 1));
        assert!(
            matches!(refused, Err(ConvertError::Leak { .. })),
            "{what}: {refused:?}"
        );
        assert!(!built.out.exists(), "{what}: nothing was written");
    }

    // The same record without an identity converts.
    let clean = build(Some((Dir::C2S, with(&BEAST.to_le_bytes()))), "Chicken");
    assert_eq!(convert_combat(&options(&clean, 1)).unwrap().records, 13);
}

#[test]
fn the_monsters_own_movement_state_is_kept_as_captured() {
    // Phase 3 Task 20: a kill may list the monster's movement states; each is written unchanged.
    let state = movement_state(1, CHICKEN);
    let built = build(Some((Dir::S2C, state.clone())), "Chicken");
    let summary = convert_combat(&options(&built, 1)).unwrap();
    assert_eq!(summary.records, 13);
    let all = rows(&built.out, "synthetic");
    assert!(
        all.iter().any(|row| payload(row) == state),
        "the state is in the fixture as captured"
    );
}

#[test]
fn a_record_without_a_rule_or_about_another_actor_is_refused() {
    let refused = |extra: Option<(Dir, Vec<u8>)>, hp_name: &str| {
        let built = build(extra, hp_name);
        let result = convert_combat(&options(&built, 1));
        assert!(!built.out.exists(), "nothing was written");
        match result {
            Err(ConvertError::Layout { source_ref, reason }) => {
                assert_eq!(source_ref, "K1", "the error names the kill, never a value");
                reason
            }
            other => panic!("not refused as a layout error: {other:?}"),
        }
    };
    // A server record of a type the converter has no rule for (it may name other players).
    assert_eq!(
        refused(Some((Dir::S2C, own_record())), "Chicken"),
        "the converter has no rule for this server record"
    );
    // A server record no catalog layout decodes.
    let mut unknown = vec![0x6a];
    unknown.extend(OWN_NAME.as_bytes());
    assert_eq!(
        refused(Some((Dir::S2C, unknown.clone())), "Chicken"),
        "a server record does not match a catalog layout"
    );
    // A client record of an opcode outside the kill records.
    assert_eq!(
        refused(Some((Dir::C2S, unknown)), "Chicken"),
        "the converter has no rule for a client record of this opcode"
    );
    // A movement state that is not the monster's (Phase 3 Task 20): the attacker's own, a
    // stranger's.
    assert_eq!(
        refused(Some((Dir::S2C, movement_state(0, OWN_ACTOR_ID))), "Chicken"),
        "a movement state names another actor than the monster"
    );
    assert_eq!(
        refused(
            Some((Dir::S2C, movement_state(1, STRANGER_ACTOR_ID))),
            "Chicken"
        ),
        "a movement state names another actor than the monster"
    );
    // The monster's id under the players' kind (K148: one id may name an actor of each kind).
    assert_eq!(
        refused(Some((Dir::S2C, movement_state(0, CHICKEN))), "Chicken"),
        "a movement state names another actor than the monster"
    );
    // A record about an actor that is neither the attacker nor the target: another player's
    // s2c 0x18.
    assert_eq!(
        refused(Some((Dir::S2C, actor_flag(STRANGER_ACTOR_ID))), "Chicken"),
        "a record names an actor that is neither the attacker nor the target"
    );
    // A second attacker in the kill's hit records.
    let mut other_attack = PlayerAttackEvent::decode(&attack(CHICKEN)).unwrap();
    other_attack.attacker_actor_id = STRANGER_ACTOR_ID;
    assert_eq!(
        refused(
            Some((Dir::S2C, enc(TcpMessage::PlayerAttackEvent(other_attack)))),
            "Chicken"
        ),
        "the hit records of the kill name more than one attacker or target"
    );
    // The HP message about the monster must carry the monster's own name.
    assert_eq!(
        refused(None, "Stranger"),
        "a name message about the target does not carry the monster's name"
    );
}

#[test]
fn a_stream_without_the_own_character_record_is_refused() {
    // The leak scan looks for the identities the stream itself names. A stream that does not hold
    // its own character's record (a capture that began after the login) names none, so nothing of
    // it is written.
    let mut zone = Zone::new(22_000);
    let spawn = zone.s2c(&spawn_list());
    let hit = zone.s2c_pair(
        &name_message(1, -20, "Chicken", CHICKEN, 0),
        &attack(CHICKEN),
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("zone-late.pcapng"), zone.finish()).unwrap();
    std::fs::write(
        dir.path().join("manifest.toml"),
        format!(
            "build = \"2026-12-04\"
capture = \"zone-late.pcapng\"
tag = \"late\"

[[kill]]
id = \"K1\"
spawn = {spawn}
records = [\"s2c {hit} 0x15/0x02\", \"s2c {hit} 0x06\"]
"
        ),
    )
    .unwrap();
    let refused = convert_combat(&CombatConvertOptions {
        capture: dir.path().join("zone-late.pcapng"),
        manifest: dir.path().join("manifest.toml"),
        out: dir.path().join("out"),
        min_samples: 1,
    });
    assert!(
        matches!(
            &refused,
            Err(ConvertError::Layout { source_ref, reason })
                if source_ref == "K1"
                    && *reason == "the kill's stream does not hold the own character's record: its identities are unknown"
        ),
        "{refused:?}"
    );
    assert!(!dir.path().join("out").exists());
}

#[test]
fn the_name_of_a_message_about_the_attacker_is_replaced_in_place() {
    // A buff cast on oneself: the HP message is about the attacker and carries the attacker's own
    // name. Name and actor id are replaced, with a name of the same length; the value stays.
    let mut zone = Zone::new(22_000);
    zone.s2c(&own_record());
    let spawn = zone.s2c(&spawn_list());
    let hit = zone.s2c_pair(
        &name_message(1, -20, "Chicken", CHICKEN, 0),
        &attack(CHICKEN),
    );
    let chosen = zone.s2c(&name_message(0, 2000, OWN_NAME, OWN_ACTOR_ID, 6154));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("zone-self.pcapng"), zone.finish()).unwrap();
    std::fs::write(
        dir.path().join("manifest.toml"),
        format!(
            "build = \"2026-12-04\"\ncapture = \"zone-self.pcapng\"\ntag = \"self\"\n\n[[kill]]\nid = \"K1\"\nspawn = {spawn}\nrecords = [\"s2c {hit} 0x15/0x02\", \"s2c {hit} 0x06\", \"s2c {chosen} 0x15/0x02\"]\n"
        ),
    )
    .unwrap();
    let summary = convert_combat(&CombatConvertOptions {
        capture: dir.path().join("zone-self.pcapng"),
        manifest: dir.path().join("manifest.toml"),
        out: dir.path().join("out"),
        min_samples: 1,
    })
    .unwrap();
    assert_eq!((summary.names, summary.actor_ids), (1, 2));
    let all = rows(&dir.path().join("out"), "self");
    let mut named = 0;
    for row in &all {
        let bytes = payload(row);
        assert!(!contains(&bytes, OWN_NAME.as_bytes()));
        if let Ok(TcpMessage::NameMessageHp2(m)) = decode_tcp(Dir::S2C, &bytes)
            && m.actor_id == FIRST_PLACEHOLDER
        {
            assert_eq!(m.name.as_bytes().len(), OWN_NAME.len());
            assert!(m.name.to_ascii().is_some_and(|n| n != OWN_NAME));
            assert_eq!(
                (m.scope, m.attached_value, m.hp),
                (0, 2000, 6154),
                "the values stay"
            );
            named += 1;
        }
    }
    assert_eq!(named, 1);
}

/// The outcome of converting the one kill `K1` of `zone`, whose manifest names `records` and the
/// spawn list at frame `spawn`: the number of records written, or the reason of the refusal
/// (nothing may be written then).
fn one_kill(zone: Zone, spawn: u64, records: &[String]) -> Result<usize, &'static str> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("zone-one.pcapng"), zone.finish()).unwrap();
    let listed: Vec<String> = records.iter().map(|r| format!("{r:?}")).collect();
    std::fs::write(
        dir.path().join("manifest.toml"),
        format!(
            "build = \"2026-12-04\"
capture = \"zone-one.pcapng\"
tag = \"one\"

[[kill]]
id = \"K1\"
spawn = {spawn}
records = [{}]
",
            listed.join(", ")
        ),
    )
    .unwrap();
    let refused = convert_combat(&CombatConvertOptions {
        capture: dir.path().join("zone-one.pcapng"),
        manifest: dir.path().join("manifest.toml"),
        out: dir.path().join("out"),
        min_samples: 1,
    });
    match refused {
        Ok(_) => Ok(rows(&dir.path().join("out"), "one").len()),
        Err(ConvertError::Layout { source_ref, reason }) => {
            assert!(!dir.path().join("out").exists(), "nothing was written");
            assert_eq!(source_ref, "K1", "the error names the kill, never a value");
            Err(reason)
        }
        // Never the error text: it could hold a value of the stream.
        Err(_) => panic!("refused, but not as a layout error"),
    }
}

#[test]
fn a_name_the_sanitizer_cannot_replace_is_refused() {
    // A name of separators only (no letter, digit or non-ASCII byte) comes back from the
    // sanitizer as it went in, and the leak scan does not know it. Written as it is, it would be
    // a player's name in a fixture: the kill is refused (G-Q-32, fail closed). A name of code-page
    // letters gets the fixed name form since Phase 3 Task 26 fix round 3 (review S-1).
    let mut zone = Zone::new(22_000);
    zone.s2c(&own_record());
    let spawn = zone.s2c(&spawn_list());
    let hit = zone.s2c_pair(
        &name_message(1, -20, "Chicken", CHICKEN, 0),
        &attack(CHICKEN),
    );
    let mut about_self =
        NameMessageHp2::decode(&name_message(0, 2000, OWN_NAME, OWN_ACTOR_ID, 6154)).unwrap();
    about_self.name = AnsiString::from_bytes(b"_._".to_vec());
    let chosen = zone.s2c(&enc(TcpMessage::NameMessageHp2(about_self)));
    assert_eq!(
        one_kill(
            zone,
            spawn,
            &[
                format!("s2c {hit} 0x15/0x02"),
                format!("s2c {hit} 0x06"),
                format!("s2c {chosen} 0x15/0x02"),
            ]
        ),
        Err("the name of a message about the attacker could not be replaced")
    );
}

#[test]
fn a_client_record_aimed_at_a_unit_that_is_no_monster_is_refused() {
    // A client record without a catalog layout is written byte for byte, and the leak scan knows
    // names, character ids and the attackers' actor ids only. A manifest that names a c2s 0x06
    // aimed at another unit of the stream (a player, a pet, an NPC) would write that unit's actor
    // id: refused.
    let mut pet = monster(STRANGER_ACTOR_ID, "Vexalonius", 60, 5000);
    pet.character.unit_type = UnitType::UnitPet;
    let list = enc(TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![monster(CHICKEN, "Chicken", 4, 20), pet],
    }));
    let built = |aimed_at: u64| {
        let mut zone = Zone::new(22_000);
        zone.s2c(&own_record());
        let spawn = zone.s2c(&list);
        let stray = zone.c2s(&client_0x06(aimed_at));
        let hit = zone.s2c_pair(
            &name_message(1, -20, "Chicken", CHICKEN, 0),
            &attack(CHICKEN),
        );
        let records = vec![
            format!("c2s {stray} 0x06"),
            format!("s2c {hit} 0x15/0x02"),
            format!("s2c {hit} 0x06"),
        ];
        (zone, spawn, records)
    };
    let (zone, spawn, records) = built(STRANGER_ACTOR_ID);
    assert_eq!(
        one_kill(zone, spawn, &records),
        Err("a client record holds the actor id of a unit that is not a monster")
    );
    // The same stream with the record aimed at the kill's target converts: the monster's spawn
    // entry and the three records.
    let (zone, spawn, records) = built(CHICKEN);
    assert_eq!(one_kill(zone, spawn, &records), Ok(4));
}

#[test]
fn malformed_input_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    // A stream of garbage records: a cut spawn list with a huge count, an envelope with a broken
    // zlib stream, a name message cut after its opcode, an unknown opcode, a cut client record.
    let mut zone = Zone::new(22_000);
    let list = zone.s2c(&[0x03, 0x05, 0xff, 0xff, 0xff, 0x7f]);
    zone.s2c(&[0x04, 0x20, 0x00, 0x00, 0x01, 0x02]);
    let name = zone.s2c(&[0x15]);
    zone.s2c(&[0xee, 0x01, 0x02]);
    let cut = zone.c2s(&[0x06]);
    zone.s2c_split(&own_record());
    let file = zone.finish();
    let capture = dir.path().join("zone-garbage.pcapng");
    std::fs::write(&capture, &file).unwrap();
    let report = walk_tcp(&capture, Some(0..=u64::MAX)).unwrap();
    assert!(report.contains("zone port 22000"));
    assert!(
        report.contains("open: no catalog layout decodes it"),
        "the walker report lacks the expected line (the report is not printed)"
    );
    assert!(
        report.contains("s2c 0xee: 1"),
        "the unknown opcode is not counted"
    );

    // A capture cut in the middle of a packet block is refused or walked, never a panic.
    for cut in [file.len() - 3, file.len() / 2, 40, 0] {
        let path = dir.path().join(format!("cut-{cut}.pcapng"));
        std::fs::write(&path, &file[..cut]).unwrap();
        let _ = walk_tcp(&path, Some(0..=u64::MAX));
    }
    // Not a capture at all.
    let junk = dir.path().join("junk.pcapng");
    std::fs::write(&junk, b"not a capture").unwrap();
    assert!(walk_tcp(&junk, None).is_err());

    // A manifest that names a frame the capture does not hold, garbage records, or is not a
    // manifest: refused, nothing written.
    let out = dir.path().join("out");
    let convert = |manifest: &str| {
        std::fs::write(dir.path().join("m.toml"), manifest).unwrap();
        convert_combat(&CombatConvertOptions {
            capture: capture.clone(),
            manifest: dir.path().join("m.toml"),
            out: out.clone(),
            min_samples: 1,
        })
    };
    let head = "build = \"2026-12-04\"\ncapture = \"zone-garbage.pcapng\"\ntag = \"g\"\n\n";
    let missing = convert(&format!(
        "{head}[[kill]]\nid = \"K1\"\nspawn = {list}\nrecords = [\"s2c 99 0x06\"]\n"
    ));
    assert!(
        matches!(missing, Err(ConvertError::Layout { .. })),
        "{missing:?}"
    );
    let garbage = convert(&format!(
        "{head}[[kill]]\nid = \"K1\"\nspawn = {list}\nrecords = [\"s2c {list} 0x03/0x05\", \"s2c {name} 0x15\", \"c2s {cut} 0x06\"]\n"
    ));
    assert!(
        matches!(garbage, Err(ConvertError::Layout { .. })),
        "{garbage:?}"
    );
    for body in [
        "",
        "kill = 3",
        "[[kill]]\nid = \"K1\"\nspawn = 1\nrecords = [\"s2c x 0x06\"]\n",
    ] {
        assert!(convert(body).is_err(), "{body}");
    }
    assert!(
        convert(&format!(
            "{head}[[kill]]\nid = \"K1\"\nspawn = 1\nrecords = []\n"
        ))
        .is_err()
    );
    assert!(!out.exists());
}
