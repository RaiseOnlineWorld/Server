//! Bunches: the units of channel data inside a connection packet (`FInBunch`, `FOutBunch`).
//!
//! A bunch on the wire is a [`BunchHeader`] followed by `bunch_data_bits` payload bits
//! (`UNetConnection::SendRawBunch`, `ReceivedPacket`). A bunch the channel layer sends is split as
//! the engine does in `UChannel::SendBunch` (DataChannel.cpp:1249-1520):
//!
//! - every export section (package map exports, Task 26) is a bunch of its own with
//!   `has_package_map_exports`, sent in front of the data; a section is never split;
//! - data longer than [`MAX_SINGLE_BUNCH`] bits is cut into pieces of [`MAX_PARTIAL_BUNCH`] bits
//!   (whole bytes; only the last piece may end inside a byte);
//! - when this gives more than one bunch, all of them are partial: the first is
//!   `partial_initial` and alone carries `open`, the last is `partial_final` and alone carries
//!   `close`.

use ro_bitstream::{BitError, BitReader, BitWriter};
use ro_protocol::packet::{
    BunchHeader, ENAME_ACTOR, ENAME_CONTROL, MAX_CHANNELS, MAX_CONSTRUCTED_PARTIAL_BUNCH_BYTES,
    MAX_SINGLE_BUNCH_BITS,
};
use ro_protocol::ue::Name;
use ro_protocol::{DecodeError, EncodeError};

/// Bits per byte.
const BYTE_BITS: usize = u8::BITS as usize;

/// Most payload bits of one bunch (`GetMaxSingleBunchSizeBits`).
pub const MAX_SINGLE_BUNCH: usize = MAX_SINGLE_BUNCH_BITS as usize;

/// Payload bits of every partial bunch but the last: the whole bytes of [`MAX_SINGLE_BUNCH`]
/// (`MAX_PARTIAL_BUNCH_SIZE_BITS`, DataChannel.cpp:1298-1302).
pub const MAX_PARTIAL_BUNCH: usize = MAX_SINGLE_BUNCH / BYTE_BITS * BYTE_BITS;

/// Most payload bits of a whole bunch, sent at once or reassembled from partial bunches
/// (`net.MaxConstructedPartialBunchSizeBytes`, catalog `MAX_CONSTRUCTED_PARTIAL_BUNCH_BYTES`).
pub const MAX_BUNCH_BYTES: usize = MAX_CONSTRUCTED_PARTIAL_BUNCH_BYTES as usize;

/// Channel indices of a connection.
const CHANNELS: u32 = MAX_CHANNELS;

/// An owned bit string, LSB first (the payload of a bunch, an export section).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bits {
    /// The bits; bits past `len` are zero.
    bytes: Vec<u8>,
    /// Number of bits.
    len: usize,
}

impl Bits {
    /// No bits.
    pub fn new() -> Self {
        Self::default()
    }

    /// The bits written to `w`.
    pub fn from_writer(w: BitWriter) -> Self {
        let len = w.num_bits();
        Self {
            bytes: w.finish(false),
            len,
        }
    }

    /// The first `len` bits of `bytes` (fewer when `bytes` is shorter).
    pub fn from_bytes(bytes: &[u8], len: usize) -> Self {
        let mut w = BitWriter::new();
        let len = len.min(bytes.len().saturating_mul(BYTE_BITS));
        // `len` fits `bytes`, so the write cannot fail.
        let _ = w.write_raw_bits(bytes, len);
        Self::from_writer(w)
    }

    /// Number of bits.
    pub fn len(&self) -> usize {
        self.len
    }

