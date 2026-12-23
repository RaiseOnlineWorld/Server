//! Links each configured container address to the client's loader function (K36: a new build is
//! located from the table text, not by guessing shapes). For a table with an `anchor` text the check
//! finds the text in the module image, the code that references it (RIP-relative displacement), the
//! function around that code, and accepts the address when that function, or a function it references
//! (followed through one `jmp` thunk), references the container address. Function bounds come from the
//! module's unwind table (PE exception directory). Limit: when one loader function loads several tables
//! (the generic loader for RATE_INFO_*, CLASS_REDUCE and RANK_REWARDS is one function), the check proves
//! that the address belongs to that loader, not to which of its tables.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::build::BuildSpec;
use crate::error::{Error, Result};
use crate::minidump::{Minidump, Module, at as add, element};

/// Outcome of one anchor check: the evidence, or why it failed.
pub type Verdict = std::result::Result<String, String>;

const JMP_REL32: u8 = 0xE9;
const JMP_REL8: u8 = 0xEB;
/// Largest function scanned; the client's loaders are below 8 KiB.
pub(crate) const MAX_FUNCTION: u64 = 256 * 1024;
const SCAN_CHUNK: u64 = 16 * 1024 * 1024;
pub(crate) const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

/// One executable section of the module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Section {
    pub(crate) start: u64,
    pub(crate) end: u64,
}

/// One section of the PE section table with its characteristics.
pub(crate) struct PeSection {
    pub(crate) name: String,
    pub(crate) range: Section,
    pub(crate) flags: u32,
}

/// Offset of the PE header and of the section table, read from the dumped image (checked arithmetic:
/// the values come from dump memory).
fn pe_header(dump: &Minidump, m: &Module) -> Result<u64> {
    let pe = add(m.base, u64::from(dump.u32(add(m.base, 0x3C)?)?))?;
    if dump.read(pe, 4)? != b"PE\0\0" {
        return Err(Error::invalid(pe, "no PE signature"));
    }
    Ok(pe)
}

/// The module's PE section table.
pub(crate) fn pe_sections(dump: &Minidump, m: &Module) -> Result<Vec<PeSection>> {
    let pe = pe_header(dump, m)?;
    let count = u64::from(dump.u16(add(pe, 6)?)?);
    let opt = u64::from(dump.u16(add(pe, 20)?)?);
    let table = add(add(pe, 24)?, opt)?;
    let mut out = Vec::new();
    for i in 0..count.min(96) {
        let s = element(table, i, 40)?;
        let raw = dump.read(s, 8)?;
        let name: String = raw
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| char::from(*b))
            .collect();
        let size = u64::from(dump.u32(add(s, 8)?)?);
        let start = add(m.base, u64::from(dump.u32(add(s, 12)?)?))?;
        let flags = dump.u32(add(s, 36)?)?;
        out.push(PeSection {
            name,
            range: Section {
                start,
                end: add(start, size)?,
            },
            flags,
        });
    }
    Ok(out)
}

/// Executable sections named `name` (PE section table read from the dumped image).
pub(crate) fn code_sections(dump: &Minidump, m: &Module, name: &str) -> Result<Vec<Section>> {
    let out: Vec<Section> = pe_sections(dump, m)?
        .into_iter()
        .filter(|s| s.name == name && s.flags & IMAGE_SCN_MEM_EXECUTE != 0)
        .map(|s| s.range)
        .collect();
    if out.is_empty() {
        return Err(Error::NotFound(format!(
            "executable section {name} in {}",
            m.name
        )));
    }
    Ok(out)
}

/// Captured pieces of `[start, end)`.
pub(crate) fn captured(dump: &Minidump, start: u64, end: u64) -> Vec<(u64, u64)> {
    dump.ranges()
        .filter_map(|(a, n)| {
            let (s, e) = (a.max(start), (a + n).min(end));
            (s < e).then_some((s, e))
        })
        .collect()
}

/// Encodings searched for an anchor: UTF-16LE and ASCII, each with its terminator.
fn encodings(text: &str) -> Vec<Vec<u8>> {
    let mut wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    wide.extend_from_slice(&[0, 0]);
    let mut narrow = text.as_bytes().to_vec();
    narrow.push(0);
    vec![wide, narrow]
}

