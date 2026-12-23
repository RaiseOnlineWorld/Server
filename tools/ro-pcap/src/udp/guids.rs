//! NetGUIDs a bunch carries, found with the engine's grammar (UE 5.8.2 source at
//! C:/riseonlinepoc/UnrealEngine-5.8.2-release, `Engine/Source/Runtime/Engine/Private/`):
//!
//! - **Exports**: a piece with `bHasPackageMapExports` starts with `ReceiveNetGUIDBunch`
//!   (`PackageMapClient.cpp:1537-1590`, called per raw piece by `UChannel::ReceivedRawBunch`,
//!   `DataChannel.cpp:611-613`): `bHasRepLayoutExport` (1 bit), `NumGUIDsInBunch` (int32), then
//!   per GUID `InternalLoadObject` in export mode (`PackageMapClient.cpp:1088-1180`): packed
//!   NetGUID, and for a valid GUID the export flags (u8), with `bHasPath` the outer (same form,
//!   recursively), the object name (FString) and with `bHasNetworkChecksum` a u32.
//! - **Must-be-mapped GUIDs** at the start of the merged bunch (`DataChannel.cpp:3141-3160`):
//!   u16 count, then packed NetGUIDs.
//! - **SerializeNewActor** after them in the bunch that opens an actor channel
//!   (`PackageMapClient.cpp`, `SerializeNewActor`): the actor reference, and for a dynamic actor
//!   the archetype and level references (`UPackageMapClient::SerializeObject`, the form of
//!   `ro_protocol::ue::ObjectRef`).
//!
//! The prototype's walkers decoded the RPC parameters and properties of the reference session
//! with class tables this tool does not have. [`walk_blocks`] follows their content blocks and
//! [`guid_at`] checks a property NetGUID at the exact position the walk names; a value that is
//! not at its position stops the conversion.

use ro_bitstream::BitReader;
use ro_protocol::FString;
use ro_protocol::bits::BitCodec;
use ro_protocol::ue::{ObjectRef, read_packed64};

/// Why the GUIDs of a bunch could not be read. Fixed reasons only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GuidError(pub(crate) &'static str);

/// A NetGUID and the bit position where its packed form starts in the bunch's payload stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) pos: usize,
    pub(crate) guid: u64,
}

/// What the exports of one piece hold.
#[derive(Debug, Default, Clone)]
pub(crate) struct Exports {
    /// Bits the export block takes at the start of the piece payload.
    pub(crate) bits: usize,
    pub(crate) guids: Vec<Found>,
    /// Object names by NetGUID.
    pub(crate) names: Vec<(u64, String)>,
}

fn err(reason: &'static str) -> impl Fn(ro_bitstream::BitError) -> GuidError {
    move |_| GuidError(reason)
}

fn load_export(
    r: &mut BitReader<'_>,
    base: usize,
    depth: usize,
    out: &mut Exports,
) -> Result<(), GuidError> {
    if depth > ObjectRef::MAX_DEPTH {
        return Err(GuidError("export outer chain too deep"));
    }
    let pos = r.position();
    let guid = read_packed64(r, "export NetGUID").map_err(|_| GuidError("export NetGUID"))?;
    if guid == 0 {
        return Ok(());
    }
    out.guids.push(Found {
        pos: base + pos,
        guid,
    });
    let flags = u8::try_from(r.read_bits(8).map_err(err("export flags"))?)
        .map_err(|_| GuidError("export flags"))?;
    if flags & ObjectRef::HAS_PATH != 0 {
        load_export(r, base, depth + 1, out)?;
        let name = FString::read_bits(r, "export name").map_err(|_| GuidError("export name"))?;
        if let Ok(text) = name.to_text() {
            out.names.push((guid, text));
        }
        if flags & ObjectRef::HAS_NETWORK_CHECKSUM != 0 {
            r.read_u32_le().map_err(err("export checksum"))?;
        }
    }
    Ok(())
}

/// Reads the export block at the start of a piece payload (`data`, `bits` long). `base` is the
/// position of the piece in the bunch's payload stream.
pub(crate) fn read_exports(data: &[u8], bits: usize, base: usize) -> Result<Exports, GuidError> {
    let mut r = BitReader::new(data, bits);
    let mut out = Exports::default();
    if r.read_bit().map_err(err("rep layout export flag"))? {
        // `bHasRepLayoutExport` is 0 on live connections (prototype docs/iter-22-relayout-export.md,
        // PackageMapClient.cpp:1832); its compat form is not in the catalog.
        return Err(GuidError("rep layout export"));
    }
    let count = r.read_u32_le().map_err(err("export count"))?;
    let count = usize::try_from(count).map_err(|_| GuidError("export count"))?;
    // Every export takes at least one byte: a larger count cannot be real.
    if count > r.remaining() / 8 {
        return Err(GuidError("export count larger than the piece"));
    }
    for _ in 0..count {
        load_export(&mut r, base, 0, &mut out)?;
    }
    out.bits = r.position();
    Ok(out)
}

