//! The archetype summary of `ro-pcap walk-zone` (Phase 3 Task 15a, T4-G3 and T4-G4): what every
//! actor channel was opened for, how its channels closed, and, for a class the catalog does not
//! have, the content blocks of its bunches by their bit lengths and first replication handles.
//!
//! A class that is not in the catalog has no resolved field, so nothing of its bunches is named
//! or interpreted (R-PROTO-1): the report holds the numbers a later catalog entry is checked
//! against. Once a class is in the catalog its property blocks are read with its generated codec
//! (`super::props`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use ro_bitstream::BitReader;
use ro_net_ue::replication::{ContentObject, read_content_block_header};

use super::props::PropStats;
use super::{AnyRefs, take};

/// Most distinct first replication handles the report keeps per kind of block.
const MAX_HANDLES: usize = 24;

/// The content blocks of one kind (of the actor itself, or of its sub-objects).
#[derive(Default)]
struct BlockStats {
    /// Blocks with a RepLayout tape (property updates).
    rep: usize,
    /// Blocks without one (RPC fields).
    rpc: usize,
    /// Payload bits: smallest, largest, sum.
    bits: Option<(usize, usize, usize)>,
    /// The first replication handle of the RepLayout blocks (distinct, at most [`MAX_HANDLES`]).
    handles: BTreeSet<u32>,
    /// Whether there were more distinct first handles than are kept.
    more_handles: bool,
}

impl BlockStats {
    fn add(&mut self, has_rep_layout: bool, bits: usize, first_handle: Option<u32>) {
        self.bits = Some(match self.bits {
            Some((low, high, sum)) => (low.min(bits), high.max(bits), sum.saturating_add(bits)),
            None => (bits, bits, bits),
        });
        if !has_rep_layout {
            self.rpc = self.rpc.saturating_add(1);
            return;
        }
        self.rep = self.rep.saturating_add(1);
        if let Some(handle) = first_handle {
            if self.handles.len() < MAX_HANDLES || self.handles.contains(&handle) {
                self.handles.insert(handle);
            } else {
                self.more_handles = true;
            }
        }
    }

    fn text(&self) -> String {
        let mut text = format!("{} RepLayout blocks, {} RPC blocks", self.rep, self.rpc);
        if let Some((low, high, sum)) = self.bits {
            let _ = write!(text, ", payload bits {low}..{high} (sum {sum})");
        }
        if self.rep > 0 {
            let _ = write!(
                text,
                ", first RepLayout handles {:?}{}",
                self.handles,
                if self.more_handles { " and more" } else { "" }
            );
        }
        text
    }
}

/// What a session shows of one archetype.
#[derive(Default)]
pub(super) struct ArchetypeStats {
    /// Channel opens.
    pub(super) opens: usize,
    /// Whether the catalog has the class.
    pub(super) class_known: bool,
    /// The network checksums the exports of its archetype carried (the class's checksum, UE 5.8.2
    /// `PackageMapClient.cpp:4277-4288`).
    pub(super) checksums: BTreeSet<u32>,
    /// Channel closes by reason.
    pub(super) closes: BTreeMap<String, usize>,
    /// Bunches with content blocks on its channels, the open included (a class that is not in the
    /// catalog only).
    bunches: usize,
    /// Bunches whose content blocks did not read to the end.
    unread: usize,
    /// The content blocks of the actor itself.
    actor: BlockStats,
    /// The content blocks of its sub-objects (components).
    sub_objects: BlockStats,
    /// The property blocks of its actors, read with the class's codec (a class of the catalog
    /// only).
    pub(super) props: PropStats,
}

impl ArchetypeStats {
    /// Reads the content blocks of a bunch on a channel whose class the catalog does not have:
    /// how many, their payload bit lengths and, of a RepLayout block, its first replication
    /// handle. Nothing else of a block is read.
    pub(super) fn blocks(&mut self, r: &mut BitReader<'_>) {
        if r.remaining() == 0 {
            return;
        }
        self.bunches = self.bunches.saturating_add(1);
        while r.remaining() > 0 {
            let Ok(header) = read_content_block_header(r, true, &mut AnyRefs) else {
                self.unread = self.unread.saturating_add(1);
                return;
            };
            let payload = take(r, header.payload_bits);
            let bits = payload.num_bits();
            // A RepLayout tape opens with its `bDoChecksum` bit (`ro_protocol::rep::read_tape_start`);
            // the first handle follows it.
            let first_handle = header
                .has_rep_layout
                .then(|| {
                    let bytes = payload.finish(false);
                    let mut tape = BitReader::new(&bytes, bits);
                    match tape.read_bit() {
                        Ok(false) => tape.read_int_packed().ok(),
                        _ => None,
                    }
                })
                .flatten();
            let stats = match header.object {
                ContentObject::Actor => &mut self.actor,
                _ => &mut self.sub_objects,
            };
            stats.add(header.has_rep_layout, bits, first_handle);
        }
    }