    /// `true` without bits.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bits as bytes; the last byte is padded with zero bits.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// A reader over the bits.
    pub fn reader(&self) -> BitReader<'_> {
        BitReader::new(&self.bytes, self.len)
    }

    /// Appends the bits to `w`.
    pub fn write_to(&self, w: &mut BitWriter) {
        // `bytes` always holds `len` bits, so the write cannot fail.
        let _ = w.write_raw_bits(&self.bytes, self.len);
    }

    /// Appends `other`.
    pub fn append(&mut self, other: &Self) {
        if self.len.is_multiple_of(BYTE_BITS) {
            self.bytes.truncate(self.len / BYTE_BITS);
            let other_bytes = other.len.div_ceil(BYTE_BITS);
            self.bytes
                .extend_from_slice(other.bytes.get(..other_bytes).unwrap_or(&other.bytes));
            self.len = self.len.saturating_add(other.len);
            return;
        }
        let mut w = BitWriter::new();
        self.write_to(&mut w);
        other.write_to(&mut w);
        *self = Self::from_writer(w);
    }

    /// `len` bits from bit `start`; `start` is a multiple of 8.
    fn slice_bytes(&self, start: usize, len: usize) -> Self {
        let first = start / BYTE_BITS;
        Self::from_bytes(self.bytes.get(first..).unwrap_or_default(), len)
    }

    /// Reads `len` bits from `r`.
    pub(crate) fn read(r: &mut BitReader<'_>, len: usize) -> Result<Self, BitError> {
        if len > r.remaining() {
            return Err(BitError::Overrun {
                wanted: len,
                remaining: r.remaining(),
            });
        }
        let mut w = BitWriter::new();
        let mut left = len;
        while left > 0 {
            let take = left.min(u64::BITS as usize);
            let take_u32 = u32::try_from(take).unwrap_or(u64::BITS);
            w.write_bits(r.read_bits(take_u32)?, take_u32);
            left -= take;
        }
        Ok(Self::from_writer(w))
    }
}

/// The payload of a bunch the game sends or receives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BunchPayload {
    /// Export sections (Task 26 `write_exports`), each already bounded to one bunch
    /// ([`MAX_SINGLE_BUNCH`] bits); each is sent as an export bunch in front of the data. Always
    /// empty for a received bunch: the client never sends exports (the connection closes).
    pub exports: Vec<Bits>,
    /// The data starts with the list of NetGUIDs the receiver must have mapped.
    pub has_must_be_mapped_guids: bool,
    /// The bunch content.
    pub data: Bits,
}

/// Why a bunch could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BunchError {
    /// The header is malformed or truncated (`BunchHeaderOverflow`).
    #[error("bunch header: {0}")]
    Header(#[from] DecodeError),
    /// The header claims more payload bits than the packet holds (`BunchDataOverflow`).
    #[error("bunch claims {claimed} payload bits, {remaining} remain in the packet")]
    DataOverflow {
        /// Payload bits the header claims.
        claimed: usize,
        /// Bits left in the packet.
        remaining: usize,
    },
}

/// A bunch as it travels: header and payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireBunch {
    header: BunchHeader,
    data: Bits,
}

impl WireBunch {
    /// A bunch of `header` and `data`; the header's `bunch_data_bits` is set from `data`.
    ///
    /// # Errors
    /// [`EncodeError::OutOfRange`] when `data` is longer than one bunch can say.
    pub fn new(mut header: BunchHeader, data: Bits) -> Result<Self, EncodeError> {
        header.bunch_data_bits =
            u32::try_from(data.len()).map_err(|_| EncodeError::OutOfRange {
                field: "BunchHeader.bunch_data_bits",
            })?;
        Ok(Self { header, data })
    }

    /// Reads one bunch: header, then its payload bits.
    ///
    /// # Errors
    /// [`BunchError::Header`] for a malformed header, [`BunchError::DataOverflow`] when the packet
    /// holds fewer bits than the header claims. Never panics (R-PROTO-7).
    pub fn read(r: &mut BitReader<'_>) -> Result<Self, BunchError> {
        let header = BunchHeader::decode(r)?;
        let claimed = usize::try_from(header.bunch_data_bits).unwrap_or(usize::MAX);
        let remaining = r.remaining();
        let data =
            Bits::read(r, claimed).map_err(|_| BunchError::DataOverflow { claimed, remaining })?;
        Ok(Self { header, data })
    }

    /// Appends header and payload to `w`. On error nothing is written.
    ///
    /// # Errors
    /// The header's encode errors (a field out of its range).
    pub fn write(&self, w: &mut BitWriter) -> Result<(), EncodeError> {
        self.header.encode(w)?;
        self.data.write_to(w);
        Ok(())
    }

    /// Bits of header and payload.
    ///
    /// # Errors
    /// As [`WireBunch::write`].
    pub fn num_bits(&self) -> Result<usize, EncodeError> {
        let mut w = BitWriter::new();
        self.header.encode(&mut w)?;
        Ok(w.num_bits().saturating_add(self.data.len()))
    }

