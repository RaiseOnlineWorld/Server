//! Names and object references: `FName` and `UObject*` as the package map writes them.

use ro_bitstream::{BitReader, BitWriter};

use super::{read_packed32, read_packed64};
use crate::bits::{BitCodec, read_err};
use crate::{DecodeError, EncodeError, FString};

/// `FName` as `UPackageMap::StaticSerializeName` writes it (`CoreNet.cpp`). The engine rejects a
/// hard-coded index outside its name table when loading; that bound is not in the catalog and is
/// not checked here.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Name {
    /// One bit set, then the packed index into the engine's hard-coded names.
    Hardcoded(u32),
    /// One bit clear, then the text and a 32-bit number.
    Text {
        /// The text.
        name: FString,
        /// The instance number.
        number: u32,
    },
}

impl BitCodec for Name {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        if r.read_bit().map_err(read_err(field))? {
            return Ok(Self::Hardcoded(read_packed32(r, field)?));
        }
        let name = FString::read_bits(r, field)?;
        let number = r.read_u32_le().map_err(read_err(field))?;
        Ok(Self::Text { name, number })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        match self {
            Self::Hardcoded(index) => {
                w.write_bit(true);
                w.write_int_packed(*index);
            }
            Self::Text { name, number } => {
                w.write_bit(false);
                name.write_bits(w, field)?;
                w.write_u32_le(*number);
            }
        }
        Ok(())
    }
}

/// An object, class or weak object reference as `UPackageMapClient::SerializeObject` writes it
/// outside export bunches (`PackageMapClient.cpp`): the packed NetGUID, and for the default GUID
/// the export flags and possibly the path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectRef {
    /// The NetGUID; 0 is no object.
    pub net_guid: u64,
    /// Present exactly when `net_guid` is [`DEFAULT_GUID`](Self::DEFAULT_GUID).
    pub export: Option<Box<ObjectExport>>,
}

/// What follows the default GUID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectExport {
    /// `FExportFlags` as on the wire: bit 0 `bHasPath`, bit 1 `bNoLoad`, bit 2
    /// `bHasNetworkChecksum`, the other bits as received.
    pub flags: u8,
    /// Present exactly when `flags` has `bHasPath`.
    pub path: Option<ObjectPath>,
}

/// The path of an exported object.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ObjectPath {
    /// The outer object.
    pub outer: ObjectRef,
    /// The object name.
    pub name: FString,
    /// Present exactly when the flags have `bHasNetworkChecksum`.
    pub network_checksum: Option<u32>,
}

impl ObjectRef {
    /// `FNetworkGUID::GetDefault()`: a reference that the receiver resolves by path.
    pub const DEFAULT_GUID: u64 = 1;
    /// `FExportFlags::bHasPath`.
    pub const HAS_PATH: u8 = 1 << 0;
    /// `FExportFlags::bHasNetworkChecksum`.
    pub const HAS_NETWORK_CHECKSUM: u8 = 1 << 2;
    /// `INTERNAL_LOAD_OBJECT_RECURSION_LIMIT`: deeper nested outers are rejected.
    pub const MAX_DEPTH: usize = 16;

    /// A plain reference by NetGUID.
    pub fn new(net_guid: u64) -> Self {
        Self {
            net_guid,
            export: None,
        }
    }

    fn read_at(
        r: &mut BitReader<'_>,
        field: &'static str,
        depth: usize,
    ) -> Result<Self, DecodeError> {
        if depth > Self::MAX_DEPTH {
            return Err(DecodeError::NestingTooDeep { field });
        }
        let net_guid = read_packed64(r, field)?;
        if net_guid != Self::DEFAULT_GUID {
            return Ok(Self::new(net_guid));
        }
        let flags = u8::try_from(r.read_bits(8).map_err(read_err(field))?).unwrap_or_default();
        let path = if flags & Self::HAS_PATH != 0 {
            let outer = Self::read_at(r, field, depth + 1)?;
            let name = FString::read_bits(r, field)?;
            let network_checksum = if flags & Self::HAS_NETWORK_CHECKSUM != 0 {
                Some(r.read_u32_le().map_err(read_err(field))?)
            } else {
                None
            };
            Some(ObjectPath {
                outer,
                name,
                network_checksum,
            })
        } else {
            None
        };
        Ok(Self {
            net_guid,
            export: Some(Box::new(ObjectExport { flags, path })),
        })
    }

    fn write_at(
        &self,
        w: &mut BitWriter,
        field: &'static str,
        depth: usize,
    ) -> Result<(), EncodeError> {
        let inconsistent = EncodeError::Inconsistent { field };
        if depth > Self::MAX_DEPTH || self.export.is_some() != (self.net_guid == Self::DEFAULT_GUID)
        {
            return Err(inconsistent);
        }
        w.write_int_packed64(self.net_guid);
        let Some(export) = &self.export else {
            return Ok(());
        };
        if export.path.is_some() != (export.flags & Self::HAS_PATH != 0) {
            return Err(inconsistent);
        }
        w.write_bits(u64::from(export.flags), 8);
        if let Some(path) = &export.path {
            let has_checksum = export.flags & Self::HAS_NETWORK_CHECKSUM != 0;
            if path.network_checksum.is_some() != has_checksum {
                return Err(inconsistent);
            }
            path.outer.write_at(w, field, depth + 1)?;
            path.name.write_bits(w, field)?;
            if let Some(checksum) = path.network_checksum {
                w.write_u32_le(checksum);
            }
        }
        Ok(())
    }
}

impl BitCodec for ObjectRef {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        Self::read_at(r, field, 0)
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        self.write_at(w, field, 0)
    }
}
