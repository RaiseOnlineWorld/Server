//! The property blocks of the spawned NPCs' channels in `ro-pcap walk-zone --npc-props` (Phase 3
//! Task 20, fix round 1: the evidence of `docs/phase-3/official-session-mining.md` §14 made
//! reproducible).
//!
//! Every property tape of a `BP_NPC_Base_C` actor (its open and every update) is read with the
//! generated codec and listed with its frame, its channel, whether it is an open, the names of its
//! fields and the values of an allowlist of fields that hold game state only: `hp`, `MaxHp`,
//! `bHidden`, `IsNpcSleep`, `RemoteViewPitch16`, `ReplicatedMovementMode`, `SpawnSSid` (the NPC
//! table id, which names the monster's template) and `IRep` (the NPC's actor id, which the TCP
//! damage and loot records carry), all game data (K125; K355 joins a monster's measured `MaxHp` and
//! hits to its template by them). Every other field is named, never shown (`SpawnerPlayerID` could
//! name a player). A session summary counts the updates by field set, the
//! `hp` updates (and those to 0), the `bHidden` updates and the opens of a hidden actor.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ro_bitstream::BitReader;
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::udp::BpNpcBaseCRep;

use super::AnyRefs;

/// What a session shows of the spawned NPCs' property tapes; off unless asked for.
#[derive(Default)]
pub(super) struct NpcProps {
    /// Whether the report lists them (`walk-zone --npc-props`).
    pub(super) on: bool,
    opens: usize,
    updates: usize,
    undecoded: usize,
    /// Updates by their field names.
    by_fields: BTreeMap<String, usize>,
    hp_updates: usize,
    hp_zero_updates: usize,
    hidden_true_updates: usize,
    hidden_false_updates: usize,
    hidden_opens: usize,
}

/// The values of the allowlisted fields a tape carries, as the report shows them.
fn values(v: &BpNpcBaseCRep) -> String {
    let mut text = String::new();
    let mut add = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = write!(text, " {name} {value}");
        }
    };
    add("hp", v.hp.value().map(ToString::to_string));
    add("MaxHp", v.max_hp.value().map(ToString::to_string));
    add("bHidden", v.b_hidden.value().map(ToString::to_string));
    add(
        "IsNpcSleep",
        v.is_npc_sleep.value().map(ToString::to_string),
    );
    add(
        "RemoteViewPitch16",
        v.remote_view_pitch16.value().map(ToString::to_string),
    );
    add(
        "ReplicatedMovementMode",
        v.replicated_movement_mode.value().map(ToString::to_string),
    );
    add("SpawnSSid", v.spawn_s_sid.value().map(ToString::to_string));
    add("IRep", v.i_rep.value().map(ToString::to_string));
    text
}

impl NpcProps {
    /// Reads one property tape of a spawned NPC's actor on `channel` (`open`: of its open bunch)
    /// and returns its report line; `None` when the walk does not list them.
    pub(super) fn tape(
        &mut self,
        frame: u64,
        channel: u32,
        open: bool,
        payload: &[u8],
        bits: usize,
    ) -> Option<String> {
        if !self.on {
            return None;
        }
        let mut r = BitReader::new(payload, bits);
        let Ok(tape) = BpNpcBaseCRep::read_props(&mut r, &mut AnyRefs) else {
            self.undecoded = self.undecoded.saturating_add(1);
            return Some(format!(
                "frame {frame}: spawned NPC channel {channel}: a property tape not read"
            ));
        };
        let names: Vec<&str> = tape
            .received
            .iter()
            .map(|i| BpNpcBaseCRep::CLASS.fields[i].name)
            .collect();
        let v = &tape.values;
        if open {
            self.opens = self.opens.saturating_add(1);
            if v.b_hidden.value() == Some(&true) {
                self.hidden_opens = self.hidden_opens.saturating_add(1);
            }
        } else {
            self.updates = self.updates.saturating_add(1);
            *self.by_fields.entry(names.join(",")).or_default() += 1;
            if let Some(hp) = v.hp.value() {
                self.hp_updates = self.hp_updates.saturating_add(1);
                if *hp == 0 {
                    self.hp_zero_updates = self.hp_zero_updates.saturating_add(1);
                }
            }
            match v.b_hidden.value() {
                Some(true) => self.hidden_true_updates = self.hidden_true_updates.saturating_add(1),
                Some(false) => {
                    self.hidden_false_updates = self.hidden_false_updates.saturating_add(1);
                }
                None => {}
            }
        }
        let kind = if open { "open" } else { "update" };
        Some(format!(
            "frame {frame}: spawned NPC channel {channel} {kind}: fields {names:?};{}",
            values(v)
        ))
    }

    /// The session summary; empty when the walk does not list them.
    pub(super) fn summary(&self) -> String {
        if !self.on {
            return String::new();
        }
        format!(
            "  spawned NPC property tapes: {} opens ({} of a hidden actor), {} updates ({} not read); hp updates {} (to 0: {}), bHidden updates true {} / false {}; updates by fields {:?}",
            self.opens,
            self.hidden_opens,
            self.updates,
            self.undecoded,
            self.hp_updates,
            self.hp_zero_updates,
            self.hidden_true_updates,
            self.hidden_false_updates,
            self.by_fields
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Replicated;

    fn tape(rep: &mut BpNpcBaseCRep) -> (Vec<u8>, usize) {
        let mask = rep.dirty_mask();
        let mut w = BitWriter::new();
        rep.write_props(&mut w, &mask, &mut AnyRefs).unwrap();
        let bits = w.num_bits();
        (w.finish(false), bits)
    }

    #[test]
    fn a_tape_lists_its_fields_and_only_the_allowlisted_values() {
        let mut props = NpcProps::default();
        let mut rep = BpNpcBaseCRep::default();
        rep.hp.set(0);
        rep.i_rep.set(905);
        rep.spawn_s_sid.set(70037);
        let (bytes, bits) = tape(&mut rep);
        // Off: nothing is listed.
        assert_eq!(props.tape(7, 4, false, &bytes, bits), None);
        props.on = true;
        let line = props.tape(7, 4, false, &bytes, bits).unwrap();
        assert!(line.contains("channel 4 update"), "{line}");
        assert!(line.contains("\"IRep\""), "the field is named: {line}");
        assert!(line.contains(" hp 0"), "{line}");
        assert!(
            line.contains(" SpawnSSid 70037"),
            "the template id is shown: {line}"
        );
        assert!(
            line.contains(" IRep 905"),
            "the actor id is shown (K355): {line}"
        );
        // The corpse's end and the respawn as the summary counts them.
        let mut hidden = BpNpcBaseCRep::default();
        hidden.b_hidden.set(true);
        let (bytes, bits) = tape(&mut hidden);
        props.tape(8, 4, false, &bytes, bits);
        let mut revived = BpNpcBaseCRep::default();
        revived.b_hidden.set(false);
        revived.hp.set(20);
        let (bytes, bits) = tape(&mut revived);
        props.tape(9, 4, false, &bytes, bits);
        let summary = props.summary();
        assert!(summary.contains("3 updates"), "{summary}");
        assert!(summary.contains("hp updates 2 (to 0: 1)"), "{summary}");
        assert!(
            summary.contains("bHidden updates true 1 / false 1"),
            "{summary}"
        );
        assert!(summary.contains("\"bHidden,hp\": 1"), "{summary}");
    }
}
