//! For a new client build: the candidate container globals of each anchored table, i.e. the writable
//! data addresses its loader (and the functions the loader references) refers to, with a hint about the
//! header shape found there.

use std::collections::{BTreeMap, BTreeSet};

use crate::anchor::{
    Functions, IMAGE_SCN_MEM_EXECUTE, MAX_FUNCTION, Section, code_sections, find_texts,
    pe_sections, referenced_functions, refs_to,
};
use crate::build::BuildSpec;
use crate::error::{Error, Result};
use crate::minidump::{Minidump, Module};

/// Outcome of locating one table: the candidates, or why none could be listed.
pub type Located = std::result::Result<Vec<Candidate>, String>;

/// Writable data sections of the module (where container globals live).
fn data_sections(dump: &Minidump, m: &Module) -> Result<Vec<Section>> {
    const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;
    Ok(pe_sections(dump, m)?
        .into_iter()
        .filter(|s| s.flags & IMAGE_SCN_MEM_WRITE != 0 && s.flags & IMAGE_SCN_MEM_EXECUTE == 0)
        .map(|s| s.range)
        .collect())
}

/// One candidate container global found from a table's anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Address in a writable data section.
    pub address: u64,
    /// Function that references it (the loader or a function the loader references).
    pub function: u64,
    /// Header shape: `set` (TSet header is consistent), `array` (TArray header is consistent) or `other`.
    pub shape: &'static str,
}

fn shape_of(dump: &Minidump, a: u64) -> &'static str {
    let Ok(h) = dump.read(a, 56) else {
        return "other";
    };
    let i = |o: usize| {
        h.get(o..o + 4)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .map_or(-1, i32::from_le_bytes)
    };
    let (num, max, bits, max_bits, free) = (i(8), i(12), i(40), i(44), i(52));
    if num >= 0
        && num <= max
        && bits == num
        && max_bits >= bits
        && max_bits > 0
        && (0..=num).contains(&free)
    {
        "set"
    } else if num >= 0 && num <= max && max > 0 {
        "array"
    } else {
        "other"
    }
}

/// For a new build: the data addresses referenced by each anchored table's loader and by the functions
/// it references (one level, through thunks), with a header-shape hint. The configured address of the
/// table, if any, is expected among them.
pub fn locate(dump: &Minidump, spec: &BuildSpec) -> Result<Vec<(String, Located)>> {
    let m = dump
        .module(&spec.module.name)
        .ok_or_else(|| Error::Build(format!("module {} not in the dump", spec.module.name)))?;
    let code = code_sections(dump, m, &spec.module.code_section)?;
    let data = data_sections(dump, m)?;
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
    let mut done = BTreeSet::new();
    for t in &spec.tables {
        let Some(anchor) = t.anchor.as_deref() else {
            continue;
        };
        if !done.insert(anchor) {
            continue;
        }
        let Some(at) = text_at.get(anchor) else {
            out.push((
                t.name.clone(),
                Err(format!("anchor text {anchor:?} not found")),
            ));
            continue;
        };
        let mut found = BTreeMap::new();
        for a in at {
            for r in refs.get(a).into_iter().flatten() {
                let Some((s, e)) = functions.at(*r) else {
                    continue;
                };
                let mut fs = vec![(s, e)];
                fs.extend(
                    referenced_functions(dump, &functions, s, e)?
                        .into_iter()
                        .filter_map(|f| functions.at(f)),
                );
                for (fs_, fe) in fs {
                    let bytes = dump.read(fs_, (fe - fs_).min(MAX_FUNCTION))?;
                    for (i, w) in bytes.windows(4).enumerate() {
                        let next = fs_ + i as u64 + 4;
                        let target = next.wrapping_add_signed(i64::from(i32::from_le_bytes([
                            w[0], w[1], w[2], w[3],
                        ])));
                        if target % 8 == 0
                            && data.iter().any(|d| d.start <= target && target < d.end)
                        {
                            found.entry(target).or_insert(fs_);
                        }
                    }
                }
            }
        }
        let list = found
            .into_iter()
            .map(|(address, function)| Candidate {
                address,
                function,
                shape: shape_of(dump, address),
            })
            .collect();
        out.push((t.name.clone(), Ok(list)));
    }
    Ok(out)
}
