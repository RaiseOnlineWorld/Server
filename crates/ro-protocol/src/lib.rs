//! The RiseOnline wire protocol, generated from `catalog/` by `ro-codegen` (R-PROTO-4).
//!
//! The modules re-exported here are written by `ro-codegen generate` into `src/generated/` and must
//! not be edited by hand; `ro-codegen check` proves that they match the catalog. The rest of the
//! crate is the hand-written runtime the generated code is built on: errors, byte and bit readers,
//! raw text types and the Unreal types with their own net serializer.
//!
//! - TCP messages work at the payload level: opcode, sub-opcode and fields. Framing and the cipher
//!   belong to the transport (Phase 1). [`decode_tcp`] picks the layout by opcode, sub-opcode,
//!   direction and `when`.
//! - The login HTTP API bodies are `serde` structs in [`http`]; `http::decode_http_body` picks the
//!   object by path and direction.
//! - UDP codecs read from and write to [`ro_bitstream`] streams; they read what belongs to them and
//!   leave the rest of the stream to the caller.
//! - Replicated classes ([`udp`]) write and read RepLayout property tapes through the runtime in
//!   [`rep`].

pub mod bits;
mod error;
mod fstring;
mod generated;
pub mod matrix;
pub mod refusal;
pub mod rep;
pub mod sio;
pub mod tables;
pub mod text;
pub mod ue;
pub mod wire;
pub mod wire_dump;

pub use error::{DecodeError, Dir, EncodeError};
pub use fstring::{FString, FStringError};
pub use generated::build::CLIENT_BUILD;
pub use generated::tcp::{TcpMessage, decode_tcp};
pub use generated::{
    constants, enums, facts, http, nmt, packet, rpcs, socketio, structs, tcp, udp,
};
