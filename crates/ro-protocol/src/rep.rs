//! Runtime of the generated replicated classes (`ro_protocol::udp::<Class>Rep`): the dirty-bit
//! wrapper [`Rep`], the field selection [`FieldMask`], the traits the generated structs implement and
//! the hooks for object references ([`RepContext`]).
//!
//! A class writes its properties as the RepLayout tape of `FRepLayout::SendProperties`
//! (UE 5.8.2 `Engine/Private/RepLayout.cpp:2955-2998`): one `bDoChecksum` bit (always 0, the
//! engine's `ENABLE_PROPERTY_CHECKSUMS` is defined, `RepLayout.cpp:579`, and `GDoPropertyChecksum` is
//! off), then per property its handle as a packed integer and its value as `NetSerializeItem` writes
//! it (`SendProperties_r`, `RepLayout.cpp:2767-2950`), in ascending handle order, then the handle 0.
//! A dynamic array is its handle, a `u16` element count, the handles and values of its elements
//! (element handle = index × handles per element + handle within the element,
//! `FRepHandleIterator::NextHandle`, `RepLayout.cpp:2318-2362`) and the handle 0. A tape without
//! properties is not written at all (`RepLayout.cpp:2988-2996`). Handles are the flattened RepLayout
//! command handles of the build layer, root class first (prototype `docs/pc-rpc-sequence.md`
//! "Grammar", `docs/live-kick-investigation.md` "What fixed it").

use ro_bitstream::{BitReader, BitWriter};

use crate::tables::{ClassInfo, RpcInfo};
use crate::ue::{ObjectRef, read_packed32};
use crate::{DecodeError, EncodeError};

/// A replicated value with its dirty bit. A field that was never set is not written.
#[derive(Debug, Clone, PartialEq)]
pub struct Rep<T> {
    value: Option<T>,
    dirty: bool,
}

impl<T> Default for Rep<T> {
    fn default() -> Self {
        Self::unset()
    }
}

impl<T> Rep<T> {
    /// A field without a value.
    pub const fn unset() -> Self {
        Self {
            value: None,
            dirty: false,
        }
    }

    /// A value that was received or is already known to the other side: set, not dirty.
    pub fn received(value: T) -> Self {
        Self {
            value: Some(value),
            dirty: false,
        }
    }

    /// The value, if one was set.
    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Whether the value changed since the dirty bit was last cleared.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Marks the value as sent.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Marks a set value for sending again; an unset field stays clean.
    pub fn mark_dirty(&mut self) {
        self.dirty = self.value.is_some();
    }

    /// The value for the writer; an unset field selected for writing is an error.
    pub fn get(&self, field: &'static str) -> Result<&T, EncodeError> {
        self.value.as_ref().ok_or(EncodeError::Unset { field })
    }
}

impl<T: PartialEq> Rep<T> {
    /// Stores the value and sets the dirty bit when it differs from the stored one (or none was
    /// stored), as the engine sends a property only when it differs from the last sent state.
    pub fn set(&mut self, value: T) {
        if self.value.as_ref() != Some(&value) {
            self.value = Some(value);
            self.dirty = true;
        }
    }
}

/// A set of field indices of one class: positions in [`ClassInfo::fields`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct FieldMask {
    words: [u64; 4],
}

/// Bits per word of a [`FieldMask`].
const WORD_BITS: usize = 64;

impl FieldMask {
    /// The largest number of fields a class may have; the generator refuses larger classes.
    pub const CAPACITY: usize = 256;

    /// No field.
    pub const fn empty() -> Self {
        Self { words: [0; 4] }
    }

    /// The first `count` fields (at most [`CAPACITY`](Self::CAPACITY)).
    pub fn first(count: usize) -> Self {
        let mut mask = Self::empty();
        for index in 0..count.min(Self::CAPACITY) {
            mask.insert(index);
        }
        mask
    }

    /// The fields of `class` with these names; `None` when a name is not a field of the class.
    pub fn of_names(class: &ClassInfo, names: &[&str]) -> Option<Self> {
        let mut mask = Self::empty();
        for name in names {
            mask.insert(class.field_index(name)?);
        }
        Some(mask)
    }

    /// Adds a field; `false` when the index is not below [`CAPACITY`](Self::CAPACITY).
    pub fn insert(&mut self, index: usize) -> bool {
        match self.words.get_mut(index / WORD_BITS) {
            Some(word) => {
                *word |= 1 << (index % WORD_BITS);
                true
            }
            None => false,
        }
    }

