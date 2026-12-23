//! NetGUID exports of one connection: the server half of `UPackageMapClient` (UE 5.8.2
//! `Engine/Private/PackageMapClient.cpp`).
//!
//! A bunch that references an object the connection has not acknowledged carries the object's
//! export (`ExportNetGUID`, `:1382-1500`) in a separate export bunch (`bHasPackageMapExports`) sent
//! in front of it: one bit `bHasRepLayoutExport` = 0 (the other form is only for internal-ack
//! connections, `:1832`, prototype `docs/iter-22-relayout-export.md`), the export count as an
//! `int32`, and per exported object `InternalWriteObject` in export mode (`:896-1077`): the packed
//! NetGUID, the export flags byte (`bHasPath`, `bNoLoad`, `bHasNetworkChecksum`) and, with a path,
//! the outer the same way, the name and the network checksum. The export is written again in every
//! bunch until a packet that carried it is acknowledged (`NetGUIDHasBeenAckd`, `:2485-2522`;
//! `NotifyBunchCommit`, `ReceivedAck`, `ReceivedNak`, `:2371-2483`).
//!
//! An export section must fit one bunch: the engine writes it into a bunch of at most
//! `GetMaxSingleBunchSizeBits()` and starts a new export bunch when the next object does not fit
//! (`ExportNetGUID`, `:1382-1500`), because the receiver reads the section of each raw bunch on its own,
//! before it joins partial bunches (`UChannel::ReceivedRawBunch`, `DataChannel.cpp:608-620`).
//! [`ConnectionPackageMap::write_exports`] therefore takes that budget and returns one or more
//! sections. **A section is never split across partial bunches**: each goes out as its own export
//! bunch piece (the bunch layer, Task 30, must respect this).
//!
//! Packet ids are [`PacketId`]s (the connection's `OutPacketId`), never the 14-bit wire sequence;
//! acknowledgements and losses are reported in packet order.
//!
//! The content of a bunch is written first; the writers pass every object reference to a
//! [`PackageMapContext`] (the `RepContext` of `ro_protocol::rep`), whose references then decide the
//! exports. The must-be-mapped list (`AppendMustBeMappedGuids`, `DataChannel.cpp:1100-1130`) is
//! never written: the engine fills it only when `net.AllowAsyncLoading` is set
//! (`FNetGUIDCache::ShouldAsyncLoad`, `PackageMapClient.cpp:4300-4309`, default 0), and no server
//! bunch of the captures carries it.

use std::collections::HashMap;

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::bits::read_err;
use ro_protocol::rep::RepContext;
use ro_protocol::ue::{ObjectRef, read_packed64};
use ro_protocol::{DecodeError, EncodeError, FString};

use crate::netguid::{MAX_OUTER_DEPTH, NetGuid, NetGuidCache};
use crate::packet_id::PacketId;

/// `FExportFlags::bHasPath`.
pub const HAS_PATH: u8 = 1 << 0;
/// `FExportFlags::bNoLoad`.
pub const NO_LOAD: u8 = 1 << 1;
/// `FExportFlags::bHasNetworkChecksum`.
pub const HAS_NETWORK_CHECKSUM: u8 = 1 << 2;
/// Width of the export flags (`FExportFlags::Value`, a `uint8`).
const EXPORT_FLAGS_BITS: u32 = u8::BITS;
/// Width of the section header: `bHasRepLayoutExport` and the `int32` count.
const SECTION_HEADER_BITS: usize = 1 + 32;

/// Most objects one export bunch may announce: `UE::Net::MaxSerializedNetGuids`
/// (`PackageMapClient.cpp:64`); the receiver refuses more.
pub const MAX_EXPORTS: usize = 2048;