fn ref_guids(reference: &ObjectRef, pos: usize, out: &mut Vec<Found>) {
    if reference.net_guid != 0 && reference.net_guid != ObjectRef::DEFAULT_GUID {
        out.push(Found {
            pos,
            guid: reference.net_guid,
        });
    }
    if let Some(path) = reference.export.as_ref().and_then(|e| e.path.as_ref()) {
        ref_guids(&path.outer, pos, out);
    }
}

/// `NetGUID.IsDynamic()`: valid and even.
pub(crate) fn is_dynamic(guid: u64) -> bool {
    guid > 0 && guid & 1 == 0
}

/// The actor references of `SerializeNewActor`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NewActor {
    pub(crate) actor: u64,
    pub(crate) archetype: Option<u64>,
    pub(crate) level: Option<u64>,
}

/// What the start of the merged content holds.
#[derive(Debug, Clone, Default)]
pub(crate) struct ContentStart {
    pub(crate) guids: Vec<Found>,
    pub(crate) new_actor: Option<NewActor>,
    /// Content position where the first content block starts.
    pub(crate) blocks_start: usize,
}

fn read_ref(
    r: &mut BitReader<'_>,
    base: usize,
    out: &mut Vec<Found>,
) -> Result<ObjectRef, GuidError> {
    let pos = r.position();
    let reference =
        ObjectRef::read(r, "object reference").map_err(|_| GuidError("object reference"))?;
    ref_guids(&reference, base + pos, out);
    Ok(reference)
}

/// Reads the must-be-mapped list and, for an open, `SerializeNewActor` from the merged
/// content (`data`, `bits` long: the payload without export blocks). Positions are content
/// positions.
pub(crate) fn read_content(
    data: &[u8],
    bits: usize,
    must_be_mapped: bool,
    opens_actor: bool,
) -> Result<ContentStart, GuidError> {
    let mut r = BitReader::new(data, bits);
    let mut out = ContentStart::default();
    if must_be_mapped {
        let count = r.read_u16_le().map_err(err("must-be-mapped count"))?;
        for _ in 0..count {
            let pos = r.position();
            let guid = read_packed64(&mut r, "must-be-mapped NetGUID")
                .map_err(|_| GuidError("must-be-mapped NetGUID"))?;
            if guid != 0 {
                out.guids.push(Found { pos, guid });
            }
        }
    }
    if opens_actor {
        let actor = read_ref(&mut r, 0, &mut out.guids)?.net_guid;
        let mut new_actor = NewActor {
            actor,
            ..NewActor::default()
        };
        if is_dynamic(actor) {
            new_actor.archetype = Some(read_ref(&mut r, 0, &mut out.guids)?.net_guid);
            // FEngineNetworkCustomVersion::NewActorOverrideLevel and later: the level follows.
            new_actor.level = Some(read_ref(&mut r, 0, &mut out.guids)?.net_guid);
        }
        out.new_actor = Some(new_actor);
    }
    out.blocks_start = r.position();
    Ok(out)
}

/// One content block as the prototype's walker decoded it (`data/pcap-rpc-sequence.jsonl`).
#[derive(Debug, Clone, Default)]
pub(crate) struct BlockPlan {
    pub(crate) has_rep_layout: bool,
    pub(crate) is_actor: bool,
    pub(crate) num_payload_bits: usize,
    /// Replicated properties of the RepLayout tape, in order.
    pub(crate) tape: Vec<TapePlan>,
    /// RPC fields, in order.
    pub(crate) rpcs: Vec<RpcPlan>,
}

/// One property of a RepLayout tape.
#[derive(Debug, Clone, Default)]
pub(crate) struct TapePlan {
    pub(crate) handle: u32,
    pub(crate) bits: usize,
    /// The NetGUID value, for an object property.
    pub(crate) guid: Option<u64>,
}

/// One RPC field of a content block.
#[derive(Debug, Clone, Default)]
pub(crate) struct RpcPlan {
    /// `WriteIntWrapped(FieldNetIndex)` and `IntPacked NumBits`.
    pub(crate) header_bits: usize,
    pub(crate) num_bits: usize,
    /// The NetGUID of the first parameter, an object reference.
    pub(crate) first_param_guid: Option<u64>,
}