/// Addresses in the module image where one of `texts` starts (preceded by a NUL byte).
pub(crate) fn find_texts(
    dump: &Minidump,
    m: &Module,
    texts: &BTreeSet<&str>,
) -> Result<BTreeMap<String, Vec<u64>>> {
    let mut needles: HashMap<[u8; 4], Vec<(String, Vec<u8>)>> = HashMap::new();
    for t in texts {
        for enc in encodings(t) {
            if let Some(k) = enc.get(..4).and_then(|s| <[u8; 4]>::try_from(s).ok()) {
                needles.entry(k).or_default().push(((*t).to_owned(), enc));
            }
        }
    }
    let mut first_bytes = [false; 256];
    for k in needles.keys() {
        first_bytes[usize::from(k[0])] = true;
    }
    let mut found: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for (s, e) in captured(dump, m.base, m.base.saturating_add(u64::from(m.size))) {
        let mut at = s;
        while at < e {
            let n = SCAN_CHUNK.min(e - at);
            let overlap = 512u64.min(e - at - n);
            let buf = dump.read(at, n + overlap)?;
            for i in 1..usize::try_from(n).unwrap_or(0) {
                if !first_bytes[usize::from(buf.get(i).copied().unwrap_or(0))] {
                    continue;
                }
                let Some(key) = buf.get(i..i + 4).and_then(|k| <[u8; 4]>::try_from(k).ok()) else {
                    break;
                };
                let Some(list) = needles.get(&key) else {
                    continue;
                };
                if buf.get(i - 1) != Some(&0) {
                    continue;
                }
                for (t, enc) in list {
                    if buf.get(i..i + enc.len()) == Some(enc.as_slice()) {
                        found.entry(t.clone()).or_default().push(at + i as u64);
                    }
                }
            }
            at += n;
        }
    }
    Ok(found)
}

/// Code positions whose RIP-relative displacement points at one of `targets`.
pub(crate) fn refs_to(
    dump: &Minidump,
    code: &[Section],
    targets: &BTreeSet<u64>,
) -> Result<BTreeMap<u64, Vec<u64>>> {
    let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let (Some(&lo), Some(&hi)) = (targets.first(), targets.last()) else {
        return Ok(out);
    };
    for sec in code {
        for (s, e) in captured(dump, sec.start, sec.end) {
            let mut at = s;
            while at < e {
                let n = SCAN_CHUNK.min(e - at);
                let buf = dump.read(at, n)?;
                for (i, w) in buf.windows(4).enumerate() {
                    let disp = i64::from(i32::from_le_bytes([w[0], w[1], w[2], w[3]]));
                    let next = at + i as u64 + 4;
                    let target = next.wrapping_add_signed(disp);
                    if (lo..=hi).contains(&target) && targets.contains(&target) {
                        out.entry(target).or_default().push(at + i as u64);
                    }
                }
                at += n;
            }
        }
    }
    Ok(out)
}

/// The module's function table (PE exception directory, `RUNTIME_FUNCTION` entries sorted by start).
pub(crate) struct Functions {
    base: u64,
    entries: Vec<(u32, u32)>,
}

impl Functions {
    pub(crate) fn load(dump: &Minidump, m: &Module) -> Result<Self> {
        let pe = pe_header(dump, m)?;
        let magic = dump.u16(add(pe, 24)?)?;
        // Data directories start at optional header + 112 (PE32+) or + 96 (PE32); entry 3 is the exception table.
        let dirs = add(pe, 24 + if magic == 0x20B { 112 } else { 96 })?;
        let rva = u64::from(dump.u32(add(dirs, 3 * 8)?)?);
        let size = u64::from(dump.u32(add(dirs, 3 * 8 + 4)?)?);
        if rva == 0 || !(12..=64 * 1024 * 1024).contains(&size) {
            return Err(Error::invalid(dirs, "no usable exception directory"));
        }
        let raw = dump.read(add(m.base, rva)?, size - size % 12)?;
        let mut entries: Vec<(u32, u32)> = raw
            .as_chunks::<12>()
            .0
            .iter()
            .map(|c| {
                (
                    u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                    u32::from_le_bytes([c[4], c[5], c[6], c[7]]),
                )
            })
            .filter(|(b, e)| *b != 0 && e > b)
            .collect();
        entries.sort_unstable();
        Ok(Self {
            base: m.base,
            entries,
        })
    }

    /// Bounds `[start, end)` of the function containing `a`.
    pub(crate) fn at(&self, a: u64) -> Option<(u64, u64)> {
        let rva = u32::try_from(a.checked_sub(self.base)?).ok()?;
        let i = self
            .entries
            .partition_point(|(b, _)| *b <= rva)
            .checked_sub(1)?;
        let (b, e) = *self.entries.get(i)?;
        let start = self.base.checked_add(u64::from(b))?;
        let end = self.base.checked_add(u64::from(e))?;
        (rva < e).then_some((start, end))
    }

    fn is_start(&self, a: u64) -> bool {
        self.at(a).is_some_and(|(s, _)| s == a)
    }
}

