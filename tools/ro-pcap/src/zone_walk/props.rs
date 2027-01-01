//! The property blocks of catalogued classes in `ro-pcap walk-zone` (Phase 3 Task 15a, T4-G3):
//! once a class is in the catalog, the property tapes of its actors are read with its generated
//! codec, field by field, and the report says which fields the tapes carried and how often.
//!
//! Only field names and counts reach the report, never a value: a property can hold a player's
//! name (K125). A class the catalog does not have is not read here at all (`super::archetypes`
//! keeps its bit lengths and first handles).
//!
//! The codec of a class is a generated type, so the classes are listed in [`READERS`]. A class a
//! later task adds to the catalog gets its line there; the unit test of this module fails while a
//! class of the catalog has none.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ro_bitstream::BitReader;
use ro_protocol::DecodeError;
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{
    ActorRep, BpAnvilCRep, BpBehaviorComponentCRep, BpCastleDefenseWarInteractableDoorCRep,
    BpNpcBaseCRep, BpPortalGateCRep, BpPortalGateLava01CRep, BpPortalGateToxicCRep,
    BpPortalGateVoidCRep, CharacterHelperComponentCRep, ChatAreaBaseCRep, ChatAreaMaradonCRep,
    DropBoxCRep, FiveClansTownArenaCRep, MerchantProxyCRep, MerchantProxyLiteCRep, MmoGameCRep,
    MmoHudCRep, MmoPlayerControllerCRep, MmoPlayerStateCRep, ModularPlayerCharacterCRep,
    NativeObjectBaseActorCRep, NpcCRep, PetCRep, RocoMonimentBaseCRep, SocialGameStateCRep,
    SocialSystemComponentCRep, SpectatorPawnRep, WorldSettingsRep,
};

use super::AnyRefs;