/// Walks the content blocks from `start` (content positions) along the prototype's plan and
/// returns the NetGUIDs at their exact positions: sub-object references of block headers
/// (`UActorChannel::ReadContentBlockHeader`, DataChannel.cpp), object properties of the
/// RepLayout tape (`bDoChecksum`, then per property a `SerializeIntPacked` handle and the value) and object parameters that
/// come first in an RPC (a send bit, then the reference, per the grammar of the prototype's
/// docs/pc-rpc-sequence.md). Every size the plan names must agree with the bits, and every
/// NetGUID it names must be the reference read at its position.
pub(crate) fn walk_blocks(
    data: &[u8],
    bits: usize,
    start: usize,
    s2c: bool,
    plan: &[BlockPlan],
) -> Result<Vec<Found>, GuidError> {
    let mut r = BitReader::new(data, bits);
    skip(&mut r, start)?;
    let mut out = Vec::new();
    for block in plan {
        if r.read_bit().map_err(err("content block"))? != block.has_rep_layout
            || r.read_bit().map_err(err("content block"))? != block.is_actor
        {
            return Err(GuidError(
                "content block flags differ from the prototype's walk",
            ));
        }
        if !block.is_actor {
            read_ref(&mut r, 0, &mut out)?;
            if s2c && !r.read_bit().map_err(err("stably named"))? {
                // FEngineNetworkCustomVersion::SubObjectDestroyFlag and later.
                if r.read_bit().map_err(err("destroy flag"))? {
                    r.read_bits(8).map_err(err("destroy flag"))?;
                } else {
                    read_ref(&mut r, 0, &mut out)?;
                    // SubObjectOuterChain: bActorIsOuter, else the outer.
                    if !r.read_bit().map_err(err("actor is outer"))? {
                        read_ref(&mut r, 0, &mut out)?;
                    }
                }
            }
        }
        let payload_bits =
            read_packed64(&mut r, "NumPayloadBits").map_err(|_| GuidError("NumPayloadBits"))?;
        if usize::try_from(payload_bits).ok() != Some(block.num_payload_bits) {
            return Err(GuidError(
                "NumPayloadBits differs from the prototype's walk",
            ));
        }
        let payload_start = r.position();
        // FRepLayout::ReceiveProperties reads bDoChecksum before the first handle
        // (RepLayout.cpp:579 ENABLE_PROPERTY_CHECKSUMS, :3811); 1 would add per-property
        // checksums, which no captured tape has.
        if block.has_rep_layout
            && !block.tape.is_empty()
            && r.read_bit().map_err(err("bDoChecksum"))?
        {
            return Err(GuidError("RepLayout tape with property checksums"));
        }
        for field in &block.tape {
            let handle =
                read_packed64(&mut r, "tape handle").map_err(|_| GuidError("tape handle"))?;
            if handle != u64::from(field.handle) {
                return Err(GuidError("tape handle differs from the prototype's walk"));
            }
            let value_start = r.position();
            if let Some(guid) = field.guid {
                check_ref_at(&mut r, guid, &mut out)?;
            }
            seek(&mut r, value_start + field.bits)?;
        }
        if block.tape.is_empty() {
            for rpc in &block.rpcs {
                let field_start = r.position();
                if let Some(guid) = rpc.first_param_guid {
                    seek(&mut r, field_start + rpc.header_bits)?;
                    if !r.read_bit().map_err(err("parameter send bit"))? {
                        return Err(GuidError("object parameter not sent"));
                    }
                    check_ref_at(&mut r, guid, &mut out)?;
                }
                seek(&mut r, field_start + rpc.header_bits + rpc.num_bits)?;
            }
        }
        seek(&mut r, payload_start + block.num_payload_bits)?;
    }
    Ok(out)
}

fn check_ref_at(r: &mut BitReader<'_>, guid: u64, out: &mut Vec<Found>) -> Result<(), GuidError> {
    let reference = read_ref(r, 0, out)?;
    if reference.net_guid != guid {
        return Err(GuidError(
            "NetGUID differs from the prototype's walk at its position",
        ));
    }
    Ok(())
}

fn skip(r: &mut BitReader<'_>, mut n: usize) -> Result<(), GuidError> {
    while n > 0 {
        let step = n.min(32);
        r.read_bits(u32::try_from(step).map_err(|_| GuidError("skip"))?)
            .map_err(err("bits run out"))?;
        n -= step;
    }
    Ok(())
}

/// Moves forward to `pos` (never backwards).
fn seek(r: &mut BitReader<'_>, pos: usize) -> Result<(), GuidError> {
    let here = r.position();
    if pos < here {
        return Err(GuidError(
            "a field is longer than the prototype's walk says",
        ));
    }
    skip(r, pos - here)
}