/// Why exports could not be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExportError {
    /// A referenced NetGUID is not in the cache.
    #[error("NetGUID {guid} is not in the cache")]
    Unknown {
        /// The NetGUID.
        guid: u64,
    },
    /// An outer chain is deeper than the client accepts.
    #[error("the outer chain of NetGUID {guid} is too deep")]
    TooDeep {
        /// The NetGUID.
        guid: u64,
    },
    /// More exports than one bunch may announce.
    #[error("{count} exports exceed the limit of one export bunch")]
    TooMany {
        /// The count.
        count: usize,
    },
    /// One object's export does not fit an empty section of the budget (the engine's Fatal
    /// "Failed to serialize NetGUID into single bunch").
    #[error("the export of NetGUID {guid} ({bits} bits) does not fit a section of {budget} bits")]
    TooLarge {
        /// The NetGUID.
        guid: u64,
        /// Its section size alone.
        bits: usize,
        /// The budget.
        budget: usize,
    },
    /// A name could not be written.
    #[error(transparent)]
    Encode(#[from] EncodeError),
}

/// Acknowledgement state of an exported NetGUID (`FPackageMapAckState::NetGUIDAckStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ack {
    /// Sent in this packet, not yet acknowledged.
    Pending(PacketId),
    /// The client has it.
    Acked,
}

/// What one connection knows of the instance's NetGUIDs: which exports it has acknowledged and
/// which are in flight.
#[derive(Debug, Clone, Default)]
pub struct ConnectionPackageMap {
    ack: HashMap<NetGuid, Ack>,
}

impl ConnectionPackageMap {
    /// A connection that has seen nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the connection has acknowledged the export of `guid` (`NetGUIDHasBeenAckd`): the null
    /// GUID always, the default GUID never.
    pub fn is_acked(&self, guid: NetGuid) -> bool {
        if !guid.is_valid() {
            return true;
        }
        self.ack.get(&guid) == Some(&Ack::Acked)
    }

    /// `ShouldSendFullPath` outside an export bunch: the object has a stable name and the
    /// connection has not acknowledged it.
    pub fn needs_export(&self, guid: NetGuid, cache: &NetGuidCache) -> bool {
        guid.is_valid()
            && !guid.is_default()
            && cache.lookup(guid).is_some_and(|o| o.path.is_some())
            && !self.is_acked(guid)
    }

    /// Writes the export sections for the objects `guids` references, in their order: every one
    /// that [`needs_export`](Self::needs_export) is announced once per section. `guids` holds every
    /// reference ([`PackageMapContext::occurrences`]): a repeat in a later section than the object's
    /// announcement is announced again there, as the engine exports at every reference. A section is at most
    /// `max_bits` bits (the bunch layer's `GetMaxSingleBunchSizeBits()`): an object that does not fit
    /// closes the section and opens the next, which knows nothing of the previous one's paths, as
    /// the engine's next export bunch. No section when nothing needs an export. Each section lists
    /// the NetGUIDs whose path it carries (outers included), for [`commit`](Self::commit) with the
    /// packet it goes out in. An object too large for an empty section is
    /// [`ExportError::TooLarge`].
    pub fn write_exports(
        &self,
        guids: &[NetGuid],
        cache: &NetGuidCache,
        max_bits: usize,
    ) -> Result<Vec<ExportSection>, ExportError> {
        let mut sections = Vec::new();
        let mut body = BitWriter::new();
        let mut exported: Vec<NetGuid> = Vec::new();
        let mut count = 0usize;
        for &guid in guids {
            if !self.needs_export(guid, cache) || exported.contains(&guid) {
                continue;
            }
            let mut object = BitWriter::new();
            let mut object_exported = exported.clone();
            self.write_object(guid, cache, &mut object_exported, &mut object, 0)?;
            let fits = count < MAX_EXPORTS
                && SECTION_HEADER_BITS + body.num_bits() + object.num_bits() <= max_bits;
            if !fits {
                if count == 0 {
                    return Err(ExportError::TooLarge {
                        guid: guid.0,
                        bits: SECTION_HEADER_BITS + object.num_bits(),
                        budget: max_bits,
                    });
                }
                sections.push(section(count, &body, std::mem::take(&mut exported))?);
                body = BitWriter::new();
                count = 0;
                // In a fresh section the object's outers carry their paths again.
                object = BitWriter::new();
                object_exported = Vec::new();
                self.write_object(guid, cache, &mut object_exported, &mut object, 0)?;
                if SECTION_HEADER_BITS + object.num_bits() > max_bits {
                    return Err(ExportError::TooLarge {
                        guid: guid.0,
                        bits: SECTION_HEADER_BITS + object.num_bits(),
                        budget: max_bits,
                    });
                }
            }
            body.append(&object);
            exported = object_exported;
            count += 1;
        }
        if count > 0 {
            sections.push(section(count, &body, exported)?);
        }
        Ok(sections)
    }

