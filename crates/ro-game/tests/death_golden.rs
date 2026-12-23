//! Death and revive on the wire against the captures (plan Phase 3 Task 26 fix rounds 1 and 2,
//! reviews I-3 and N-1; R-PROTO-8, R-TEST-3/4): every captured `DeathNotify` field (on a spawned
//! monster's channel, whose RPCs are `NPC_C`'s, and on a player's pawn), `RespawnClient` field and
//! `ClinetNativeDeatNotice` field is written again by the server's writers (the entity's own
//! `death_notify` and `death_notice`, R-PROTO-6) with the class net cache the UDP session uses, and
//! must be the captured bits: the field index, the packed parameter size and the parameters. No
//! tolerance; the sample counts come first.
//!
//! - `tests/golden/2026-12-04/phase3/official/udp-death.jsonl`: the official session 2026-12-12
//!   (`ro-pcap convert-death`): 35 monster deaths, the observation character's death and its
//!   respawn.
//! - `tests/golden/2026-12-04/phase3/existing/udp-death.jsonl`: the 2026-12-06 captures D6A (the
//!   14 PvP death notices of Death Valley, both names replaced by placeholders of the same length,
//!   K125) and D6B (3 monster deaths).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[allow(
    dead_code,
    reason = "the combat tests' world; this test uses its monster only"
)]
#[path = "combat/world.rs"]
mod world;

use std::path::Path;

use glam::Vec3;
use ro_bitstream::{BitReader, BitWriter};
use ro_game::effect::Effect;
use ro_game::npc::replicated::RPC_NET_CACHE_CLASS;
use ro_game::player::Player;
use ro_game::unit::UnitRef;
use ro_net_ue::rpc::{read_field_header, write_rpc};
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, udp};
use serde_json::Value;

/// The captured fields of the official session 2026-12-12: 35 + 1 `DeathNotify`, 1 `RespawnClient`.
const OFFICIAL: usize = 37;
/// The captured fields of the 2026-12-06 captures: D6A's 14 `ClinetNativeDeatNotice`, D6B's 3
/// `DeathNotify`.
const EXISTING: usize = 17;
/// Of them, the death notices.
const NOTICES: usize = 14;

/// A `RepContext` that takes every reference.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

fn bits_of(bytes: &[u8], n: usize) -> Vec<bool> {
    let mut r = BitReader::new(bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

/// The bits of one RPC field of an object of `class`, as the session writes it.
fn field<R: Rpc>(rpc: &R, class: &ClassInfo) -> Vec<bool> {
    let mut w = BitWriter::new();
    write_rpc(rpc, class, &mut AnyRefs, &mut w).unwrap();
    let n = w.num_bits();
    bits_of(&w.finish(false), n)
}

/// The captured notice's values: who died where, of which nation, and who killed them.
fn notice_of(record: &Value, n: usize) -> pawn::ClinetNativeDeatNoticeParams {
    let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
    let mut r = BitReader::new(&bytes, n);
    read_field_header(&mut r, &udp::MODULAR_PLAYER_CHARACTER_C).unwrap();
    let notice = pawn::ClinetNativeDeatNoticeParams::decode(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    notice
}

/// A player named and placed as the captured notice says, of the captured nation.
fn named(name: Option<&ro_protocol::FString>, nation: Option<ro_content::Nation>) -> Player {
    let mut p = common::player(&common::warrior_row(), 1);
    p.name = name.unwrap().to_text().unwrap();
    p.nation = nation.unwrap();
    p
}

/// The f32 a captured location component was sent from (the server's positions are f32).
fn f32_of(component: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation, reason = "checked to be exact below")]
    let narrow = component as f32;
    assert_eq!(f64::from(narrow), component, "a location is not an f32");
    narrow
}

/// The death notice the server writes for the captured death: the dead player, placed where the
/// capture says, killed by the captured killer.
fn death_notice(
    captured: &pawn::ClinetNativeDeatNoticeParams,
) -> pawn::ClinetNativeDeatNoticeParams {
    let mut dead = named(
        captured.deat_player_name.as_ref(),
        captured.bpp_deat_nation_pf,
    );
    let at = captured.location_pf.unwrap();
    dead.unit.position = Vec3::new(f32_of(at.x), f32_of(at.y), f32_of(at.z));
    dead.unit.health = 0;
    let killer = named(
        captured.killer_actor.as_ref(),
        captured.bpp_killer_nation_pf,
    );
    dead.death_notice(&killer)
}

// covers: rpc:NPC_C.DeathNotify rpc:ModularPlayerCharacter_C.DeathNotify rpc:ModularPlayerCharacter_C.RespawnClient rpc:ModularPlayerCharacter_C.ClinetNativeDeatNotice
#[test]
fn death_and_respawn_fields_are_the_captured_bits() {
    // A monster killed and a player at HP 0: the writers' own values.
    let mut w = world::World::new(world::content(1500), 1);
    let npc = UnitRef::Npc(w.npc);
    w.apply(vec![Effect::Kill {
        unit: npc,
        killer: None,
    }]);
    let monster = w.monster().death_notify();
    let mut dead = common::player(&common::warrior_row(), 1);
    dead.unit.health = 0;
    let player = dead.death_notify();
    let pawn_class = &udp::MODULAR_PLAYER_CHARACTER_C;
    for (fixture, expected) in [("official", OFFICIAL), ("existing", EXISTING)] {
        let fx = load_fixture_from(&golden_root(), fixture, "udp-death").unwrap();
        let mut compared = 0;
        let mut notices = 0;
        for record in &fx.records {
            let class = record["class"].as_str().unwrap();
            let rpc = record["rpc"].as_str().unwrap();
            let n = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
            let captured = bits_of(&hex::decode(record["hex"].as_str().unwrap()).unwrap(), n);
            let ours = match (class, rpc) {
                ("BP_NPC_Base_C", "DeathNotify") => {
                    assert_eq!(record["rpc_class"], "NPC_C");
                    field(&monster, RPC_NET_CACHE_CLASS)
                }
                ("ModularPlayerCharacter_C", "DeathNotify") => field(&player, pawn_class),
                ("ModularPlayerCharacter_C", "RespawnClient") => {
                    field(&pawn::RespawnClientParams {}, pawn_class)
                }
                ("ModularPlayerCharacter_C", "ClinetNativeDeatNotice") => {
                    notices += 1;
                    field(&death_notice(&notice_of(record, n)), pawn_class)
                }
                other => panic!("an unexpected record {other:?}"),
            };
            assert_eq!(ours, captured, "{}", record["source_ref"]);
            compared += 1;
        }
        assert_eq!(compared, expected, "{fixture}");
        if fixture == "existing" {
            assert_eq!(notices, NOTICES);
        }
        assert_non_vacuous(compared, &fx);
    }
}
