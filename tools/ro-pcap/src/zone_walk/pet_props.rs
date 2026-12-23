//! The property tapes of the pets' channels in `ro-pcap walk-zone --pets` (Phase 4 Task 13,
//! G-P4-83; `docs/phase-4/re-mount-pet.md` section 24): whether the official server shows a player
//! its own pet as it shows it the pets of others.
//!
//! Every property tape of a `Pet_C` actor is read with the codec of `BP_NPC_Base_C`, whose net fields
//! are all it has, and listed with its frame, its channel, whether it is an open, whose pet it is
//! (`own`: its `Instigator` is a pawn the connection possesses, one whose `RemoteRole` is the
//! autonomous proxy; else `other`), the names of its fields and the values that are game data
//! (`SpawnSSid`, the pet's NPC id; `hp`; `MaxHp`). Its other fields are named, never shown (K125).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ro_bitstream::BitReader;
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::udp::{BpNpcBaseCRep, ModularPlayerCharacterCRep};

use super::AnyRefs;

/// The pets' property tapes; off unless asked for.
#[derive(Default)]
pub(super) struct PetProps {
    /// Whether the report lists them (`walk-zone --pets`).
    pub(super) on: bool,
    /// The NetGUIDs of the pawns the connection possesses.
    own_pawns: BTreeSet<u64>,
    /// The channels of the connection's own pets.
    own: BTreeSet<u32>,
    own_opens: usize,
    other_opens: usize,
}

impl PetProps {
    /// Notes the open of a player pawn, the actor `guid`: the connection's own when it plays it.
    pub(super) fn pawn(&mut self, guid: u64, payload: &[u8], bits: usize) {
        if !self.on {
            return;
        }
        let mut r = BitReader::new(payload, bits);
        if let Ok(tape) = ModularPlayerCharacterCRep::read_props(&mut r, &mut AnyRefs)
            && tape.values.remote_role.value() == Some(&ENetRole::RoleAutonomousProxy)
        {
            self.own_pawns.insert(guid);
        }
    }

    /// Reads one property tape of a pet on `channel` (`open`: of its open bunch) and returns its
    /// report line; `None` when the walk does not list them.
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
            return Some(format!(
                "frame {frame}: pet channel {channel}: a property tape not read"
            ));
        };
        let v = &tape.values;
        if open {
            let owner = v.instigator.value().map(|pawn| pawn.net_guid);
            if owner.is_some_and(|pawn| self.own_pawns.contains(&pawn)) {
                self.own.insert(channel);
                self.own_opens = self.own_opens.saturating_add(1);
            } else {
                self.own.remove(&channel);
                self.other_opens = self.other_opens.saturating_add(1);
            }
        }
        let names: Vec<&str> = tape
            .received
            .iter()
            .map(|i| BpNpcBaseCRep::CLASS.fields[i].name)
            .collect();
        let mut text = String::new();
        for (name, value) in [
            ("SpawnSSid", v.spawn_s_sid.value()),
            ("hp", v.hp.value()),
            ("MaxHp", v.max_hp.value()),
        ] {
            if let Some(value) = value {
                let _ = write!(text, " {name} {value}");
            }
        }
        let whose = if self.own.contains(&channel) {
            "own"
        } else {
            "other"
        };
        let kind = if open { "open" } else { "update" };
        Some(format!(
            "frame {frame}: pet channel {channel} ({whose}) {kind}: fields {names:?};{text}"
        ))
    }

    /// The session summary; empty when the walk does not list them.
    pub(super) fn summary(&self) -> String {
        if !self.on {
            return String::new();
        }
        format!(
            "  pets: {} opens of the connection's own pet, {} of other players' pets",
            self.own_opens, self.other_opens
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::Replicated;
    use ro_protocol::ue::ObjectRef;

    fn tape(rep: &mut dyn Replicated) -> (Vec<u8>, usize) {
        let mask = rep.dirty_mask();
        let mut w = BitWriter::new();
        rep.write_props(&mut w, &mask, &mut AnyRefs).unwrap();
        let bits = w.num_bits();
        (w.finish(false), bits)
    }

    fn pet(owner: u64) -> (Vec<u8>, usize) {
        let mut rep = BpNpcBaseCRep::default();
        rep.instigator.set(ObjectRef::new(owner));
        rep.spawn_s_sid.set(100_211);
        rep.i_rep.set(7177);
        tape(&mut rep)
    }

    #[test]
    fn a_pet_is_the_connections_own_when_its_owner_is_the_pawn_it_plays() {
        let mut props = PetProps::default();
        let (bytes, bits) = pet(46_872);
        assert_eq!(props.tape(9, 5, true, &bytes, bits), None, "off");
        assert_eq!(props.summary(), "");
        props.on = true;
        for (guid, role) in [
            (46_872, ENetRole::RoleAutonomousProxy),
            (46_900, ENetRole::RoleSimulatedProxy),
        ] {
            let mut rep = ModularPlayerCharacterCRep::default();
            rep.remote_role.set(role);
            let (bytes, bits) = tape(&mut rep);
            props.pawn(guid, &bytes, bits);
        }
        let line = props.tape(9, 5, true, &bytes, bits).unwrap();
        assert!(
            line.starts_with("frame 9: pet channel 5 (own) open"),
            "{line}"
        );
        assert!(line.contains("SpawnSSid 100211"), "{line}");
        assert!(
            line.contains("\"IRep\"") && !line.contains("7177"),
            "{line}"
        );
        let (bytes, bits) = pet(46_900);
        let line = props.tape(10, 6, true, &bytes, bits).unwrap();
        assert!(line.contains("channel 6 (other) open"), "{line}");
        assert_eq!(
            props.summary(),
            "  pets: 1 opens of the connection's own pet, 1 of other players' pets"
        );
        // Garbage is a line, never a panic.
        let line = props.tape(11, 6, false, &[0xFF; 4], 32).unwrap();
        assert!(line.contains("not read"), "{line}");
    }
}
