//! The `.ronm` reader (version 1, `docs/tools/ro-uexport.md` section 11b; the C# writer is
//! `NavMeshFile.Encode` of `tools/ro-uexport`). The file faces the reader as untrusted bytes
//! (R-PROTO-7): the checksum and the lengths are checked before anything is allocated, the mesh by
//! [`NavMesh::from_parts`]; any failure is a [`NavMeshError`], never a panic.

use glam::DVec2;

use super::{NavAgent, NavCell, NavLink, NavMesh, NavMeshError, NavParts};

/// The header's length; the payload follows it.
pub const HEADER_LEN: usize = 72;
/// The file's magic.
pub const MAGIC: [u8; 4] = *b"RONM";
/// The version this reader reads.
pub const VERSION: u16 = 1;
/// The header flags of version 1: bit 0, the payload is raw DEFLATE; no other bit.
pub const FLAG_DEFLATE: u16 = 1;
/// The first byte the checksum covers: everything after the checksum itself.
pub const CHECKED_FROM: usize = 12;
/// The reader's largest payload: 256 MiB. Ours, not the format's; the largest one of build
/// 2026-12-04 is estimated below 80 MB (`L_HagardCastleNew`: at most one polygon for each of its
/// 1,077,409 detail triangles).
pub const MAX_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;

/// Payload bytes of one cell: column, row, polygon count.
const CELL_BYTES: u64 = 12;
/// Payload bytes of one vertex: X, Y, Z.
const VERTEX_BYTES: u64 = 12;
/// Payload bytes of one polygon: corner count, area, link count.
const POLYGON_BYTES: u64 = 3;
/// Payload bytes of one corner.
const CORNER_BYTES: u64 = 4;
/// Payload bytes of one link: target, edge, the two ends.
const LINK_BYTES: u64 = 9;

/// The reversed polynomial of CRC-32 (ISO-HDLC, as in zlib and PNG).
const CRC_POLYNOMIAL: u32 = 0xEDB8_8320;

/// The CRC-32 of every byte value.
const CRC_TABLE: [u32; 256] = crc_table();

#[expect(
    clippy::cast_possible_truncation,
    reason = "a byte value; the compiler evaluates it"
)]
const fn crc_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut byte = 0_usize;
    while byte < 256 {
        let mut value = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                (value >> 1) ^ CRC_POLYNOMIAL
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[byte] = value;
        byte += 1;
    }
    table
}

/// The CRC-32 (ISO-HDLC) of `bytes`.
pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        let [low, ..] = crc.to_le_bytes();
        let entry = CRC_TABLE.get(usize::from(low ^ byte)).copied();
        (crc >> 8) ^ entry.unwrap_or_default()
    })
}

/// A little-endian field of the header at `at`.
fn field<const N: usize>(file: &[u8], at: usize) -> Result<[u8; N], NavMeshError> {
    file.get(at..)
        .and_then(|rest| rest.first_chunk::<N>())
        .copied()
        .ok_or(NavMeshError::TooShort)
}

fn u32_at(file: &[u8], at: usize) -> Result<u32, NavMeshError> {
    Ok(u32::from_le_bytes(field(file, at)?))
}

/// The payload, read from its front.
struct Payload<'file>(&'file [u8]);

impl<'file> Payload<'file> {
    /// The next `count` records of `N` bytes.
    fn records<const N: usize>(&mut self, count: u32) -> Result<&'file [[u8; N]], NavMeshError> {
        let length = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(N))
            .ok_or(NavMeshError::Length)?;
        let (own, rest) = self
            .0
            .split_at_checked(length)
            .ok_or(NavMeshError::Length)?;
        self.0 = rest;
        Ok(own.as_chunks::<N>().0)
    }

    /// The next `count` numbers.
    fn numbers(
        &mut self,
        count: u32,
    ) -> Result<impl Iterator<Item = u32> + use<'file>, NavMeshError> {
        let records = self.records::<4>(count)?;
        Ok(records.iter().map(|bytes| u32::from_le_bytes(*bytes)))
    }

    /// The next `count` bytes.
    fn bytes(&mut self, count: u32) -> Result<Vec<u8>, NavMeshError> {
        Ok(self.records::<1>(count)?.as_flattened().to_vec())
    }

    /// The next `count` ends of links.
    fn ends(&mut self, count: u32) -> Result<impl Iterator<Item = u16> + use<'file>, NavMeshError> {
        let records = self.records::<2>(count)?;
        Ok(records.iter().map(|bytes| u16::from_le_bytes(*bytes)))
    }
}