/// Function starts referenced (rel32/disp32, or a short jump) from `[s, e)`, following a leading
/// `jmp rel32` of the referenced function once.
pub(crate) fn referenced_functions(
    dump: &Minidump,
    f: &Functions,
    s: u64,
    e: u64,
) -> Result<BTreeSet<u64>> {
    let bytes = dump.read(s, (e - s).min(MAX_FUNCTION))?;
    let mut out = BTreeSet::new();
    // Thunks (`jmp rel32`) have no unwind entry, so a target counts if it is a function start or a
    // thunk that jumps to one.
    let consider = |t: u64, out: &mut BTreeSet<u64>| -> Result<()> {
        if (s..e).contains(&t) || f.at(t).is_some_and(|(fs, _)| fs != t) || !dump.is_captured(t, 5)
        {
            return Ok(());
        }
        let start = f.is_start(t);
        if dump.u8(t)? == JMP_REL32 {
            let tt = add(t, 5)?.wrapping_add_signed(i64::from(dump.i32(add(t, 1)?)?));
            if f.is_start(tt) {
                out.insert(tt);
            }
        }
        if start {
            out.insert(t);
        }
        Ok(())
    };
    for (i, w) in bytes.windows(4).enumerate() {
        let next = s + i as u64 + 4;
        consider(
            next.wrapping_add_signed(i64::from(i32::from_le_bytes([w[0], w[1], w[2], w[3]]))),
            &mut out,
        )?;
    }
    for (i, w) in bytes.windows(2).enumerate() {
        if w[0] == JMP_REL8 {
            let next = s + i as u64 + 2;
            consider(
                next.wrapping_add_signed(i64::from(i8::from_le_bytes([w[1]]))),
                &mut out,
            )?;
        }
    }
    Ok(out)
}

fn references(dump: &Minidump, s: u64, e: u64, target: u64) -> Result<bool> {
    let bytes = dump.read(s, e - s)?;
    Ok(bytes.windows(4).enumerate().any(|(i, w)| {
        let next = s + i as u64 + 4;
        next.wrapping_add_signed(i64::from(i32::from_le_bytes([w[0], w[1], w[2], w[3]]))) == target
    }))
}

/// Verifies every table with an anchor. Returns `(table, Ok(evidence) | Err(reason))`.
pub fn verify_anchors(dump: &Minidump, spec: &BuildSpec) -> Result<Vec<(String, Verdict)>> {
    let m = dump
        .module(&spec.module.name)
        .ok_or_else(|| Error::Build(format!("module {} not in the dump", spec.module.name)))?;
    let code = code_sections(dump, m, &spec.module.code_section)?;
    let texts: BTreeSet<&str> = spec
        .tables
        .iter()
        .filter_map(|t| t.anchor.as_deref())
        .collect();
    let text_at = find_texts(dump, m, &texts)?;
    let targets: BTreeSet<u64> = text_at.values().flatten().copied().collect();
    let refs = refs_to(dump, &code, &targets)?;
    let functions = Functions::load(dump, m)?;
    let mut out = Vec::new();
    for t in &spec.tables {
        let Some(anchor) = t.anchor.as_deref() else {
            continue;
        };
        let wanted: Vec<u64> = match t.anchor_target {
            Some(a) => vec![a],
            None => t.addresses.iter().chain(t.arrays.iter()).copied().collect(),
        };
        let r = check_one(
            dump,
            &functions,
            anchor,
            text_at.get(anchor),
            &refs,
            &wanted,
        )?;
        out.push((t.name.clone(), r));
    }
    Ok(out)
}

fn check_one(
    dump: &Minidump,
    functions: &Functions,
    anchor: &str,
    at: Option<&Vec<u64>>,
    refs: &BTreeMap<u64, Vec<u64>>,
    wanted: &[u64],
) -> Result<Verdict> {
    let Some(at) = at else {
        return Ok(Err(format!(
            "anchor text {anchor:?} not found in the module"
        )));
    };
    let mut loaders = BTreeSet::new();
    for a in at {
        // A reference outside every unwind entry is a leaf thunk or data; it cannot be a loader.
        for r in refs.get(a).into_iter().flatten() {
            if let Some(f) = functions.at(*r) {
                loaders.insert(f);
            }
        }
    }
    if loaders.is_empty() {
        return Ok(Err(format!(
            "no code references the anchor text at {}",
            list(at)
        )));
    }
    let mut evidence = Vec::new();
    for &w in wanted {
        let mut found = None;
        'search: for &(s, e) in &loaders {
            if references(dump, s, e, w)? {
                found = Some(format!("loader {s:#X} references {w:#X}"));
                break;
            }
            for f in referenced_functions(dump, functions, s, e)? {
                let Some((fs, fe)) = functions.at(f) else {
                    continue;
                };
                if references(dump, fs, fe, w)? {
                    found = Some(format!("loader {s:#X} -> {fs:#X} references {w:#X}"));
                    break 'search;
                }
            }
        }
        match found {
            Some(f) => evidence.push(f),
            None => {
                let starts: Vec<u64> = loaders.iter().map(|l| l.0).collect();
                return Ok(Err(format!(
                    "{w:#X} is not referenced by the loader(s) {} of {anchor:?} or the functions they reference",
                    list(&starts)
                )));
            }
        }
    }
    Ok(Ok(evidence.join("; ")))
}

fn list(v: &[u64]) -> String {
    v.iter()
        .map(|a| format!("{a:#X}"))
        .collect::<Vec<_>>()
        .join(", ")
}