    /// `InternalWriteObject` in export mode.
    fn write_object(
        &self,
        guid: NetGuid,
        cache: &NetGuidCache,
        exported: &mut Vec<NetGuid>,
        w: &mut BitWriter,
        depth: usize,
    ) -> Result<(), ExportError> {
        if depth > MAX_OUTER_DEPTH {
            return Err(ExportError::TooDeep { guid: guid.0 });
        }
        w.write_int_packed64(guid.0);
        if !guid.is_valid() {
            return Ok(());
        }
        let object = cache
            .lookup(guid)
            .ok_or(ExportError::Unknown { guid: guid.0 })?;
        // `ShouldSendFullPath`: stable name, not acknowledged, not already in this bunch.
        let path = object
            .path
            .as_ref()
            .filter(|_| !self.is_acked(guid) && !exported.contains(&guid));
        // The checksum mode of the server's cache is not `None` (every export of the captures sets
        // the bit), and a dynamic object is never loadable (`CanClientLoadObject`).
        let mut flags = HAS_NETWORK_CHECKSUM;
        if object.no_load() {
            flags |= NO_LOAD;
        }
        if path.is_some() {
            flags |= HAS_PATH;
        }
        w.write_bits(u64::from(flags), EXPORT_FLAGS_BITS);
        if let Some(path) = path {
            exported.push(guid);
            self.write_object(path.outer, cache, exported, w, depth + 1)?;
            path.name.write_bits(w, "export name")?;
            w.write_u32_le(path.network_checksum);
        }
        Ok(())
    }

    /// `NotifyBunchCommit`: the exports of a section went out in packet `packet`. A NetGUID that is
    /// already in flight keeps its packet (the engine only updates a NAK'd one).
    pub fn commit(&mut self, packet: PacketId, exported: &[NetGuid]) {
        for guid in exported {
            self.ack.entry(*guid).or_insert(Ack::Pending(packet));
        }
    }

    /// `ReceivedAck`: every export in flight in a packet up to and including `packet` is
    /// acknowledged (reports come in packet order, so an earlier lost packet was reported first).
    pub fn on_delivered(&mut self, packet: PacketId) {
        for state in self.ack.values_mut() {
            if matches!(state, Ack::Pending(p) if *p <= packet) {
                *state = Ack::Acked;
            }
        }
    }

    /// `ReceivedNak`: the exports of exactly that lost packet are written again with the next
    /// reference.
    pub fn on_lost(&mut self, packet: PacketId) {
        self.ack.retain(|_, state| *state != Ack::Pending(packet));
    }

    /// Forgets a NetGUID the instance no longer has (a destroyed actor or its sub-object), so the
    /// map does not grow with every spawn.
    pub fn forget(&mut self, guid: NetGuid) {
        self.ack.remove(&guid);
    }
}

/// One export section: the payload of one export bunch piece.
#[derive(Debug, Clone)]
pub struct ExportSection {
    /// The section: `bHasRepLayoutExport` 0, the count, the objects.
    pub bits: BitWriter,
    /// The NetGUIDs whose path it carries, for [`ConnectionPackageMap::commit`].
    pub exported: Vec<NetGuid>,
}

