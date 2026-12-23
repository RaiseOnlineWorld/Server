//! `FUniqueNetIdRepl` as `NetSerialize` reads and writes it (`OnlineReplStructs.cpp`).

use ro_bitstream::{BitReader, BitWriter};

use crate::bits::{BitCodec, read_err};
use crate::{DecodeError, EncodeError, FString};

/// `EUniqueIdEncodingFlags::IsEncoded`.
const IS_ENCODED: u8 = 1 << 0;
/// `EUniqueIdEncodingFlags::IsEmpty`.
const IS_EMPTY: u8 = 1 << 1;
/// The type hash is in the upper five bits of the flags.
const TYPE_HASH_SHIFT: u32 = 3;
/// `TypeHash_V2`: an online services account id follows.
const TYPE_HASH_V2: u8 = 30;
/// `TypeHash_Other`: the subsystem name follows as a string.
const TYPE_HASH_OTHER: u8 = 31;
/// `MaxNetArraySerialize` for a byte array (`Array.h`).
const MAX_NET_BYTE_ARRAY: usize = 16 * 1024 * 1024;

/// A unique net id: the encoding flags byte and what they say follows.
///
/// Type hash 0 means the default online subsystem. The engine treats a zero replication hash of
/// that subsystem as invalid and reads nothing more; the payload here assumes it is not zero, which
/// depends on the client's configuration (guessed).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UniqueNetId {
    /// `EUniqueIdEncodingFlags` as on the wire.
    pub flags: u8,
    /// What follows; it must agree with `flags`.
    pub payload: NetIdPayload,
}

/// What follows the flags of a unique net id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NetIdPayload {
    /// Encoded and empty: nothing.
    Empty,
    /// Encoded with type hash 30: the online services type and the account id bytes (`i32` count).
    V2 {
        /// `EOnlineServices`.
        services: u8,
        /// The replication data.
        data: Vec<u8>,
    },
    /// Type hash 31 with a name that is `None` as an `FName` (empty or "None"): the engine stops
    /// reading after the name.
    InvalidType {
        /// The subsystem name.
        type_name: FString,
    },
    /// Encoded: the subsystem name for type hash 31, then a `u8` size and that many bytes.
    Encoded {
        /// The subsystem name, present exactly for type hash 31.
        type_name: Option<FString>,
        /// The packed hex digits.
        bytes: Vec<u8>,
    },
    /// Not encoded: the subsystem name for type hash 31, then the id as a string.
    Unencoded {
        /// The subsystem name, present exactly for type hash 31.
        type_name: Option<FString>,
        /// The id.
        contents: FString,
    },
}

impl UniqueNetId {
    /// The empty id, as the engine writes an invalid one.
    pub fn empty() -> Self {
        Self {
            flags: IS_ENCODED | IS_EMPTY,
            payload: NetIdPayload::Empty,
        }
    }

    fn type_hash(flags: u8) -> u8 {
        flags >> TYPE_HASH_SHIFT
    }
}

/// Whether the text makes `FName(*Text) == NAME_None`.
fn is_name_none(name: &FString) -> bool {
    name.to_text()
        .is_ok_and(|t| t.is_empty() || t.eq_ignore_ascii_case("none"))
}

fn read_type_name(
    r: &mut BitReader<'_>,
    flags: u8,
    field: &'static str,
) -> Result<Result<Option<FString>, FString>, DecodeError> {
    if UniqueNetId::type_hash(flags) != TYPE_HASH_OTHER {
        return Ok(Ok(None));
    }
    let name = FString::read_bits(r, field)?;
    Ok(if is_name_none(&name) {
        Err(name)
    } else {
        Ok(Some(name))
    })
}

