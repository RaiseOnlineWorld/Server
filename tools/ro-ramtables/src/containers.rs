//! Walking UE containers in dump memory: `TArray`, `TSet`/`TMap` (sparse array plus allocation bits)
//! and the client's sharded maps. Headers are validated before any element is read.

use crate::decode::split_array;
use crate::error::{Error, Result};
use crate::minidump::{at, element, span};
use crate::ue::Ue;

/// Largest element count accepted for one container.
pub const MAX_ELEMENTS: i32 = 10_000_000;
/// Bits held inline by the TBitArray allocator (4 x u32).
const INLINE_BITS: i32 = 128;

/// The live elements of one container.
#[derive(Debug, Clone, Default)]
pub struct Walk {
    /// Addresses of the live elements, in sparse-array order.
    pub elements: Vec<u64>,
    /// The element count the container itself declares (`Num`, or `Num - NumFree` for a set).
    pub declared: u64,
}

fn header<const N: usize>(b: &[u8], at: usize, addr: u64) -> Result<[u8; N]> {
    b.get(at..at + N)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| Error::invalid(addr, "container header"))
}

impl Ue<'_> {
    /// Elements of the `TArray` whose header is at `addr`.
    pub fn walk_array(&self, addr: u64, stride: u64) -> Result<Walk> {
        let h: [u8; 16] = self
            .dump
            .read(addr, 16)?
            .try_into()
            .map_err(|_| Error::invalid(addr, "array header"))?;
        let (ptr, num, max) = split_array(h);
        if num < 0 || num > max || num > MAX_ELEMENTS {
            return Err(Error::invalid(addr, format!("array count {num} of {max}")));
        }
        let n = u64::try_from(num).map_err(|_| Error::invalid(addr, "count"))?;
        let len = span(ptr, n, stride)?;
        if n > 0 && !self.dump.is_captured(ptr, len) {
            return Err(Error::NotCaptured { addr: ptr, len });
        }
        let elements = (0..n)
            .map(|i| element(ptr, i, stride))
            .collect::<Result<Vec<u64>>>()?;
        Ok(Walk {
            elements,
            declared: n,
        })
    }

    /// Live elements of the `TSet`/`TMap` whose header is at `addr`.
    pub fn walk_set(&self, addr: u64, stride: u64) -> Result<Walk> {
        let h = self.dump.read(addr, 56)?;
        let (ptr, num, max) = split_array(header::<16>(&h, 0, addr)?);
        let secondary = u64::from_le_bytes(header::<8>(&h, 32, addr)?);
        let num_bits = i32::from_le_bytes(header::<4>(&h, 40, addr)?);
        let max_bits = i32::from_le_bytes(header::<4>(&h, 44, addr)?);
        let num_free = i32::from_le_bytes(header::<4>(&h, 52, addr)?);
        if num < 0
            || num > max
            || num > MAX_ELEMENTS
            || num_bits != num
            || max_bits < num_bits
            || num_free < 0
            || num_free > num
        {
            return Err(Error::invalid(
                addr,
                format!(
                    "set header num {num} max {max} bits {num_bits}/{max_bits} free {num_free}"
                ),
            ));
        }
        let n = u64::try_from(num).map_err(|_| Error::invalid(addr, "count"))?;
        let words = n.div_ceil(32) * 4;
        let len = span(ptr, n, stride)?;
        if n > 0 && !self.dump.is_captured(ptr, len) {
            return Err(Error::NotCaptured { addr: ptr, len });
        }
        let bits = if max_bits > INLINE_BITS {
            self.dump.read(secondary, words)?
        } else {
            h.get(16..32)
                .ok_or_else(|| Error::invalid(addr, "inline bits"))?
                .to_vec()
        };
        let mut elements = Vec::new();
        for i in 0..n {
            let byte = bits
                .get(usize::try_from(i / 8).map_err(|_| Error::invalid(addr, "bit index"))?)
                .copied()
                .unwrap_or(0);
            if byte >> (i % 8) & 1 == 1 {
                elements.push(element(ptr, i, stride)?);
            }
        }
        let declared =
            n - u64::try_from(num_free).map_err(|_| Error::invalid(addr, "free count"))?;
        if elements.len() as u64 != declared {
            return Err(Error::invalid(
                addr,
                format!(
                    "allocation bits mark {} elements, header says {declared}",
                    elements.len()
                ),
            ));
        }
        Ok(Walk { elements, declared })
    }

    /// Live elements of the sharded map at `addr`, and the loader's row counter after the shards.
    pub fn walk_sharded(&self, addr: u64, stride: u64) -> Result<(Walk, i32)> {
        let l = self.layout;
        let mut all = Walk::default();
        for s in 0..l.sharded_shards {
            let w = self.walk_set(element(addr, s, l.tset_size)?, stride)?;
            all.elements.extend(w.elements);
            all.declared += w.declared;
        }
        let counter = self.dump.i32(at(addr, l.sharded_counter)?)?;
        Ok((all, counter))
    }
}
