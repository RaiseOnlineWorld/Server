//! The `.rozh` reader, the grid and the ground rule on synthetic files (raw DEFLATE written as
//! stored blocks, RFC 1951 section 3.2.4), and the committed grids of build 2026-12-04.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use ro_util::ClientBuild;

use super::rozh::{HEADER_LEN, decode};
use super::*;

/// Raw DEFLATE of `payload` as stored blocks of at most 65,535 bytes, the last one final.
fn stored(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunks: Vec<&[u8]> = payload.chunks(usize::from(u16::MAX)).collect();
    if chunks.is_empty() {
        chunks.push(&[]);
    }
    let last = chunks.len() - 1;
    for (i, chunk) in chunks.iter().enumerate() {
        out.push(u8::from(i == last));
        let len = u16::try_from(chunk.len()).unwrap();
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out
}

/// The header fields of a synthetic file.
#[derive(Clone, Copy)]
struct Header {
    origin_x: f64,
    origin_y: f64,
    cell_size: f32,
    width: u32,
    height: u32,
    base_z: i32,
    layer_total: u32,
    payload_length: u32,
    compressed_length: u32,
}

fn write_header(h: Header) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN);
    out.extend_from_slice(b"ROZH");
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&h.origin_x.to_le_bytes());
    out.extend_from_slice(&h.origin_y.to_le_bytes());
    out.extend_from_slice(&h.cell_size.to_le_bytes());
    out.extend_from_slice(&h.width.to_le_bytes());
    out.extend_from_slice(&h.height.to_le_bytes());
    out.extend_from_slice(&h.base_z.to_le_bytes());
    out.extend_from_slice(&h.layer_total.to_le_bytes());
    out.extend_from_slice(&h.payload_length.to_le_bytes());
    out.extend_from_slice(&h.compressed_length.to_le_bytes());
    assert_eq!(out.len(), HEADER_LEN);
    out
}

/// A version 1 file of a `width` x `height` grid of 200 cm cells at `(origin_x, origin_y)` whose
/// cells hold `cells` (row-major, ascending whole-cm heights), encoded as the exporter does
/// (`ZoneHeightFile.Payload`: counts, then wrapping u16 deltas of the offsets from the lowest).
fn file_at(origin_x: f64, origin_y: f64, width: u32, height: u32, cells: &[Vec<i32>]) -> Vec<u8> {
    let (header, payload) = parts(origin_x, origin_y, width, height, cells);
    let compressed = stored(&payload);
    let mut out = write_header(Header {
        compressed_length: u32::try_from(compressed.len()).unwrap(),
        ..header
    });
    out.extend_from_slice(&compressed);
    out
}

/// The header (without `compressed_length`) and the payload of [`file_at`].
fn parts(
    origin_x: f64,
    origin_y: f64,
    width: u32,
    height: u32,
    cells: &[Vec<i32>],
) -> (Header, Vec<u8>) {
    assert_eq!(cells.len(), (width * height) as usize);
    let base_z = cells.iter().flatten().copied().min().unwrap_or(0);
    let mut payload: Vec<u8> = cells
        .iter()
        .map(|c| u8::try_from(c.len()).unwrap())
        .collect();
    let mut previous = 0_u16;
    let mut layers = 0_u32;
    for &h in cells.iter().flatten() {
        let value = u16::try_from(h - base_z).unwrap();
        payload.extend_from_slice(&value.wrapping_sub(previous).to_le_bytes());
        previous = value;
        layers += 1;
    }
    let header = Header {
        origin_x,
        origin_y,
        cell_size: 200.0,
        width,
        height,
        base_z,
        layer_total: layers,
        payload_length: u32::try_from(payload.len()).unwrap(),
        compressed_length: 0,
    };
    (header, payload)
}

/// A file of `cells` at the origin (-400, -200).
fn file(width: u32, height: u32, cells: &[Vec<i32>]) -> Vec<u8> {
    file_at(-400.0, -200.0, width, height, cells)
}

/// A file with `header` over the stored `payload` (the compressed length set from it).
fn with_header(header: Header, payload: &[u8]) -> Vec<u8> {
    let compressed = stored(payload);
    let mut out = write_header(Header {
        compressed_length: u32::try_from(compressed.len()).unwrap(),
        ..header
    });
    out.extend_from_slice(&compressed);
    out
}

/// The 3 x 2 grid of the tests: an empty cell, terrain, terrain and a bridge, three layers, a cell
/// below zero, and a cell spanning the largest offset.
fn sample_cells() -> Vec<Vec<i32>> {
    vec![
        vec![],
        vec![120],
        vec![100, 600],
        vec![-50, 10, 900],
        vec![-300],
        vec![-300, 65_235],
    ]
}

/// The centre of cell `(gx, gy)` of [`file`]'s grid.
fn centre(gx: u32, gy: u32) -> (f64, f64) {
    (
        -400.0 + 200.0 * f64::from(gx) + 100.0,
        -200.0 + 200.0 * f64::from(gy) + 100.0,
    )
}

fn heights(layers: Option<Layers<'_>>) -> Option<Vec<i32>> {
    layers.map(|l| l.iter().collect())
}

const BUILD: &str = "2026-12-04";

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

/// A one-cell grid holding `layers`.
fn one_cell(layers: &[i32]) -> LayeredGrid {
    let spec = GridSpec::new(0.0, 0.0, 200.0, 1, 1).unwrap();
    LayeredGrid::from_cells(spec, &[layers.to_vec()]).unwrap()
}

mod committed;
mod decode;
mod folder;
mod player;
mod rule;
