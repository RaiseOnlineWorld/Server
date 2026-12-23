//! The `.rozh` reader (version 1, `docs/phase-4/ground-height.md` section 7b; the C# reference is
//! `ZoneHeightFile.Decode` of `tools/ro-uexport`). The file faces the reader as untrusted bytes
//! (R-PROTO-7): every check of section 7b runs before anything is allocated, and any failure is a
//! [`RozhError`], never a panic.

use super::RozhError;
use super::grid::{GridSpec, LayeredGrid, MAX_SPAN_CM};

/// The header's length; the payload follows it.
pub const HEADER_LEN: usize = 52;
/// The file's magic.
pub const MAGIC: [u8; 4] = *b"ROZH";
/// The version this reader reads.
pub const VERSION: u16 = 1;
/// The header flags of version 1: bit 0, the payload is raw DEFLATE; no other bit.
pub const FLAG_DEFLATE: u16 = 1;
/// The largest DEFLATE expansion (RFC 1951): one compressed byte inflates to at most 1032 bytes.
pub const MAX_INFLATE_RATIO: u64 = 1032;
/// The reader's largest payload buffer: 256 MiB. Ours, not the format's; the largest payload of
/// build 2026-12-04 is `L_NarunTower`'s 60.7 MB (61 million cells of 200 cm).
pub const MAX_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;

/// A little-endian field of the header at `at`.
fn field<const N: usize>(file: &[u8], at: usize) -> Result<[u8; N], RozhError> {
    file.get(at..at + N)
        .and_then(|bytes| <[u8; N]>::try_from(bytes).ok())
        .ok_or(RozhError::TooShort)
}

/// Reads a `.rozh` file into its grid (section 7b).
///
/// # Errors
/// Every failed check of section 7b as a [`RozhError`]: the magic, the version and the flags; a
/// non-finite origin; a cell size that is not finite and positive; an empty grid; the lengths
/// (`width * height + 2 * layer_total` in checked u64 arithmetic equal to `payload_length`, the
/// file exactly `52 + compressed_length` bytes); a payload above 1032 times the compressed bytes or
/// above [`MAX_PAYLOAD_BYTES`]; a base height without room for the u16 offsets; a payload that
/// does not inflate to exactly `payload_length` bytes; counts that do not add up to `layer_total`.
pub fn decode(file: &[u8]) -> Result<LayeredGrid, RozhError> {
    if file.len() < HEADER_LEN {
        return Err(RozhError::TooShort);
    }
    if field::<4>(file, 0)? != MAGIC {
        return Err(RozhError::Magic);
    }
    let version = u16::from_le_bytes(field(file, 4)?);
    if version != VERSION {
        return Err(RozhError::Version(version));
    }
    let flags = u16::from_le_bytes(field(file, 6)?);
    if flags != FLAG_DEFLATE {
        return Err(RozhError::Flags(flags));
    }
    let origin_x = f64::from_le_bytes(field(file, 8)?);
    let origin_y = f64::from_le_bytes(field(file, 16)?);
    let cell_size = f32::from_le_bytes(field(file, 24)?);
    let width = u32::from_le_bytes(field(file, 28)?);
    let height = u32::from_le_bytes(field(file, 32)?);
    let base_z = i32::from_le_bytes(field(file, 36)?);
    let layer_total = u32::from_le_bytes(field(file, 40)?);
    let payload_length = u32::from_le_bytes(field(file, 44)?);
    let compressed_length = u32::from_le_bytes(field(file, 48)?);

    let spec = GridSpec::new(origin_x, origin_y, f64::from(cell_size), width, height)?;
    let cells = spec.cells();
    let expected = u64::from(layer_total)
        .checked_mul(2)
        .and_then(|heights| cells.checked_add(heights))
        .ok_or(RozhError::Size)?;
    if u64::from(payload_length) != expected {
        return Err(RozhError::PayloadLength);
    }
    let header = u64::try_from(HEADER_LEN).map_err(|_| RozhError::Size)?;
    if u64::try_from(file.len()) != Ok(header + u64::from(compressed_length)) {
        return Err(RozhError::FileLength);
    }
    if u64::from(payload_length) > u64::from(compressed_length) * MAX_INFLATE_RATIO
        || u64::from(payload_length) > MAX_PAYLOAD_BYTES
    {
        return Err(RozhError::PayloadTooLarge);
    }
    if base_z.checked_add(MAX_SPAN_CM).is_none() {
        return Err(RozhError::BaseZ);
    }

    let payload_len = usize::try_from(payload_length).map_err(|_| RozhError::Size)?;
    let limit = usize::try_from(MAX_PAYLOAD_BYTES).map_err(|_| RozhError::Size)?;
    let compressed = file.get(HEADER_LEN..).ok_or(RozhError::TooShort)?;
    let payload = ro_zlib::inflate_raw_with_limit(compressed, payload_len, limit)
        .map_err(RozhError::Inflate)?;
    let cell_count = usize::try_from(cells).map_err(|_| RozhError::Size)?;
    let (counts, deltas) = payload
        .split_at_checked(cell_count)
        .ok_or(RozhError::Counts)?;
    // `deltas` holds `layer_total` heights (the payload length was checked); `from_parts` checks that
    // the counts add up to them.
    let mut heights = Vec::new();
    heights
        .try_reserve_exact(deltas.len() / 2)
        .map_err(|_| RozhError::OutOfMemory)?;
    let mut value = 0_u16;
    for delta in deltas.as_chunks::<2>().0 {
        value = value.wrapping_add(u16::from_le_bytes(*delta));
        heights.push(value);
    }
    LayeredGrid::from_parts(spec, counts, base_z, heights)
}