    /// Removes a field.
    pub fn remove(&mut self, index: usize) {
        if let Some(word) = self.words.get_mut(index / WORD_BITS) {
            *word &= !(1 << (index % WORD_BITS));
        }
    }

    /// Whether the field is in the set.
    pub fn contains(&self, index: usize) -> bool {
        self.words
            .get(index / WORD_BITS)
            .is_some_and(|word| word & (1 << (index % WORD_BITS)) != 0)
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|w| *w == 0)
    }

    /// Number of fields in the set.
    pub fn len(&self) -> usize {
        self.words
            .iter()
            .map(|w| usize::try_from(w.count_ones()).unwrap_or(0))
            .sum()
    }

    /// The fields in both sets.
    pub fn intersection(&self, other: &Self) -> Self {
        let mut out = *self;
        for (word, other) in out.words.iter_mut().zip(other.words) {
            *word &= other;
        }
        out
    }

    /// The fields in either set.
    pub fn union(&self, other: &Self) -> Self {
        let mut out = *self;
        for (word, other) in out.words.iter_mut().zip(other.words) {
            *word |= other;
        }
        out
    }

    /// The field indices in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        (0..Self::CAPACITY).filter(|i| self.contains(*i))
    }

    /// Whether every field is below `count`.
    pub fn is_within(&self, count: usize) -> bool {
        self.iter().all(|i| i < count)
    }
}

/// What [`ReplicatedClass::read_props`] read: the class value with the received fields set (not
/// dirty) and the others unset, and which fields were received.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldUpdates<T> {
    /// The fields that were in the tape.
    pub received: FieldMask,
    /// The values: the received fields are set.
    pub values: T,
}

/// The connection's package map as the property codecs see it. Implemented by the replication
/// layer (`ro-net-ue`); tests use a double.
pub trait RepContext {
    /// Called for every object reference before a tape writes it. The engine writes the NetGUID
    /// and queues the export of an object the connection has not acknowledged
    /// (`UPackageMapClient::SerializeObject`, UE 5.8.2 `Engine/Private/PackageMapClient.cpp:324-356`)
    /// and lists it among the must-be-mapped GUIDs of the bunch (`PackageMapClient.cpp:902-908`).
    /// An error stops the encoding, and nothing is written.
    fn object_written(
        &mut self,
        object: &ObjectRef,
        field: &'static str,
    ) -> Result<(), EncodeError>;

    /// Called for every object reference a tape read: the receiver looks the NetGUID up and tracks
    /// it when unmapped (`PackageMapClient.cpp:358-410`). An error stops the decoding.
    fn object_read(&mut self, object: &ObjectRef, field: &'static str) -> Result<(), DecodeError>;

    /// A position in the references recorded so far, for [`rollback`](Self::rollback). A writer
    /// that fails after some of its references were recorded takes them back, so a failed write
    /// leaves no export behind. The default records nothing.
    fn mark(&self) -> usize {
        0
    }

    /// Forgets the references recorded after `mark`. The default records nothing.
    fn rollback(&mut self, _mark: usize) {}
}

/// A generated replicated class value. Object safe, so the replication layer can hold actors of
/// different classes.
pub trait Replicated {
    /// The class: name, path, checksum and the table of its fields.
    fn class(&self) -> &'static ClassInfo;

    /// Appends the property tape of the fields in `mask`; nothing when `mask` is empty. On error
    /// nothing is written. A selected field that was never set is [`EncodeError::Unset`]; an index
    /// that is not a field of the class is [`EncodeError::OutOfRange`].
    fn write_props(
        &self,
        w: &mut BitWriter,
        mask: &FieldMask,
        ctx: &mut dyn RepContext,
    ) -> Result<(), EncodeError>;

    /// The fields whose dirty bit is set.
    fn dirty_mask(&self) -> FieldMask;

    /// Clears every dirty bit.
    fn clear_dirty(&mut self);
}

/// The static side of a generated class: its table and the reader.
pub trait ReplicatedClass: Replicated + Sized {
    /// The class table, the same as [`Replicated::class`].
    const CLASS: &'static ClassInfo;