impl BitCodec for UniqueNetId {
    fn read(r: &mut BitReader<'_>, field: &'static str) -> Result<Self, DecodeError> {
        let flags = u8::try_from(r.read_bits(8).map_err(read_err(field))?).unwrap_or_default();
        let encoded = flags & IS_ENCODED != 0;
        let payload = if encoded && flags & IS_EMPTY != 0 {
            NetIdPayload::Empty
        } else if encoded && Self::type_hash(flags) == TYPE_HASH_V2 {
            let services =
                u8::try_from(r.read_bits(8).map_err(read_err(field))?).unwrap_or_default();
            let count = i32::from_le_bytes(r.read_u32_le().map_err(read_err(field))?.to_le_bytes());
            let count = usize::try_from(count).map_err(|_| DecodeError::InvalidLength { field })?;
            if count > MAX_NET_BYTE_ARRAY {
                return Err(DecodeError::TooLong {
                    field,
                    count: u64::try_from(count).unwrap_or(u64::MAX),
                });
            }
            let data = r.read_bytes(count).map_err(read_err(field))?;
            NetIdPayload::V2 { services, data }
        } else {
            match read_type_name(r, flags, field)? {
                Err(type_name) => NetIdPayload::InvalidType { type_name },
                Ok(type_name) if encoded => {
                    let size =
                        u8::try_from(r.read_bits(8).map_err(read_err(field))?).unwrap_or_default();
                    let bytes = r.read_bytes(usize::from(size)).map_err(read_err(field))?;
                    NetIdPayload::Encoded { type_name, bytes }
                }
                Ok(type_name) => NetIdPayload::Unencoded {
                    type_name,
                    contents: FString::read_bits(r, field)?,
                },
            }
        };
        Ok(Self { flags, payload })
    }

    fn write(&self, w: &mut BitWriter, field: &'static str) -> Result<(), EncodeError> {
        let inconsistent = EncodeError::Inconsistent { field };
        let encoded = self.flags & IS_ENCODED != 0;
        let empty = self.flags & IS_EMPTY != 0;
        let hash = Self::type_hash(self.flags);
        let other = hash == TYPE_HASH_OTHER;
        let named = |name: &Option<FString>| {
            name.is_some() == other && !name.as_ref().is_some_and(is_name_none)
        };
        let agrees = match &self.payload {
            NetIdPayload::Empty => encoded && empty,
            NetIdPayload::V2 { .. } => encoded && !empty && hash == TYPE_HASH_V2,
            NetIdPayload::InvalidType { type_name } => {
                other && !(encoded && empty) && is_name_none(type_name)
            }
            NetIdPayload::Encoded { type_name, bytes } => {
                encoded
                    && !empty
                    && hash != TYPE_HASH_V2
                    && named(type_name)
                    && bytes.len() <= usize::from(u8::MAX)
            }
            NetIdPayload::Unencoded { type_name, .. } => !encoded && named(type_name),
        };
        if !agrees {
            return Err(inconsistent);
        }
        w.write_bits(u64::from(self.flags), 8);
        match &self.payload {
            NetIdPayload::Empty => {}
            NetIdPayload::V2 { services, data } => {
                let count = i32::try_from(data.len()).map_err(|_| EncodeError::TooLong {
                    field,
                    len: data.len(),
                })?;
                if data.len() > MAX_NET_BYTE_ARRAY {
                    return Err(EncodeError::TooLong {
                        field,
                        len: data.len(),
                    });
                }
                w.write_bits(u64::from(*services), 8);
                w.write_u32_le(u32::from_le_bytes(count.to_le_bytes()));
                w.write_bytes(data);
            }
            NetIdPayload::InvalidType { type_name } => type_name.write_bits(w, field)?,
            NetIdPayload::Encoded { type_name, bytes } => {
                if let Some(name) = type_name {
                    name.write_bits(w, field)?;
                }
                let size = u8::try_from(bytes.len()).map_err(|_| inconsistent.clone())?;
                w.write_bits(u64::from(size), 8);
                w.write_bytes(bytes);
            }
            NetIdPayload::Unencoded {
                type_name,
                contents,
            } => {
                if let Some(name) = type_name {
                    name.write_bits(w, field)?;
                }
                contents.write_bits(w, field)?;
            }
        }
        Ok(())
    }
}