/// Reads a `.ronm` file into its mesh.
///
/// # Errors
/// The first check that fails: the length of the header, the magic, the version, the checksum, the
/// flags, the lengths, the payload's DEFLATE, then those of [`NavMesh::from_parts`].
pub fn decode(file: &[u8]) -> Result<NavMesh, NavMeshError> {
    if file.len() < HEADER_LEN {
        return Err(NavMeshError::TooShort);
    }
    if field::<4>(file, 0)? != MAGIC {
        return Err(NavMeshError::Magic);
    }
    let version = u16::from_le_bytes(field(file, 4)?);
    if version != VERSION {
        return Err(NavMeshError::Version(version));
    }
    let expected = u32_at(file, 8)?;
    let found = crc32(file.get(CHECKED_FROM..).unwrap_or_default());
    if found != expected {
        return Err(NavMeshError::Checksum { expected, found });
    }
    let flags = u16::from_le_bytes(field(file, 6)?);
    if flags != FLAG_DEFLATE {
        return Err(NavMeshError::Flags(flags));
    }
    let cell_size = f32::from_le_bytes(field(file, 12)?);
    let origin_x = f64::from_le_bytes(field(file, 16)?);
    let origin_y = f64::from_le_bytes(field(file, 24)?);
    let radius = f32::from_le_bytes(field(file, 32)?);
    let height = f32::from_le_bytes(field(file, 36)?);
    let climb = f32::from_le_bytes(field(file, 40)?);
    let cell_count = u32_at(file, 44)?;
    let vertex_count = u32_at(file, 48)?;
    let polygon_count = u32_at(file, 52)?;
    let corner_count = u32_at(file, 56)?;
    let link_count = u32_at(file, 60)?;
    let payload_length = u32_at(file, 64)?;
    let compressed_length = u32_at(file, 68)?;

    // Five counts of 32 bits times at most 12 stay far below 2^64.
    let named = u64::from(cell_count) * CELL_BYTES
        + u64::from(vertex_count) * VERTEX_BYTES
        + u64::from(polygon_count) * POLYGON_BYTES
        + u64::from(corner_count) * CORNER_BYTES
        + u64::from(link_count) * LINK_BYTES;
    let compressed = file.get(HEADER_LEN..).ok_or(NavMeshError::TooShort)?;
    if u64::from(payload_length) != named
        || usize::try_from(compressed_length) != Ok(compressed.len())
    {
        return Err(NavMeshError::Length);
    }
    if named > MAX_PAYLOAD_BYTES {
        return Err(NavMeshError::PayloadTooLarge);
    }
    let length = usize::try_from(named).map_err(|_| NavMeshError::PayloadTooLarge)?;
    // The bound was checked; the inflater refuses a length the compressed bytes cannot reach.
    let payload = ro_zlib::inflate_raw_with_limit(compressed, length, length)
        .map_err(NavMeshError::Inflate)?;

    let mut payload = Payload(&payload);
    let cells = payload
        .records::<12>(cell_count)?
        .iter()
        .map(|record| {
            let [gx, gy, polygons] = words(*record);
            NavCell {
                gx: gx.cast_signed(),
                gy: gy.cast_signed(),
                polygons,
            }
        })
        .collect();
    // A vertex is stored as the difference to the one before it (the first to 0, 0, 0).
    let mut last = [0_u32; 3];
    let vertices = payload
        .records::<12>(vertex_count)?
        .iter()
        .map(|record| {
            for (value, step) in last.iter_mut().zip(words(*record)) {
                *value = value.wrapping_add(step);
            }
            last.map(u32::cast_signed)
        })
        .collect();
    let corner_counts = payload.bytes(polygon_count)?;
    let areas = payload.bytes(polygon_count)?;
    let link_counts = payload.bytes(polygon_count)?;
    // A corner is stored as the difference to the one before it (the first to 0).
    let mut last = 0_u32;
    let corners = payload
        .numbers(corner_count)?
        .map(|step| {
            last = last.wrapping_add(step);
            last
        })
        .collect();
    // A target is stored as the difference to the polygon its link belongs to.
    let owners = (0_u32..)
        .zip(&link_counts)
        .flat_map(|(polygon, links)| std::iter::repeat_n(polygon, usize::from(*links)));
    let targets = payload.numbers(link_count)?;
    let edges = payload.bytes(link_count)?;
    let lows = payload.ends(link_count)?;
    let highs = payload.ends(link_count)?;
    // Fewer owners than links shorten the list, and `from_parts` refuses its count.
    let links = owners
        .zip(targets)
        .zip(edges)
        .zip(lows.zip(highs))
        .map(|(((owner, step), edge), (lo, hi))| NavLink {
            target: owner.wrapping_add(step),
            edge,
            lo,
            hi,
        })
        .collect::<Vec<_>>();
    if u32::try_from(links.len()) != Ok(link_count) {
        return Err(NavMeshError::Counts);
    }
    NavMesh::from_parts(NavParts {
        cell_size_cm: f64::from(cell_size),
        origin: DVec2::new(origin_x, origin_y),
        agent: NavAgent {
            radius_cm: f64::from(radius),
            height_cm: f64::from(height),
            climb_cm: f64::from(climb),
        },
        cells,
        vertices,
        corner_counts,
        areas,
        link_counts,
        corners,
        links,
    })
}

/// The three little-endian numbers of a record.
fn words(record: [u8; 12]) -> [u32; 3] {
    let [a, b, c, d, e, f, g, h, i, j, k, l] = record;
    [
        u32::from_le_bytes([a, b, c, d]),
        u32::from_le_bytes([e, f, g, h]),
        u32::from_le_bytes([i, j, k, l]),
    ]
}
