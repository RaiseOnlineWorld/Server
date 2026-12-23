//! The recorded samples of the parity tests (Phase 3 Task 34), read from the sanitized fixtures
//! under `tests/golden/2026-12-04/phase3/` (K125, K156): nothing of a capture is read here.
//!
//! | Fixture | Writer | Tests |
//! |---|---|---|
//! | `existing/combat-{d6b,s3}.jsonl` (the 12 lethal hits of `observation-offline.md` §1.2) | Task 15a, `ro-pcap convert-combat` | P-LB |
//! | `official/udp-progression.jsonl` (19 kills and the death of 2026-12-12) | Task 27, `ro-pcap convert-progression` | P-EXP |
//! | `official/combat-sit.jsonl` (the sit of 2026-12-12) | Task 29, `ro-pcap convert-combat` | P-REG |
//! | `official/combat-m1.jsonl` (the hits of the tested P-DMG group of 2026-12-12) | Task 34, `ro-pcap convert-combat` with `manifest-m1.toml` | P-DMG, P-LB |
//! | `drop-sample/drop-sample.jsonl` (one record per complete kill of M2) | Task 12b | P-DROP, P-GOLD |
//!
//! A fixture that is missing is an error (R-TEST-2: red, never skipped); the counts compared go
//! through the fixture's own lower bound as well (`ro_pcap::assert_non_vacuous`, R-TEST-3).

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use std::path::{Path, PathBuf};

use ro_bitstream::BitReader;
use ro_game::posture::SIT_FLAG;
use ro_pcap::{Fixture, load_fixture_from};
use ro_protocol::rpcs::modular_player_character_c::{ChangeExpClinetParams, UpdateExpClinetParams};
use ro_protocol::tcp::SitDownRequest;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use serde_json::Value;

use crate::ports::Kind;

/// The skill id of `Superior Impact`.
const SUPERIOR_IMPACT: u32 = 30_156_912;

/// The fixtures of the Phase 3 recordings.
pub fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

/// A fixture, or a failure that names the task whose recording it waits for.
pub fn fixture(dir: &str, name: &str, waits_for: &str) -> Fixture {
    load_fixture_from(&golden_root(), dir, name).unwrap_or_else(|e| {
        panic!("the parity sample `{dir}/{name}` is not recorded ({waits_for}): {e}")
    })
}

/// The frame of a record (`<capture>#<frame>`).
fn frame_of(record: &Value) -> u64 {
    record["source_ref"]
        .as_str()
        .and_then(|s| s.rsplit_once('#'))
        .and_then(|(_, f)| f.parse().ok())
        .expect("a record names its frame")
}

/// One record of a combat fixture: its direction, its frame and its decrypted bytes.
pub type Record = (Dir, u64, Vec<u8>);
/// One kill of a combat fixture: its id and its records in capture order.
pub type Kill = (String, Vec<Record>);
/// One attack record of a kill: its index among the kill's records, its frame, its target, its
/// kind, and whether an HP message is paired with it.
type Attack = (usize, u64, u64, Kind, bool);

/// The decoded TCP records of a combat fixture, per kill in fixture order.
pub fn combat_kills(fx: &Fixture) -> Vec<Kill> {
    let mut kills: Vec<Kill> = Vec::new();
    for record in &fx.records {
        let kill = record["kill"].as_str().expect("a kill id").to_owned();
        let dir = if record["dir"] == "c2s" {
            Dir::C2S
        } else {
            Dir::S2C
        };
        let bytes = hex::decode(record["payload_hex"].as_str().expect("a payload")).unwrap();
        let entry = (dir, frame_of(record), bytes);
        match kills.last_mut() {
            Some((id, records)) if *id == kill => records.push(entry),
            _ => kills.push((kill, vec![entry])),
        }
    }
    kills
}

/// One damage record of a monster (s2c 0x15/0x02 about it) with the attack that dealt it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// The kill (fight) of the fixture.
    pub kill: String,
    /// The frame of the record.
    pub frame: u64,
    /// The attack kind: the server's attack event (0x06) or its `Superior Impact` hit (0x19) in
    /// the same frame.
    pub kind: Kind,
    /// The HP the record attributes to the hit (`−attached_value`).
    pub value: i64,
    /// The monster's HP after it.
    pub hp_after: i64,
    /// The monster's display name.
    pub target: String,
}

impl Hit {
    /// A lethal hit: its value is the HP the target had, a lower bound of the damage (§8.9).
    pub fn is_lethal(&self) -> bool {
        self.hp_after == 0
    }
}

