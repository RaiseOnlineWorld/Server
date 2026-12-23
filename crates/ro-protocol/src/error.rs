//! Errors of the generated codecs and the direction of a message.

use std::fmt;

use ro_bitstream::BitError;
use ro_zlib::ZlibError;

/// Direction of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dir {
    /// Server to client.
    S2C,
    /// Client to server.
    C2S,
}

impl fmt::Display for Dir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::S2C => "s2c",
            Self::C2S => "c2s",
        })
    }
}

/// Why bytes or bits could not be decoded. `field` is the dotted path of the field within its
/// message, struct or RPC.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    /// The catalog has no layout for the message. `sub` is the byte after the opcode when the
    /// opcode has sub-opcodes in this direction, and `None` when it has none or is not in the
    /// catalog at all. A known sub-opcode whose first field matches no `when` is reported here too.
    #[error("no layout for opcode {opcode:#04x}, sub-opcode {sub:?}, {dir}")]
    UnknownLayout {
        /// The opcode byte.
        opcode: u8,
        /// The sub-opcode byte, see above.
        sub: Option<u8>,
        /// The direction the bytes were received in.
        dir: Dir,
    },
    /// The layout is in the catalog, but a type in it is not resolved, so no codec exists.
    #[error("opcode {opcode:#04x}, sub-opcode {sub:?}, {dir} has no codec: a type is unresolved")]
    NoCodec {
        /// The opcode byte.
        opcode: u8,
        /// The sub-opcode byte, as for `UnknownLayout`.
        sub: Option<u8>,
        /// The direction.
        dir: Dir,
    },
    /// The bytes belong to another message than the one asked for.
    #[error("the bytes are not a `{message}`")]
    NotThisMessage {
        /// The message type that was asked for.
        message: &'static str,
    },
    /// The input ended inside a field.
    #[error("`{field}`: needs {needed} more bytes or bits, {remaining} remaining")]
    Truncated {
        /// The field.
        field: &'static str,
        /// What the field needed.
        needed: usize,
        /// What was left.
        remaining: usize,
    },
    /// Bytes were left after the last field of a message or of a sized struct.
    #[error("`{field}`: {count} bytes left over")]
    TrailingBytes {
        /// The message or struct.
        field: &'static str,
        /// The number of bytes left.
        count: usize,
    },
    /// A `bool8` other than 0 or 1.
    #[error("`{field}`: {value} is not a bool")]
    InvalidBool {
        /// The field.
        field: &'static str,
        /// The byte.
        value: u8,
    },
    /// A value that is not a value of the field's enum.
    #[error("`{field}`: {value} is not a value of the enum")]
    InvalidEnum {
        /// The field.
        field: &'static str,
        /// The value on the wire.
        value: i128,
    },
    /// A field with a rejecting constant had another value.
    #[error("`{field}`: not the constant value")]
    ConstantMismatch {
        /// The field.
        field: &'static str,
    },
    /// A length or count that is negative or does not fit the platform.
    #[error("`{field}`: invalid length or count")]
    InvalidLength {
        /// The field.
        field: &'static str,
    },
    /// A count larger than the remaining input can hold, rejected before allocating.
    #[error("`{field}`: count {count} exceeds what the remaining input can hold")]
    CountTooLarge {
        /// The field.
        field: &'static str,
        /// The count on the wire.
        count: u64,
    },
    /// A compressed message could not be inflated.
    #[error("`{field}`: {source}")]
    Zlib {
        /// The field.
        field: &'static str,
        /// What zlib reported.
        #[source]
        source: ZlibError,
    },
    /// A compressed message contained another compressed message, or an object reference was
    /// nested too deep.
    #[error("`{field}`: nested too deep")]
    NestingTooDeep {
        /// The field.
        field: &'static str,
    },
    /// The bit reader failed.
    #[error("`{field}`: {source}")]
    Bits {
        /// The field.
        field: &'static str,
        /// What the reader reported.
        #[source]
        source: BitError,
    },
    /// A replicated array or bit blob is longer than the engine allows.
    #[error("`{field}`: {count} elements exceed the engine limit")]
    TooLong {
        /// The field.
        field: &'static str,
        /// The count on the wire.
        count: u64,
    },
    /// A value in a form the engine never writes, for example a packed integer with superfluous
    /// bytes. Accepting it would make the round trip inexact.
    #[error("`{field}`: not in the form the engine writes")]
    NonCanonical {
        /// The field.
        field: &'static str,
    },
    /// A control channel message index without a message in the catalog.
    #[error("unknown control channel message {index}")]
    UnknownNmt {
        /// The index byte.
        index: u8,
    },
    /// A control channel message whose layout has an unresolved type.
    #[error("control channel message {index} has no codec: a type is unresolved")]
    NmtNoCodec {
        /// The index byte.
        index: u8,
    },
    /// A RepLayout property handle that the layout does not have where it was read: unknown, not
    /// above the handle before it, or not the next one of a complete array element.
    #[error("`{field}`: property handle {handle} is not valid here")]
    InvalidHandle {
        /// The class or array field.
        field: &'static str,
        /// The handle as read.
        handle: u32,
    },
    /// Valid for the engine, but a form this codec does not read (for example root motion sources
    /// or a property tape with checksums); the reason names it.
    #[error("`{field}`: {what} is not supported")]
    Unsupported {
        /// The field.
        field: &'static str,
        /// What was found.
        what: &'static str,
    },
}

/// Why a value could not be encoded. Nothing is written in that case.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EncodeError {
    /// Content longer than its length field or prefix can express.
    #[error("`{field}`: {len} is too long for its length field")]
    TooLong {
        /// The field.
        field: &'static str,
        /// The length of the content.
        len: usize,
    },
    /// A fixed-size list of the wrong size.
    #[error("`{field}`: {actual} elements, the layout has {expected}")]
    WrongCount {
        /// The field.
        field: &'static str,
        /// The size in the layout.
        expected: usize,
        /// The size given.
        actual: usize,
    },
    /// A conditional field is missing although its condition holds.
    #[error("`{field}`: missing although its condition holds")]
    MissingConditional {
        /// The field.
        field: &'static str,
    },
    /// A conditional field is present although its condition does not hold.
    #[error("`{field}`: present although its condition does not hold")]
    UnexpectedConditional {
        /// The field.
        field: &'static str,
    },
    /// The first field does not satisfy the `when` of the message.
    #[error("`{message}`: the first field does not select this layout")]
    WhenViolated {
        /// The message type.
        message: &'static str,
    },
    /// A value outside what the field can carry on the wire.
    #[error("`{field}`: value out of range")]
    OutOfRange {
        /// The field.
        field: &'static str,
    },
    /// Parts of a value contradict each other, for example an object export without its path.
    #[error("`{field}`: inconsistent value")]
    Inconsistent {
        /// The field.
        field: &'static str,
    },
    /// A replicated field selected for writing that was never set.
    #[error("`{field}`: selected for writing but never set")]
    Unset {
        /// The field.
        field: &'static str,
    },
    /// Compressing failed.
    #[error("`{field}`: {source}")]
    Zlib {
        /// The field.
        field: &'static str,
        /// What zlib reported.
        #[source]
        source: ZlibError,
    },
    /// The bit writer failed.
    #[error("`{field}`: {source}")]
    Bits {
        /// The field.
        field: &'static str,
        /// What the writer reported.
        #[source]
        source: BitError,
    },
}
