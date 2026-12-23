//! The navmesh on hand-made meshes: the checks of a mesh, the `.ronm` reader (raw DEFLATE written as
//! stored blocks), the queries and the folder load.

use std::path::Path;

use glam::{DVec2, DVec3};
use proptest::prelude::*;
use ro_util::ClientBuild;

use super::file::{CHECKED_FROM, HEADER_LEN, crc32, decode};
use super::sketch::{AGENT, Sketch, squares};
use super::*;

fn at(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The number of the polygon under a point.
fn under(mesh: &NavMesh, x: f64, y: f64, z: f64) -> Option<u32> {
    mesh.poly_at(at(x, y, z)).map(PolyRef::index)
}

/// Raw DEFLATE of `payload` as stored blocks of at most 65,535 bytes, the last one final (RFC 1951
/// section 3.2.4).
fn stored(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let blocks = payload.chunks(usize::from(u16::MAX));
    let last = blocks.len() - 1;
    for (i, block) in blocks.enumerate() {
        out.push(u8::from(i == last));
        let length = u16::try_from(block.len()).unwrap();
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(block);
    }
    out
}

/// The payload of `parts`, as the exporter writes it (`NavMeshFile.Payload`).
fn payload(parts: &NavParts) -> Vec<u8> {
    let mut out = Vec::new();
    for cell in &parts.cells {
        out.extend_from_slice(&cell.gx.to_le_bytes());
        out.extend_from_slice(&cell.gy.to_le_bytes());
        out.extend_from_slice(&cell.polygons.to_le_bytes());
    }
    let mut last = [0_i32; 3];
    for vertex in &parts.vertices {
        for (value, before) in vertex.iter().zip(last) {
            out.extend_from_slice(&value.wrapping_sub(before).to_le_bytes());
        }
        last = *vertex;
    }
    out.extend_from_slice(&parts.corner_counts);
    out.extend_from_slice(&parts.areas);
    out.extend_from_slice(&parts.link_counts);
    let mut last = 0_u32;
    for corner in &parts.corners {
        out.extend_from_slice(&corner.wrapping_sub(last).to_le_bytes());
        last = *corner;
    }
    let owners = (0_u32..)
        .zip(&parts.link_counts)
        .flat_map(|(owner, links)| std::iter::repeat_n(owner, usize::from(*links)));
    for (owner, link) in owners.zip(&parts.links) {
        out.extend_from_slice(&link.target.wrapping_sub(owner).to_le_bytes());
    }
    out.extend(parts.links.iter().map(|link| link.edge));
    out.extend(parts.links.iter().flat_map(|link| link.lo.to_le_bytes()));
    out.extend(parts.links.iter().flat_map(|link| link.hi.to_le_bytes()));
    out
}

/// A version 1 file of `parts`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the sketch's sizes are small whole numbers"
)]
fn file(parts: &NavParts) -> Vec<u8> {
    let payload = payload(parts);
    let compressed = stored(&payload);
    let length = |len: usize| u32::try_from(len).unwrap().to_le_bytes();
    let mut out = Vec::new();
    out.extend_from_slice(b"RONM");
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(parts.cell_size_cm as f32).to_le_bytes());
    out.extend_from_slice(&parts.origin.x.to_le_bytes());
    out.extend_from_slice(&parts.origin.y.to_le_bytes());
    for size in [
        parts.agent.radius_cm,
        parts.agent.height_cm,
        parts.agent.climb_cm,
    ] {
        out.extend_from_slice(&(size as f32).to_le_bytes());
    }
    out.extend_from_slice(&length(parts.cells.len()));
    out.extend_from_slice(&length(parts.vertices.len()));
    out.extend_from_slice(&length(parts.corner_counts.len()));
    out.extend_from_slice(&length(parts.corners.len()));
    out.extend_from_slice(&length(parts.links.len()));
    out.extend_from_slice(&length(payload.len()));
    out.extend_from_slice(&length(compressed.len()));
    assert_eq!(out.len(), HEADER_LEN);
    out.extend_from_slice(&compressed);
    seal(&mut out);
    out
}

/// Writes the checksum of the bytes as they are.
fn seal(file: &mut [u8]) {
    let sum = crc32(&file[CHECKED_FROM..]);
    file[8..12].copy_from_slice(&sum.to_le_bytes());
}

/// Two flat squares side by side in one cell, with one link each way: the mesh the exporter's tests
/// pin byte for byte (`NavExportTests.A_file_has_the_bytes_the_server_reads`).
fn pair() -> Sketch {
    Sketch::new(400)
        .rect(0, 0, 100, 100, 0)
        .rect(100, 0, 200, 100, 10)
}

mod folder;
mod mesh;
mod query;
mod read;