/// The hits a combat fixture's kills hold: every s2c 0x15/0x02 that takes HP from a unit, paired
/// with the server's attack record naming that unit as its target: the attack event 0x06 of the
/// same frame (it follows the HP message), else the latest earlier `Superior Impact` hit 0x19 not
/// yet paired (its HP message may complete in a later TCP frame, mining §3). An HP message without
/// such an attack (a damage-over-time tick, a hit taken) is not a hit dealt.
pub fn hits(fx: &Fixture) -> Vec<Hit> {
    let mut out = Vec::new();
    for (kill, records) in combat_kills(fx) {
        // The attacks of the kill: (record index, frame, target, kind, paired).
        let mut attacks: Vec<Attack> = Vec::new();
        for (at, (dir, frame, bytes)) in records.iter().enumerate() {
            if *dir != Dir::S2C {
                continue;
            }
            match decode_tcp(Dir::S2C, bytes) {
                Ok(TcpMessage::PlayerAttackEvent(e)) => {
                    attacks.push((at, *frame, e.target_actor_id, Kind::Basic, false));
                }
                Ok(TcpMessage::SkillCastPhaseBroadcast(c)) if c.skill_id == SUPERIOR_IMPACT => {
                    if let Some(target) = c.secondary_target_actor_id {
                        attacks.push((at, *frame, target, Kind::SuperiorImpact, false));
                    }
                }
                _ => {}
            }
        }
        for (at, (dir, frame, bytes)) in records.iter().enumerate() {
            if *dir != Dir::S2C {
                continue;
            }
            let Ok(TcpMessage::NameMessageHp2(m)) = decode_tcp(Dir::S2C, bytes) else {
                continue;
            };
            if m.attached_value >= 0 {
                continue;
            }
            let same_frame = attacks
                .iter()
                .position(|a| !a.4 && a.1 == *frame && a.2 == m.actor_id && a.3 == Kind::Basic);
            let earlier = || {
                attacks
                    .iter()
                    .rposition(|a| !a.4 && a.0 < at && a.2 == m.actor_id)
            };
            let Some(i) = same_frame.or_else(earlier) else {
                continue;
            };
            attacks[i].4 = true;
            out.push(Hit {
                kill: kill.clone(),
                frame: *frame,
                kind: attacks[i].3,
                value: -i64::from(m.attached_value),
                hp_after: i64::from(m.hp),
                target: String::from_utf8_lossy(m.name.as_bytes()).into_owned(),
            });
        }
    }
    out
}

/// The parameters of a captured RPC field: the last `param_bits` of its `bits`.
fn params<'a>(record: &Value, bytes: &'a [u8]) -> BitReader<'a> {
    let bits = usize::try_from(record["bits"].as_u64().expect("bits")).unwrap();
    let param_bits = usize::try_from(record["param_bits"].as_u64().expect("param_bits")).unwrap();
    let mut r = BitReader::new(bytes, bits);
    for _ in 0..(bits - param_bits) {
        r.read_bit().unwrap();
    }
    r
}

/// One experience change of the recorded character: its frame, the change and the new total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpChange {
    /// The frame of both records.
    pub frame: u64,
    /// `ChangeExpClinet.iExp`.
    pub change: i64,
    /// `UpdateExpClinet.iExp`.
    pub total: i64,
}

/// The experience changes of a progression fixture: each `UpdateExpClinet` with the
/// `ChangeExpClinet` of the same frame, in order.
pub fn exp_changes(fx: &Fixture) -> Vec<ExpChange> {
    let mut totals: Vec<(u64, i64)> = Vec::new();
    let mut out = Vec::new();
    for record in &fx.records {
        let bytes = hex::decode(record["hex"].as_str().expect("hex")).unwrap();
        let mut r = params(record, &bytes);
        let frame = frame_of(record);
        match record["rpc"].as_str() {
            Some("UpdateExpClinet") => {
                let p = UpdateExpClinetParams::decode(&mut r).unwrap();
                totals.push((frame, p.i_exp.unwrap_or(0)));
            }
            Some("ChangeExpClinet") => {
                let p = ChangeExpClinetParams::decode(&mut r).unwrap();
                let (at, total) = totals.pop().expect("the total comes first");
                assert_eq!(at, frame, "the two records of one change share their frame");
                out.push(ExpChange {
                    frame,
                    change: p.i_exp.unwrap_or(0),
                    total,
                });
            }
            _ => {}
        }
    }
    out
}