    /// Reads one property tape. Handles must be fields of the class in ascending order; an array
    /// must carry every member of every element. The rest of the stream is left to the caller.
    fn read_props(
        r: &mut BitReader<'_>,
        ctx: &mut dyn RepContext,
    ) -> Result<FieldUpdates<Self>, DecodeError>;
}

/// A generated RPC parameter struct (`ro_protocol::rpcs::<class>::<Name>Params`): its row of the
/// RPC table and the parameter writer and reader of the replication layer.
///
/// The writer follows `FRepLayout::SendPropertiesForRPC` on a connection that is not internal-ack
/// (UE 5.8.2 `Engine/Private/RepLayout.cpp:7046-7076`): a `bool` parameter is its bit; any other
/// parameter is a send bit and, when it is set, the value as `NetSerializeItem` writes it. The send
/// bit is `!Identical(value, nullptr)`: a parameter equal to its zero value (0, `0.0`, the empty
/// string, `NAME_None`, the null object, the empty array) is not sent, even when it is `Some`; a
/// struct is never identical to the null comparand (`UScriptStruct::CompareScriptStruct`,
/// `CoreUObject/Private/UObject/Class.cpp:3663-3669`), so a struct parameter is always sent and an
/// unset one is [`EncodeError::Unset`]. Every object reference is passed to
/// [`RepContext::object_written`] before anything is written; on error nothing is written.
pub trait Rpc: Sized {
    /// The RPC's row of `ro_protocol::rpcs::RPCS`.
    const INFO: &'static RpcInfo;

    /// Appends the parameters (the field payload of the RPC).
    fn write_params(&self, w: &mut BitWriter, ctx: &mut dyn RepContext) -> Result<(), EncodeError>;

    /// Reads the parameters; every object reference read is passed to [`RepContext::object_read`].
    /// The rest of the stream is left to the caller.
    fn read_params(r: &mut BitReader<'_>, ctx: &mut dyn RepContext) -> Result<Self, DecodeError>;
}

/// Whether a float parameter equals the zero comparand: `FFloatProperty::Identical` compares with
/// `==`, so `-0.0` is zero too and NaN is not.
pub fn float_is_zero(x: f64) -> bool {
    x.classify() == std::num::FpCategory::Zero
}

/// Writes a property handle (`WritePropertyHandle`, `RepLayout.cpp:1921-1944`).
pub fn write_handle(w: &mut BitWriter, handle: u32) {
    w.write_int_packed(handle);
}

/// The handle of a member of an array element: `index × per_element + relative`.
pub fn element_handle(
    index: usize,
    per_element: u32,
    relative: u32,
    field: &'static str,
) -> Result<u32, EncodeError> {
    u32::try_from(index)
        .ok()
        .and_then(|i| i.checked_mul(per_element))
        .and_then(|h| h.checked_add(relative))
        .ok_or(EncodeError::OutOfRange { field })
}

/// [`element_handle`] for the reader.
pub fn expected_element_handle(
    index: usize,
    per_element: u32,
    relative: u32,
    field: &'static str,
) -> Result<u32, DecodeError> {
    element_handle(index, per_element, relative, field)
        .map_err(|_| DecodeError::InvalidLength { field })
}

/// Checks that `mask` names only fields of a class with `count` fields.
pub fn check_mask(mask: &FieldMask, count: usize, class: &'static str) -> Result<(), EncodeError> {
    if mask.is_within(count) {
        Ok(())
    } else {
        Err(EncodeError::OutOfRange { field: class })
    }
}

/// Reads the `bDoChecksum` bit that opens a tape; tapes with checksums are not read.
pub fn read_tape_start(r: &mut BitReader<'_>, class: &'static str) -> Result<(), DecodeError> {
    if r.read_bit().map_err(crate::bits::read_err(class))? {
        return Err(DecodeError::Unsupported {
            field: class,
            what: "a property tape with checksums",
        });
    }
    Ok(())
}

/// Reads the next property handle of a tape: 0 ends it, any other must be above `previous`.
pub fn read_handle(
    r: &mut BitReader<'_>,
    previous: &mut u32,
    field: &'static str,
) -> Result<u32, DecodeError> {
    let handle = read_packed32(r, field)?;
    if handle == 0 {
        return Ok(0);
    }
    if handle <= *previous {
        return Err(DecodeError::InvalidHandle { field, handle });
    }
    *previous = handle;
    Ok(handle)
}

/// Reads a handle that must be `expected`.
pub fn expect_handle(
    r: &mut BitReader<'_>,
    expected: u32,
    field: &'static str,
) -> Result<(), DecodeError> {
    let handle = read_packed32(r, field)?;
    if handle == expected {
        Ok(())
    } else {
        Err(DecodeError::InvalidHandle { field, handle })
    }
}