/// The packed NetGUID at `pos` of `data`, if one is there and equals `guid`.
pub(crate) fn guid_at(data: &[u8], bits: usize, pos: usize, guid: u64) -> bool {
    let mut r = BitReader::new(data, bits);
    skip(&mut r, pos).is_ok() && read_packed64(&mut r, "NetGUID").is_ok_and(|g| g == guid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_bitstream::BitWriter;

    #[test]
    fn an_export_with_an_outer_chain_yields_every_guid_and_name() {
        let mut w = BitWriter::new();
        w.write_bit(false);
        w.write_u32_le(1);
        w.write_int_packed64(13);
        w.write_bits(5, 8); // path + checksum
        w.write_int_packed64(15);
        w.write_bits(1, 8); // path
        w.write_int_packed64(0);
        w.write_fstring("/Game/Hud").unwrap();
        w.write_fstring("Hud_C").unwrap();
        w.write_u32_le(7);
        let bits = w.num_bits();
        let data = w.finish(false);
        let ex = read_exports(&data, bits, 100).unwrap();
        assert_eq!(ex.bits, bits);
        let guids: Vec<u64> = ex.guids.iter().map(|f| f.guid).collect();
        assert_eq!(guids, vec![13, 15]);
        assert_eq!(ex.guids[0].pos, 133);
        assert!(ex.names.contains(&(13, "Hud_C".to_owned())));
        assert!(guid_at(&data, bits, ex.guids[1].pos - 100, 15));
        assert!(!guid_at(&data, bits, ex.guids[1].pos - 99, 15));
    }

    #[test]
    fn walk_blocks_reads_sub_objects_tape_guids_and_first_rpc_parameters() {
        let mut w = BitWriter::new();
        // Sub-object block (s2c): has_rep 0, is_actor 0, sub-object 141898, stably named.
        w.write_bit(false);
        w.write_bit(false);
        w.write_int_packed64(141_898);
        w.write_bit(true);
        w.write_int_packed64(12); // NumPayloadBits
        w.write_bits(0x5a, 12); // an RPC without object parameters
        // Actor block with a tape: handle 17 = NetGUID 141896.
        w.write_bit(true);
        w.write_bit(true);
        w.write_int_packed64(33);
        w.write_bit(false); // bDoChecksum
        w.write_int_packed64(17);
        w.write_int_packed64(141_896);
        // Actor block with an RPC whose first parameter is an object: header 9 bits, send bit.
        w.write_bit(false);
        w.write_bit(true);
        w.write_int_packed64(18);
        w.write_bits(0x1ff, 9);
        w.write_bit(true);
        w.write_int_packed64(13);
        let bits = w.num_bits();
        let data = w.finish(false);
        let plan = [
            BlockPlan {
                num_payload_bits: 12,
                rpcs: vec![RpcPlan {
                    header_bits: 12,
                    ..RpcPlan::default()
                }],
                ..BlockPlan::default()
            },
            BlockPlan {
                has_rep_layout: true,
                is_actor: true,
                num_payload_bits: 33,
                tape: vec![TapePlan {
                    handle: 17,
                    bits: 24,
                    guid: Some(141_896),
                }],
                ..BlockPlan::default()
            },
            BlockPlan {
                is_actor: true,
                num_payload_bits: 18,
                rpcs: vec![RpcPlan {
                    header_bits: 9,
                    num_bits: 9,
                    first_param_guid: Some(13),
                }],
                ..BlockPlan::default()
            },
        ];
        let found = walk_blocks(&data, bits, 0, true, &plan).unwrap();
        let guids: Vec<u64> = found.iter().map(|f| f.guid).collect();
        assert_eq!(guids, vec![141_898, 141_896, 13]);
        let mut wrong = plan.clone();
        wrong[2].rpcs[0].first_param_guid = Some(15);
        assert!(walk_blocks(&data, bits, 0, true, &wrong).is_err());
        wrong = plan.clone();
        wrong[1].num_payload_bits = 31;
        assert!(walk_blocks(&data, bits, 0, true, &wrong).is_err());
    }

    #[test]
    fn a_dynamic_new_actor_names_actor_archetype_and_level() {
        let mut w = BitWriter::new();
        w.write_u16_le(1);
        w.write_int_packed64(77);
        w.write_int_packed64(141_892);
        w.write_int_packed64(9);
        w.write_int_packed64(3);
        let bits = w.num_bits();
        let data = w.finish(false);
        let start = read_content(&data, bits, true, true).unwrap();
        let guids: Vec<u64> = start.guids.iter().map(|f| f.guid).collect();
        assert_eq!(guids, vec![77, 141_892, 9, 3]);
        assert_eq!(start.blocks_start, bits);
        assert_eq!(
            start.new_actor,
            Some(NewActor {
                actor: 141_892,
                archetype: Some(9),
                level: Some(3)
            })
        );
    }
}
