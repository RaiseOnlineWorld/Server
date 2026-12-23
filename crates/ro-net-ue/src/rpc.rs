//! RPC fields of an actor channel (`UActorChannel::WriteFieldHeaderAndPayload` /
//! `ReadFieldHeaderAndPayload`, UE 5.8.2 `Engine/Private/DataChannel.cpp:5154-5235`).
//!
//! A field is `WriteIntWrapped(FieldNetIndex, MaxIndex + 1)`, the packed payload size and the
//! payload; `FieldNetIndex` is the RPC's position in the class net cache of the object it is called
//! on (`FClassNetCacheMgr::GetClassNetCache`, `CoreUObject/Private/UObject/CoreNet.cpp:168-256`) and
//! `MaxIndex` the size of that cache (`FClassNetCache::GetMaxIndex`, build layer
//! `ClassInfo::net_field_count`). The payload of an RPC is its parameters as
//! `FRepLayout::SendPropertiesForRPC` writes them (`ro_protocol::rpcs::Rpc`). The server sends each
//! RPC call as its own content block (`UNetDriver::ProcessRemoteFunctionForChannel` writes one
//! block per call); several blocks may share a bunch.

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::bits::read_err;
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::RPCS;
use ro_protocol::tables::{ClassInfo, RpcInfo};
use ro_protocol::udp::CLASSES;
use ro_protocol::ue::read_packed32;
use ro_protocol::{DecodeError, EncodeError};

use crate::replication::{ContentObject, or_rollback, write_content_block_payload};

/// The class table of a replicated class by name.
pub fn class_info(name: &str) -> Option<&'static ClassInfo> {
    CLASSES.iter().find(|c| c.name == name)
}

/// The RPC with this field index in the class net cache of `class`.
pub fn rpc_info(class: &str, index: u32) -> Option<&'static RpcInfo> {
    RPCS.iter()
        .find(|r| r.class == class && r.index.map(u32::from) == Some(index))
}

/// `MaxIndex + 1` of a class: the bound of `WriteIntWrapped(FieldNetIndex, ..)`.
fn field_bound(class: &ClassInfo) -> Option<u32> {
    class.net_field_count.map(|n| u32::from(n) + 1)
}

/// Appends one RPC field of an object of `target_class`: the field index of `R` wrapped by the
/// class's net cache size, the packed parameter size and the parameters (`R::write_params`, which
/// passes object references to `ctx`). The engine takes both index and bound from the class net
/// cache of the object the RPC is called on (`UNetDriver::ProcessRemoteFunctionForChannel`,
/// `Engine/Private/NetDriver.cpp:3138-3145`), and the catalog lists each RPC under that concrete
/// class, so an RPC of another class, or one whose index or the class's net cache size is not
/// known for this build, is [`EncodeError::Inconsistent`]. On error nothing is written and the
/// references are taken back.
pub fn write_rpc<R: Rpc>(
    rpc: &R,
    target_class: &ClassInfo,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    let info = R::INFO;
    let inconsistent = EncodeError::Inconsistent { field: info.name };
    if info.class != target_class.name {
        return Err(inconsistent);
    }
    let index = info.index.map(u32::from).ok_or(inconsistent.clone())?;
    let bound = field_bound(target_class).ok_or(inconsistent.clone())?;
    if index.saturating_add(1) >= bound {
        return Err(inconsistent);
    }
    let out = or_rollback(ctx, |ctx| {
        let mut params = BitWriter::new();
        rpc.write_params(&mut params, ctx)?;
        let bits = u32::try_from(params.num_bits()).map_err(|_| EncodeError::TooLong {
            field: info.name,
            len: params.num_bits(),
        })?;
        let mut out = BitWriter::new();
        out.write_int_wrapped(index, bound);
        out.write_int_packed(bits);
        out.append(&params);
        Ok(out)
    })?;
    w.append(&out);
    Ok(())
}

/// Appends a content block (`bHasRepLayout` 0) for `target`, an object of `target_class`, with
/// the one RPC field of `rpc`. On error nothing is written and the references are taken back.
pub fn write_rpc_block<R: Rpc>(
    rpc: &R,
    target: &ContentObject,
    target_class: &ClassInfo,
    ctx: &mut dyn RepContext,
    w: &mut BitWriter,
) -> Result<(), EncodeError> {
    let out = or_rollback(ctx, |ctx| {
        let mut field = BitWriter::new();
        write_rpc(rpc, target_class, ctx, &mut field)?;
        let mut out = BitWriter::new();
        write_content_block_payload(target, false, &field, ctx, &mut out)?;
        Ok(out)
    })?;
    w.append(&out);
    Ok(())
}

/// A field header as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldHeader {
    /// `FieldNetIndex`.
    pub index: u32,
    /// Payload size in bits; checked against the bits left.
    pub payload_bits: usize,
}

/// Reads a field header of an object of `class`. A class without a net cache size for this
/// build, an index beyond the cache (the client cannot send one) and a payload larger than the
/// remaining bits are errors.
pub fn read_field_header(
    r: &mut BitReader<'_>,
    class: &ClassInfo,
) -> Result<FieldHeader, DecodeError> {
    const FIELD: &str = "field header";
    let bound = field_bound(class).ok_or(DecodeError::Unsupported {
        field: FIELD,
        what: "a class without a net cache size",
    })?;
    let index = r.read_int_wrapped(bound).map_err(read_err(FIELD))?;
    if index.saturating_add(1) >= bound {
        // `ReadInt` can return `MaxIndex` itself, which names no field.
        return Err(DecodeError::InvalidHandle {
            field: FIELD,
            handle: index,
        });
    }
    let payload_bits = usize::try_from(read_packed32(r, FIELD)?)
        .map_err(|_| DecodeError::InvalidLength { field: FIELD })?;
    if payload_bits > r.remaining() {
        return Err(DecodeError::Truncated {
            field: FIELD,
            needed: payload_bits,
            remaining: r.remaining(),
        });
    }
    Ok(FieldHeader {
        index,
        payload_bits,
    })
}