/// Reads one property tape of a class and returns the names of the fields it carries.
type Reader = fn(&mut BitReader<'_>) -> Result<Vec<&'static str>, DecodeError>;

fn fields_of<T: ReplicatedClass>(r: &mut BitReader<'_>) -> Result<Vec<&'static str>, DecodeError> {
    let tape = T::read_props(r, &mut AnyRefs)?;
    Ok(T::CLASS
        .fields
        .iter()
        .enumerate()
        .filter(|(index, _)| tape.received.contains(*index))
        .map(|(_, field)| field.name)
        .collect())
}

/// The property codec of every class of the catalog.
const READERS: [(&ClassInfo, Reader); 29] = [
    (ActorRep::CLASS, fields_of::<ActorRep>),
    (BpAnvilCRep::CLASS, fields_of::<BpAnvilCRep>),
    (
        BpBehaviorComponentCRep::CLASS,
        fields_of::<BpBehaviorComponentCRep>,
    ),
    // The castle war's door (Phase 9, RE CW-DOOR, RE G5E-Q2).
    (
        BpCastleDefenseWarInteractableDoorCRep::CLASS,
        fields_of::<BpCastleDefenseWarInteractableDoorCRep>,
    ),
    (BpNpcBaseCRep::CLASS, fields_of::<BpNpcBaseCRep>),
    // The Death Valley portal gates (Phase 11 BATCH21-L): their generated codecs; no recording holds one of them yet.
    (BpPortalGateCRep::CLASS, fields_of::<BpPortalGateCRep>),
    (
        BpPortalGateLava01CRep::CLASS,
        fields_of::<BpPortalGateLava01CRep>,
    ),
    (
        BpPortalGateToxicCRep::CLASS,
        fields_of::<BpPortalGateToxicCRep>,
    ),
    (
        BpPortalGateVoidCRep::CLASS,
        fields_of::<BpPortalGateVoidCRep>,
    ),
    // The monument owns no net field (RE 1f25af5a5): its tapes are its super class's, as the pet's.
    (RocoMonimentBaseCRep::CLASS, fields_of::<BpNpcBaseCRep>),
    (
        CharacterHelperComponentCRep::CLASS,
        fields_of::<CharacterHelperComponentCRep>,
    ),
    (ChatAreaBaseCRep::CLASS, fields_of::<ChatAreaBaseCRep>),
    (ChatAreaMaradonCRep::CLASS, fields_of::<ChatAreaMaradonCRep>),
    (DropBoxCRep::CLASS, fields_of::<DropBoxCRep>),
    // The bases of Titan's Arena (Phase 9, RE-TA-6, level export v11).
    (
        FiveClansTownArenaCRep::CLASS,
        fields_of::<FiveClansTownArenaCRep>,
    ),
    (MerchantProxyCRep::CLASS, fields_of::<MerchantProxyCRep>),
    (
        MerchantProxyLiteCRep::CLASS,
        fields_of::<MerchantProxyLiteCRep>,
    ),
    (MmoGameCRep::CLASS, fields_of::<MmoGameCRep>),
    (MmoHudCRep::CLASS, fields_of::<MmoHudCRep>),
    (
        MmoPlayerControllerCRep::CLASS,
        fields_of::<MmoPlayerControllerCRep>,
    ),
    (MmoPlayerStateCRep::CLASS, fields_of::<MmoPlayerStateCRep>),
    (
        ModularPlayerCharacterCRep::CLASS,
        fields_of::<ModularPlayerCharacterCRep>,
    ),
    (
        NativeObjectBaseActorCRep::CLASS,
        fields_of::<NativeObjectBaseActorCRep>,
    ),
    (NpcCRep::CLASS, fields_of::<NpcCRep>),
    // The pet owns no net field: its tapes are its super class's (Phase 4 Task 13).
    (PetCRep::CLASS, fields_of::<BpNpcBaseCRep>),
    (SocialGameStateCRep::CLASS, fields_of::<SocialGameStateCRep>),
    (
        SocialSystemComponentCRep::CLASS,
        fields_of::<SocialSystemComponentCRep>,
    ),
    (SpectatorPawnRep::CLASS, fields_of::<SpectatorPawnRep>),
    (WorldSettingsRep::CLASS, fields_of::<WorldSettingsRep>),
];

/// What a session shows of the property blocks of one catalogued class's actors.
#[derive(Default)]
pub(super) struct PropStats {
    /// Tapes the class's codec read to the end.
    decoded: usize,
    /// Tapes it did not read (a field without a codec, or a tape of another build).
    undecoded: usize,
    /// How many tapes carried each field.
    fields: BTreeMap<&'static str, usize>,
}

impl PropStats {
    /// Reads one property tape of an actor of `class`.
    pub(super) fn tape(&mut self, class: &ClassInfo, payload: &[u8], bits: usize) {
        let Some((_, reader)) = READERS.iter().find(|(known, _)| known.name == class.name) else {
            self.undecoded = self.undecoded.saturating_add(1);
            return;
        };
        let mut r = BitReader::new(payload, bits);
        match reader(&mut r) {
            Ok(names) if r.remaining() == 0 => {
                self.decoded = self.decoded.saturating_add(1);
                for name in names {
                    let count = self.fields.entry(name).or_default();
                    *count = count.saturating_add(1);
                }
            }
            _ => self.undecoded = self.undecoded.saturating_add(1),
        }
    }

    /// The part of the archetype's report line; empty when the actors sent no property block.
    pub(super) fn text(&self) -> String {
        if self.decoded == 0 && self.undecoded == 0 {
            return String::new();
        }
        let mut text = format!(
            "; property blocks of the actor: {} read field by field, {} not read",
            self.decoded, self.undecoded
        );
        if !self.fields.is_empty() {
            let _ = write!(text, ", fields {:?}", self.fields);
        }

        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;
    use ro_protocol::rep::{FieldMask, Replicated};
    use ro_protocol::udp::CLASSES;

    #[test]
    fn every_class_of_the_catalog_has_its_property_codec_here() {
        for class in CLASSES {
            assert!(
                READERS.iter().any(|(known, _)| known.name == class.name),
                "{}: add its generated type to READERS",
                class.name
            );
        }
        assert_eq!(READERS.len(), CLASSES.len());
    }

    #[test]
    fn a_tape_of_a_catalogued_class_is_read_field_by_field() {
        // A tape with two fields of the game state, as the generated codec writes it.
        let class = SocialGameStateCRep::CLASS;
        let mut state = SocialGameStateCRep::default();
        state.replicated_world_time_seconds_double.set(12.5);
        state.b_replicated_has_begun_play.set(true);
        let mask = FieldMask::of_names(
            class,
            &[
                "ReplicatedWorldTimeSecondsDouble",
                "bReplicatedHasBegunPlay",
            ],
        )
        .unwrap();
        let mut tape = BitWriter::new();
        state.write_props(&mut tape, &mask, &mut AnyRefs).unwrap();
        let bits = tape.num_bits();
        let payload = tape.finish(false);

        let mut stats = PropStats::default();
        assert_eq!(stats.text(), "", "no block, no text");
        stats.tape(class, &payload, bits);
        stats.tape(class, &payload, bits);
        // A tape cut short and garbage are counted, never a panic.
        stats.tape(class, &payload, bits - 9);
        stats.tape(class, &[0xFF; 8], 64);
        assert_eq!(
            stats.text(),
            "; property blocks of the actor: 2 read field by field, 2 not read, fields {\"ReplicatedWorldTimeSecondsDouble\": 2, \"bReplicatedHasBegunPlay\": 2}"
        );
    }
}