    /// The archetype's report line.
    pub(super) fn line(&self, label: &str) -> String {
        let mut line = format!(
            "{label}: opens {}, class {}, closes {:?}",
            self.opens,
            if self.class_known {
                "in the catalog"
            } else {
                "not in the catalog"
            },
            self.closes
        );
        if !self.checksums.is_empty() {
            let checksums: Vec<String> = self
                .checksums
                .iter()
                .map(|c| format!("{c:#010x}"))
                .collect();
            let _ = write!(line, ", archetype checksums [{}]", checksums.join(", "));
        }
        if self.class_known {
            line.push_str(&self.props.text());
        } else {
            let _ = write!(
                line,
                "; {} bunches with content blocks ({} not read to the end); actor: {}; sub-objects: {}",
                self.bunches,
                self.unread,
                self.actor.text(),
                self.sub_objects.text()
            );
        }
        line
    }
}

/// What the report calls an actor channel's archetype: the catalog class when the catalog has it;
/// else, for a spawned actor, the name of its archetype object without the `Default__` of a class
/// default object, and for a level actor, which has no archetype on the wire, its instance name.
pub(super) fn label(class: Option<&str>, name: Option<&str>, is_static: bool) -> String {
    match (class, name) {
        (Some(class), _) => class.to_owned(),
        (None, Some(name)) if is_static => format!("{name} (level actor)"),
        (None, Some(name)) => name.strip_prefix("Default__").unwrap_or(name).to_owned(),
        (None, None) => "?".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;
    use ro_net_ue::replication::write_content_block_payload;

    #[test]
    fn an_archetype_is_labelled_by_class_archetype_or_instance() {
        assert_eq!(label(Some("NPC_C"), Some("Default__NPC_C"), false), "NPC_C");
        assert_eq!(
            label(None, Some("Default__BP_NPC_Base_C"), false),
            "BP_NPC_Base_C"
        );
        assert_eq!(label(None, Some("DropBox_C_7"), false), "DropBox_C_7");
        assert_eq!(
            label(None, Some("LuferArmor"), true),
            "LuferArmor (level actor)"
        );
        assert_eq!(label(None, None, false), "?");
    }

    #[test]
    fn an_unresolved_class_keeps_handles_and_bit_lengths_only() {
        // A tape opens with its `bDoChecksum` bit; the first handle follows it.
        let mut first = BitWriter::new();
        first.write_bit(false);
        first.write_int_packed(7);
        first.write_bits(0b101, 3);
        let mut second = BitWriter::new();
        second.write_bit(false);
        second.write_int_packed(9);
        second.write_bits(0xF_FFFF, 20);
        let mut rpc = BitWriter::new();
        rpc.write_bits(0b11, 2);
        let mut data = BitWriter::new();
        for (tape, rep_layout) in [(&first, true), (&second, true), (&rpc, false)] {
            write_content_block_payload(
                &ContentObject::Actor,
                rep_layout,
                tape,
                &mut AnyRefs,
                &mut data,
            )
            .unwrap();
        }
        let n = data.num_bits();
        let bytes = data.finish(false);
        let mut stats = ArchetypeStats {
            opens: 1,
            ..ArchetypeStats::default()
        };
        stats.blocks(&mut BitReader::new(&bytes, n));
        let (a, b, c) = (first.num_bits(), second.num_bits(), rpc.num_bits());
        assert_eq!((stats.bunches, stats.unread), (1, 0));
        assert_eq!((stats.actor.rep, stats.actor.rpc), (2, 1));
        assert_eq!(stats.actor.bits, Some((c, b, a + b + c)));
        assert_eq!(
            stats.actor.handles.iter().copied().collect::<Vec<_>>(),
            [7, 9]
        );
        assert_eq!(stats.sub_objects.rep + stats.sub_objects.rpc, 0);
        stats.checksums.insert(0x1234_abcd);
        let line = stats.line("Pet_C");
        assert!(
            line.starts_with("Pet_C: opens 1, class not in the catalog, closes {}, archetype checksums [0x1234abcd]"),
            "{line}"
        );
        assert!(line.contains("first RepLayout handles {7, 9}"), "{line}");
        // A bunch without content (a plain close) is not counted; garbage is counted as unread,
        // never a panic.
        stats.blocks(&mut BitReader::new(&[], 0));
        assert_eq!(stats.bunches, 1);
        stats.blocks(&mut BitReader::new(&[0xFF; 4], 32));
        assert_eq!((stats.bunches, stats.unread), (2, 1));
        // A class of the catalog prints no block numbers: its property blocks are read with its
        // codec (`props`), and it has sent none here.
        stats.class_known = true;
        assert_eq!(
            stats.line("NPC_C"),
            "NPC_C: opens 1, class in the catalog, closes {}, archetype checksums [0x1234abcd]"
        );
    }

    #[test]
    fn only_the_first_distinct_handles_are_kept() {
        let mut stats = BlockStats::default();
        for handle in 0..40u32 {
            stats.add(true, 8, Some(handle));
        }
        stats.add(true, 8, Some(3));
        assert_eq!(stats.handles.len(), MAX_HANDLES);
        assert!(stats.more_handles);
        assert!(stats.text().ends_with("and more"), "{}", stats.text());
        assert_eq!(stats.rep, 41);
    }
}
