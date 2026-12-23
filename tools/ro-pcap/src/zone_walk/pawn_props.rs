//! The property tapes of the player pawns' channels in `ro-pcap walk-zone --pawn-props` (Phase 4
//! Task 23): how the official server tells its clients a stance (`m_bResHpType`) and a stealth
//! (`m_bInvisibilityType`).
//!
//! Every property tape of a `ModularPlayerCharacter_C` actor is read with the generated codec and
//! listed with its frame, its channel, whether it is an open, whose pawn it is (`own`: the pawn the
//! connection possesses, whose `RemoteRole` is the autonomous proxy; `other` a simulated proxy),
//! the names of its fields and the values of an allowlist: `m_bResHpType`, `m_bInvisibilityType`,
//! `SlectTargetIdle`, `ReplicatedMovementMode`. Every other field is named, never shown (`IRep` is a
//! player's actor id, K125). The tape's bits are shown only when every field is on the allowlist:
//! the source of the byte-exact tests of the stance and stealth updates.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ro_bitstream::BitReader;
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::udp::ModularPlayerCharacterCRep;

use super::AnyRefs;

/// The fields whose values the report may show.
const SHOWN: [&str; 4] = [
    "m_bResHpType",
    "m_bInvisibilityType",
    "SlectTargetIdle",
    "ReplicatedMovementMode",
];

/// The player pawns' property tapes; off unless asked for.
#[derive(Default)]
pub(super) struct PawnProps {
    /// Whether the report lists them (`walk-zone --pawn-props`).
    pub(super) on: bool,
    /// The channels whose pawn the connection possesses.
    own: BTreeSet<u32>,
}

impl PawnProps {
    /// Whether `channel` is the connection's own pawn's.
    pub(super) fn is_own(&self, channel: u32) -> bool {
        self.own.contains(&channel)
    }

    /// Reads one property tape of a player pawn on `channel` (`open`: of its open bunch) and
    /// returns its report line; `None` when the walk does not list them.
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
        let Ok(tape) = ModularPlayerCharacterCRep::read_props(&mut r, &mut AnyRefs) else {
            return Some(format!(
                "frame {frame}: player pawn channel {channel}: a property tape not read"
            ));
        };
        let v = &tape.values;
        if open {
            if v.remote_role.value() == Some(&ENetRole::RoleAutonomousProxy) {
                self.own.insert(channel);
            } else {
                self.own.remove(&channel);
            }
        }
        let names: Vec<&str> = tape
            .received
            .iter()
            .map(|i| ModularPlayerCharacterCRep::CLASS.fields[i].name)
            .collect();
        let mut text = String::new();
        let mut add = |name: &str, value: Option<String>| {
            if let Some(value) = value {
                let _ = write!(text, " {name} {value}");
            }
        };
        add(
            "m_bResHpType",
            v.m_b_res_hp_type.value().map(|x| format!("{x:?}")),
        );
        add(
            "m_bInvisibilityType",
            v.m_b_invisibility_type.value().map(ToString::to_string),
        );
        add(
            "SlectTargetIdle",
            v.slect_target_idle.value().map(ToString::to_string),
        );
        add(
            "ReplicatedMovementMode",
            v.replicated_movement_mode.value().map(ToString::to_string),
        );
        if names.iter().all(|name| SHOWN.contains(name)) {
            let _ = write!(text, "; {bits} bits");
            for byte in payload.iter().take(bits.div_ceil(8)) {
                let _ = write!(text, " {byte:02x}");
            }
        }
        let whose = if self.own.contains(&channel) {
            "own"
        } else {
            "other"
        };
        let kind = if open { "open" } else { "update" };
        Some(format!(
            "frame {frame}: player pawn channel {channel} ({whose}) {kind}: fields {names:?};{text}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Replicated;

    fn tape(rep: &mut ModularPlayerCharacterCRep) -> (Vec<u8>, usize) {
        let mask = rep.dirty_mask();
        let mut w = BitWriter::new();
        rep.write_props(&mut w, &mask, &mut AnyRefs).unwrap();
        let bits = w.num_bits();
        (w.finish(false), bits)
    }

    #[test]
    fn a_pawn_tape_shows_the_stealth_and_whose_pawn_it_is_never_the_actor_id() {
        let mut props = PawnProps::default();
        let mut rep = ModularPlayerCharacterCRep::default();
        rep.remote_role.set(ENetRole::RoleAutonomousProxy);
        rep.i_rep.set(905);
        let (bytes, bits) = tape(&mut rep);
        assert_eq!(props.tape(7, 5, true, &bytes, bits), None, "off");
        props.on = true;
        let open = props.tape(7, 5, true, &bytes, bits).unwrap();
        assert!(open.contains("channel 5 (own) open"), "{open}");
        assert!(open.contains("\"IRep\""), "the field is named: {open}");
        assert!(!open.contains("905"), "the actor id is never shown: {open}");
        assert!(!open.contains(" bits"), "nor its bits: {open}");
        let mut hidden = ModularPlayerCharacterCRep::default();
        hidden.m_b_invisibility_type.set(1);
        let (bytes, bits) = tape(&mut hidden);
        let own = props.tape(8, 5, false, &bytes, bits).unwrap();
        assert!(
            own.contains("(own) update")
                && own.contains("m_bInvisibilityType 1")
                && own.contains(&format!("; {bits} bits")),
            "{own}"
        );
        let other = props.tape(8, 6, false, &bytes, bits).unwrap();
        assert!(other.contains("channel 6 (other) update"), "{other}");
    }
}