/// Closes a section (`ExportNetGUIDHeader`, `:1502-1535`).
fn section(
    count: usize,
    body: &BitWriter,
    exported: Vec<NetGuid>,
) -> Result<ExportSection, ExportError> {
    let count = u32::try_from(count).map_err(|_| ExportError::TooMany { count })?;
    let mut bits = BitWriter::new();
    bits.write_bit(false);
    bits.write_u32_le(count);
    bits.append(body);
    Ok(ExportSection { bits, exported })
}

/// The `RepContext` of a bunch the server writes: checks every object reference against the cache
/// and collects the referenced NetGUIDs, in order of first reference ([`references`]) and every
/// reference in write order ([`occurrences`], for [`ConnectionPackageMap::write_exports`]: the
/// engine exports at every reference, so a repeated reference after its export section closed is
/// exported again in the next one, Phase 2 G-P2-22 (a)).
///
/// [`references`]: Self::references
/// [`occurrences`]: Self::occurrences
#[derive(Debug)]
pub struct PackageMapContext<'a> {
    cache: &'a NetGuidCache,
    references: Vec<NetGuid>,
    occurrences: Vec<NetGuid>,
}

impl<'a> PackageMapContext<'a> {
    /// A context over the instance's cache.
    pub fn new(cache: &'a NetGuidCache) -> Self {
        Self {
            cache,
            references: Vec::new(),
            occurrences: Vec::new(),
        }
    }

    /// The NetGUIDs referenced so far, in order of first reference.
    pub fn references(&self) -> &[NetGuid] {
        &self.references
    }

    /// Every reference so far, repeats included, in write order: what
    /// [`ConnectionPackageMap::write_exports`] takes.
    pub fn occurrences(&self) -> &[NetGuid] {
        &self.occurrences
    }

    /// A position for [`RepContext::rollback`].
    pub fn mark(&self) -> usize {
        self.occurrences.len()
    }

    /// Forgets the references recorded after `mark`.
    pub fn rollback(&mut self, mark: usize) {
        self.occurrences.truncate(mark);
        let occurrences = &self.occurrences;
        self.references.retain(|guid| occurrences.contains(guid));
    }

    fn record(&mut self, guid: NetGuid) {
        self.occurrences.push(guid);
        if !self.references.contains(&guid) {
            self.references.push(guid);
        }
    }

    /// Records a reference by NetGUID (headers that are not object properties: the new actor, its
    /// archetype and level, sub-object headers).
    pub fn reference(&mut self, guid: NetGuid, field: &'static str) -> Result<(), EncodeError> {
        if guid.is_default() || (guid.is_valid() && self.cache.lookup(guid).is_none()) {
            return Err(EncodeError::Inconsistent { field });
        }
        if guid.is_valid() {
            self.record(guid);
        }
        Ok(())
    }
}

impl RepContext for PackageMapContext<'_> {
    /// The server is the NetGUID authority: it never writes the default GUID with an inline path
    /// (`InternalWriteObject`, `PackageMapClient.cpp:928-934`), and every NetGUID it writes is in
    /// its cache.
    fn object_written(
        &mut self,
        object: &ObjectRef,
        field: &'static str,
    ) -> Result<(), EncodeError> {
        if object.export.is_some() {
            return Err(EncodeError::Inconsistent { field });
        }
        self.reference(NetGuid(object.net_guid), field)
    }

    fn mark(&self) -> usize {
        PackageMapContext::mark(self)
    }

    fn rollback(&mut self, mark: usize) {
        PackageMapContext::rollback(self, mark);
    }

    fn object_read(&mut self, object: &ObjectRef, _field: &'static str) -> Result<(), DecodeError> {
        if object.export.is_none() && object.net_guid != 0 {
            self.record(NetGuid(object.net_guid));
        }
        Ok(())
    }
}

