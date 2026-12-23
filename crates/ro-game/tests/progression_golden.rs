//! Experience and level records on the wire against the captures (plan Phase 3 Task 27 fix round 1,
//! review I-1; R-PROTO-8, R-TEST-3/4): every captured `UpdateExpClinet`, `ChangeExpClinet`,
//! `ChangePlayerLvlMultiCast` and `ChangePlayerLevelMulticast` field is written again by the server's
//! writers (the player's own `update_exp`, `change_exp` and `level_multicast`, R-PROTO-6) with the
//! pawn's class net cache, and must be the captured bits: the field index, the packed parameter size
//! and the parameters. The values come from the session's own chain, not from the fixture: the
//! level-82 priest entered with 4,133,225,673, took 4692 per Mountain Harpie and 11956 from the one
//! Cunning Harpie through the kill's port (`exp::for_kill`) and the level loop (`level::apply`), and
//! lost 221,315,968 at its death (Task 26's port `death::exp_loss`, then `level::lose`, K142). No
//! tolerance; the sample counts come first.
//!
//! - `tests/golden/2026-12-04/phase3/official/udp-progression.jsonl`: the official session 2026-12-12
//!   (`ro-pcap convert-progression`): 19 kills and the death, `UpdateExpClinet` then
//!   `ChangeExpClinet` each (frames 39706 … 185019).
//! - `tests/golden/2026-12-04/phase3/existing/udp-progression.jsonl`: the 2026-12-06 capture D6B:
//!   another player's level-up to 58 seen by the observation character (frame 56309), the two
//!   multicasts in that order.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use ro_bitstream::{BitReader, BitWriter};
use ro_content::test_support::ContentBuilder;
use ro_content::{NpcStat, Stat, ValueStatus};
use ro_game::death::exp_loss;
use ro_game::progression::{exp, level};
use ro_net_ue::rpc::write_rpc;
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, udp};
use ro_util::{Exp, NpcId};

/// The captured fields of the official session: 20 `UpdateExpClinet` and 20 `ChangeExpClinet`.
const OFFICIAL: usize = 40;
/// The captured multicasts of D6B.
const EXISTING: usize = 2;
/// The observation priest's experience at its first entry (`official-session-mining.md` §2).
const ENTRY_EXP: i64 = 4_133_225_673;
/// Its level, and `LEVEL_UP[82]`.
const LEVEL: i32 = 82;
const MAX_EXP_82: i64 = 5_532_899_200;
/// The kills of the session in order (§8): a Mountain Harpie, the Cunning Harpie, 17 Mountain
/// Harpies.
const MOUNTAIN_HARPIE: f32 = 4692.0;
const CUNNING_HARPIE: f32 = 11_956.0;
/// The death's loss of the session (K142: 4 % of `LEVEL_UP[82]`): the vacuum check of the port's
/// result, which the chain below computes.
const OBSERVED_DEATH_LOSS: i64 = 221_315_968;
/// No premium in the session (K142: the account had none).
const NO_PREMIUM_RESTORE_PERCENT: u16 = 0;
/// The level of D6B's levelling player at frame 56309 (Task 15a report).
const D6B_LEVEL: i32 = 58;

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

/// The bits of one RPC field of the pawn, as the session writes it.
fn field<R: Rpc>(rpc: &R) -> Vec<bool> {
    let mut w = BitWriter::new();
    write_rpc(rpc, &udp::MODULAR_PLAYER_CHARACTER_C, &mut AnyRefs, &mut w).unwrap();
    let n = w.num_bits();
    bits_of(&w.finish(false), n)
}

fn monster(experience: f32) -> NpcStat {
    NpcStat {
        experience: Some(Stat {
            value: experience,
            status: ValueStatus::Observed,
        }),
        ..NpcStat::empty(NpcId(16_480))
    }
}