/// One regeneration record of the sitter: HP or MP after the tick and its maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vital {
    /// The frame.
    pub frame: u64,
    /// HP (or MP) after.
    pub value: i32,
    /// Its maximum.
    pub maximum: i32,
}

/// A sit of a sit fixture, split at its stand-up: the HP and MP records while sitting, then those
/// after the stand-up, in order.
///
/// **The stand-up** (§8.6): the client's stand-up record is not captured yet (`ro_game::posture`).
/// The sitting part ends at the first record that takes the sitter's state flag away from the sit
/// value: a c2s 0x18 other than the sit request, or an s2c 0x18 echo for the sitter whose flag is
/// not `posture::SIT_FLAG` (the echo carries the sub-opcode the client sent, catalog
/// `tcp:0x18`). Every accepted action of a sitter stands it up on our server too (`posture.rs`),
/// so any such change ends the sitting; the first capture of a stand-up confirms the record.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sit {
    /// The c2s 0x18/0x02 sit request is recorded.
    pub sat: bool,
    /// The sitter: the actor of the sit's s2c 0x18 echo.
    pub sitter: Option<u64>,
    /// The HP records while sitting.
    pub hp: Vec<Vital>,
    /// The MP records while sitting.
    pub mp: Vec<Vital>,
    /// A stand-up is recorded (the protocol's `#a7`; 2026-12-12 ended its sit with a town return).
    pub stood_up: bool,
    /// The HP records after the stand-up.
    pub standing_hp: Vec<Vital>,
    /// The MP records after the stand-up.
    pub standing_mp: Vec<Vital>,
}

impl Sit {
    /// Takes one record of the sit in capture order.
    fn take(&mut self, dir: Dir, frame: u64, bytes: &[u8]) {
        let vital = |value: u32, maximum: u32| Vital {
            frame,
            value: i32::try_from(value).unwrap(),
            maximum: i32::try_from(maximum).unwrap(),
        };
        match decode_tcp(dir, bytes) {
            Ok(TcpMessage::SitDownRequest(_)) => self.sat = true,
            Ok(TcpMessage::ActorStateFlagBroadcast(m)) => {
                if m.state_flag == SIT_FLAG && self.sitter.is_none() {
                    self.sitter = Some(m.actor_id);
                } else if self.sitter == Some(m.actor_id) && m.state_flag != SIT_FLAG {
                    self.stood_up = true;
                }
            }
            Ok(TcpMessage::PartyMemberHpUpdate(m)) => {
                let v = vital(m.hp, m.max_hp);
                if self.stood_up {
                    self.standing_hp.push(v);
                } else {
                    self.hp.push(v);
                }
            }
            Ok(TcpMessage::PartyMemberMpUpdate(m)) => {
                let v = vital(m.mp, m.max_mp);
                if self.stood_up {
                    self.standing_mp.push(v);
                } else {
                    self.mp.push(v);
                }
            }
            // Any other c2s 0x18 of the sitter's client after its sit.
            _ if dir == Dir::C2S && self.sat && bytes.first() == Some(&SitDownRequest::OPCODE) => {
                self.stood_up = true;
            }
            _ => {}
        }
    }
}

/// The sits of a sit fixture.
pub fn sits(fx: &Fixture) -> Vec<Sit> {
    combat_kills(fx)
        .into_iter()
        .map(|(_, records)| {
            let mut sit = Sit::default();
            for (dir, frame, bytes) in records {
                sit.take(dir, frame, &bytes);
            }
            sit
        })
        .collect()
}

/// One complete kill of the drop sample (§8.7): its place in kill order (1 … 300), the items the
/// box gave (one entry per item number received, a stack once), and the gold (`None` without a
/// gold entry). The record format Task 12b writes: `{"kill": n, "items": [item numbers],
/// "gold": amount or null, "source_ref": …}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropKill {
    /// 1 … 300.
    pub kill: u32,
    /// The item numbers received (the upgrade grade included).
    pub items: Vec<i64>,
    /// The gold received.
    pub gold: Option<i64>,
}

/// The kills of the drop sample, in kill order (Task 12b).
pub fn drop_sample() -> Vec<DropKill> {
    let fx = fixture(
        "drop-sample",
        "drop-sample",
        "session C of protocol §7, Task 12a/12b",
    );
    fx.records
        .iter()
        .map(|r| DropKill {
            kill: u32::try_from(r["kill"].as_u64().expect("kill")).unwrap(),
            items: r["items"]
                .as_array()
                .expect("items")
                .iter()
                .map(|i| i.as_i64().expect("an item number"))
                .collect(),
            gold: r["gold"].as_i64(),
        })
        .collect()
}