/// One object of a received export section, as `InternalLoadObject` reads it in export mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedObject {
    /// The NetGUID; 0 ends an outer chain.
    pub guid: NetGuid,
    /// The flags byte; `None` for the null GUID.
    pub flags: Option<u8>,
    /// With `bHasPath`: the outer, the name and (with `bHasNetworkChecksum`) the checksum.
    pub path: Option<ExportedPath>,
}

/// The path part of an [`ExportedObject`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedPath {
    /// The outer.
    pub outer: Box<ExportedObject>,
    /// The name.
    pub name: FString,
    /// The network checksum, if the flags carry one.
    pub network_checksum: Option<u32>,
}

/// Reads an export section (`ReceiveNetGUIDBunch`, `PackageMapClient.cpp:1537-1588`). A section
/// with `bHasRepLayoutExport` (replay connections only), more than [`MAX_EXPORTS`] objects or an
/// outer chain deeper than the client accepts is an error.
pub fn read_exports(r: &mut BitReader<'_>) -> Result<Vec<ExportedObject>, DecodeError> {
    const FIELD: &str = "NetGUID exports";
    if r.read_bit().map_err(read_err(FIELD))? {
        return Err(DecodeError::Unsupported {
            field: FIELD,
            what: "a RepLayout export on a game connection",
        });
    }
    let count = r.read_u32_le().map_err(read_err(FIELD))?;
    let count = usize::try_from(count)
        .ok()
        .filter(|c| *c <= MAX_EXPORTS)
        .ok_or(DecodeError::InvalidLength { field: FIELD })?;
    let mut out = Vec::new();
    for _ in 0..count {
        out.push(read_exported(r, 0)?);
    }
    Ok(out)
}

fn read_exported(r: &mut BitReader<'_>, depth: usize) -> Result<ExportedObject, DecodeError> {
    const FIELD: &str = "NetGUID export";
    if depth > MAX_OUTER_DEPTH {
        return Err(DecodeError::NestingTooDeep { field: FIELD });
    }
    let guid = NetGuid(read_packed64(r, FIELD)?);
    if !guid.is_valid() {
        return Ok(ExportedObject {
            guid,
            flags: None,
            path: None,
        });
    }
    let flags = u8::try_from(r.read_bits(EXPORT_FLAGS_BITS).map_err(read_err(FIELD))?)
        .map_err(|_| DecodeError::InvalidLength { field: FIELD })?;
    let path = if flags & HAS_PATH != 0 {
        let outer = Box::new(read_exported(r, depth + 1)?);
        let name = FString::read_bits(r, FIELD)?;
        let network_checksum = if flags & HAS_NETWORK_CHECKSUM != 0 {
            Some(r.read_u32_le().map_err(read_err(FIELD))?)
        } else {
            None
        };
        Some(ExportedPath {
            outer,
            name,
            network_checksum,
        })
    } else {
        None
    };
    Ok(ExportedObject {
        guid,
        flags: Some(flags),
        path,
    })
}

/// Reads the must-be-mapped list of a bunch (`DataChannel.cpp:3141-3175`): a `u16` count, then the
/// packed NetGUIDs. The server never writes one (see the module docs).
pub fn read_must_be_mapped(r: &mut BitReader<'_>) -> Result<Vec<NetGuid>, DecodeError> {
    const FIELD: &str = "must-be-mapped NetGUIDs";
    let count = r.read_u16_le().map_err(read_err(FIELD))?;
    // Every NetGUID takes at least one byte.
    if usize::from(count).saturating_mul(8) > r.remaining() {
        return Err(DecodeError::CountTooLarge {
            field: FIELD,
            count: u64::from(count),
        });
    }
    let mut out = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        out.push(NetGuid(read_packed64(r, FIELD)?));
    }
    Ok(out)
}