    /// The header.
    pub fn header(&self) -> &BunchHeader {
        &self.header
    }

    /// The payload.
    pub fn data(&self) -> &Bits {
        &self.data
    }

    /// Splits into header and payload.
    pub(crate) fn into_parts(self) -> (BunchHeader, Bits) {
        (self.header, self.data)
    }

    /// Appends `more` to the payload (merging control messages, DataChannel.cpp:1341-1365).
    pub(crate) fn append_data(&mut self, more: &Bits) -> Result<(), EncodeError> {
        let mut data = std::mem::take(&mut self.data);
        data.append(more);
        let bits = u32::try_from(data.len()).map_err(|_| EncodeError::OutOfRange {
            field: "BunchHeader.bunch_data_bits",
        })?;
        self.header.bunch_data_bits = bits;
        self.data = data;
        Ok(())
    }
}

/// Index of a channel of a connection (`ChIndex`): 0 is the control channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChannelIndex(u32);

impl ChannelIndex {
    /// The control channel.
    pub const CONTROL: Self = Self(0);

    /// The index, if it is below the channel count ([`MAX_CHANNELS`]).
    pub fn new(index: u32) -> Option<Self> {
        (index < CHANNELS).then_some(Self(index))
    }

    /// The index.
    pub fn get(self) -> u32 {
        self.0
    }
}

/// Names one [`crate::UeConnection::send_bunch`] call, so that the sender can tell which of its
/// export sections went out in which packet ([`crate::ExportCommit`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BunchId(pub(crate) u64);

impl BunchId {
    /// The id.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// The type of a channel, from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChannelKind {
    /// The control channel (NMT messages).
    Control,
    /// An actor channel.
    Actor,
}

impl ChannelKind {
    /// The hard-coded name the bunch header carries.
    pub(crate) fn name(self) -> Name {
        match self {
            Self::Control => Name::Hardcoded(ENAME_CONTROL),
            Self::Actor => Name::Hardcoded(ENAME_ACTOR),
        }
    }

    /// The kind a channel name names; `None` for every other name.
    pub(crate) fn from_name(name: &Name) -> Option<Self> {
        match name {
            Name::Hardcoded(ENAME_CONTROL) => Some(Self::Control),
            Name::Hardcoded(ENAME_ACTOR) => Some(Self::Actor),
            _ => None,
        }
    }
}

/// One bunch of a split send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    /// An export section.
    pub(crate) exports: bool,
    /// The bits.
    pub(crate) data: Bits,
}

/// Why a payload cannot be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SplitError {
    /// The data is larger than [`MAX_BUNCH_BYTES`] (the engine refuses it, `IsBunchTooLarge`).
    #[error("bunch of {bits} bits exceeds the {MAX_BUNCH_BYTES}-byte limit")]
    TooLarge {
        /// Data bits.
        bits: usize,
    },
    /// An export section is larger than one bunch; sections are never split.
    #[error("export section of {bits} bits exceeds one bunch ({MAX_SINGLE_BUNCH} bits)")]
    ExportTooLarge {
        /// Section bits.
        bits: usize,
    },
}

/// The bunches of one send, in order (`UChannel::SendBunch`): export sections, then the data, cut
/// into [`MAX_PARTIAL_BUNCH`]-bit pieces when it is longer than [`MAX_SINGLE_BUNCH`].
pub(crate) fn split(payload: &BunchPayload) -> Result<Vec<Piece>, SplitError> {
    let bits = payload.data.len();
    if bits.div_ceil(BYTE_BITS) > MAX_BUNCH_BYTES {
        return Err(SplitError::TooLarge { bits });
    }
    let mut pieces = Vec::new();
    for section in &payload.exports {
        if section.len() > MAX_SINGLE_BUNCH {
            return Err(SplitError::ExportTooLarge {
                bits: section.len(),
            });
        }
        pieces.push(Piece {
            exports: true,
            data: section.clone(),
        });
    }
    if bits > MAX_SINGLE_BUNCH {
        let mut start = 0;
        while start < bits {
            let len = (bits - start).min(MAX_PARTIAL_BUNCH);
            pieces.push(Piece {
                exports: false,
                data: payload.data.slice_bytes(start, len),
            });
            start += len;
        }
    } else {
        pieces.push(Piece {
            exports: false,
            data: payload.data.clone(),
        });
    }
    Ok(pieces)
}