/// The fields the server writes for the session: per kill and for the death, `UpdateExpClinet`
/// with the new total and `ChangeExpClinet` with the change.
fn official_fields() -> Vec<(&'static str, Vec<bool>)> {
    let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .level(LEVEL, Exp(MAX_EXP_82))
        .build()
        .unwrap();
    let mut player = common::player(&common::warrior_row(), 1);
    player.level = LEVEL;
    player.exp = Exp(ENTRY_EXP);
    let mut kills = vec![MOUNTAIN_HARPIE, CUNNING_HARPIE];
    kills.extend([MOUNTAIN_HARPIE; 17]);
    let mut out = Vec::new();
    for experience in kills {
        // A solo kill: the killer's damage is the monster's total.
        let gain = exp::for_kill(&monster(experience), 16_480, 16_480);
        let outcome = level::apply(&player, gain, &content.levels, 85);
        assert_eq!(
            outcome.level, LEVEL,
            "no kill of the session crossed a level"
        );
        player.exp = outcome.exp;
        out.push(("UpdateExpClinet", field(&player.update_exp())));
        out.push((
            "ChangeExpClinet",
            field(&ro_game::player::Player::change_exp(outcome.credited.0)),
        ));
    }
    // The death at level 82 by a monster (re-review n-4: Task 26's port of K142, not a literal).
    let maximum = content
        .levels
        .maximum_experience(LEVEL, player.awake_level, 85)
        .unwrap();
    let loss = exp_loss::bounded(
        exp_loss::loss(
            u8::try_from(LEVEL).unwrap(),
            maximum,
            NO_PREMIUM_RESTORE_PERCENT,
            false,
            &content.mechanics,
        ),
        player.exp,
    );
    assert_eq!(loss, Exp(OBSERVED_DEATH_LOSS));
    let before = player.exp;
    player.exp = level::lose(before, loss);
    out.push(("UpdateExpClinet", field(&player.update_exp())));
    out.push((
        "ChangeExpClinet",
        field(&ro_game::player::Player::change_exp(
            player.exp.0 - before.0,
        )),
    ));
    out
}

/// The fields an observer gets for D6B's level-up: the two multicasts on the levelling pawn.
fn existing_fields() -> Vec<(&'static str, Vec<bool>)> {
    let mut player = common::player(&common::warrior_row(), 1);
    player.level = D6B_LEVEL;
    player.awake_level = 0;
    vec![
        (
            "ChangePlayerLvlMultiCast",
            field(&pawn::ChangePlayerLvlMultiCastParams {}),
        ),
        (
            "ChangePlayerLevelMulticast",
            field(&player.level_multicast().unwrap()),
        ),
    ]
}

// covers: rpc:ModularPlayerCharacter_C.UpdateExpClinet rpc:ModularPlayerCharacter_C.ChangeExpClinet rpc:ModularPlayerCharacter_C.ChangePlayerLvlMultiCast rpc:ModularPlayerCharacter_C.ChangePlayerLevelMulticast
#[test]
fn experience_and_level_fields_are_the_captured_bits() {
    for (fixture, expected, ours) in [
        ("official", OFFICIAL, official_fields()),
        ("existing", EXISTING, existing_fields()),
    ] {
        let fx = load_fixture_from(&golden_root(), fixture, "udp-progression").unwrap();
        assert_eq!(
            fx.records.len(),
            ours.len(),
            "{fixture}: one written field per record"
        );
        let mut compared = 0;
        for (record, (name, bits)) in fx.records.iter().zip(&ours) {
            assert_eq!(record["class"], "ModularPlayerCharacter_C");
            assert_eq!(
                record["rpc"].as_str().unwrap(),
                *name,
                "{}",
                record["source_ref"]
            );
            let n = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
            let captured = bits_of(&hex::decode(record["hex"].as_str().unwrap()).unwrap(), n);
            assert_eq!(bits, &captured, "{}", record["source_ref"]);
            compared += 1;
        }
        assert_eq!(compared, expected, "{fixture}");
        assert_non_vacuous(compared, &fx);
    }
}
