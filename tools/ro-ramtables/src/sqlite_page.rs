//! Parsing single SQLite b-tree pages (file format 3): table leaf pages with their records and table
//! interior pages with their child page numbers. Pages come from dump memory and are untrusted: every
//! offset is bounds checked and a malformed page or cell is an error, never a panic.

use crate::value::Value;

/// Page type byte of a table interior page.
pub const TABLE_INTERIOR: u8 = 5;
/// Page type byte of a table leaf page.
pub const TABLE_LEAF: u8 = 13;

/// Why a page or one of its cells could not be parsed. Offsets are byte offsets in the page.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    /// A field lies outside the page.
    #[error("offset {0} is outside the page")]
    Outside(usize),
    /// A varint runs off the page.
    #[error("varint at {0} runs off the page")]
    Varint(usize),
    /// Serial types 10 and 11 are reserved.
    #[error("reserved serial type {0}")]
    ReservedSerial(u64),
    /// A REAL value is NaN or infinite.
    #[error("non-finite real at {0}")]
    NonFinite(usize),
    /// A TEXT value is not UTF-8.
    #[error("text at {0} is not UTF-8")]
    NotUtf8(usize),
    /// The page is not a table b-tree page.
    #[error("page type {0} is not a table page")]
    NotTablePage(u8),
    /// The cell count does not fit the page.
    #[error("{0} cells do not fit the page")]
    CellsDoNotFit(usize),
    /// A cell pointer points into the header or past the page.
    #[error("cell pointer {0} is outside the content area")]
    BadCellPointer(usize),
    /// A cell's record is inconsistent (lengths, header, trailing bytes).
    #[error("cell at {0} is malformed")]
    BadCell(usize),
}

/// One stored value of a record.
#[derive(Debug, Clone, PartialEq)]
pub enum Stored {
    /// NULL.
    Null,
    /// Integer.
    Int(i64),
    /// IEEE double.
    Real(f64),
    /// UTF-8 text.
    Text(String),
    /// BLOB (kept as bytes).
    Blob(Vec<u8>),
}

impl Stored {
    /// The value in the extraction's value model (BLOBs are not representable and give `None`).
    pub fn to_value(&self) -> Option<Value> {
        Some(match self {
            Stored::Null => Value::Null,
            Stored::Int(i) => Value::Int(*i),
            Stored::Real(f) => Value::F64(*f),
            Stored::Text(s) => Value::Str(s.clone()),
            Stored::Blob(_) => return None,
        })
    }
}

/// One parsed page.
#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    /// Leaf: `(rowid, values)` per cell; cells whose payload spills to overflow pages are counted only.
    Leaf {
        /// Complete records.
        records: Vec<(i64, Vec<Stored>)>,
        /// Cells with overflow pages (values incomplete, not returned).
        overflow_cells: usize,
    },
    /// Interior: child page numbers (left children, then the right-most pointer).
    Interior {
        /// Child page numbers.
        children: Vec<u32>,
    },
}

/// A cell of a table leaf page, whose payload may continue on overflow pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// The rowid.
    pub rowid: u64,
    /// Length of the whole payload.
    pub payload: usize,
    /// The part of the payload on the page.
    pub local: Vec<u8>,
    /// The first overflow page, when the payload goes on.
    pub overflow: Option<u32>,
}

/// A record of which the end may be missing.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordPrefix {
    /// The values that are there whole.
    pub values: Vec<Stored>,
    /// The first value that is not: its full length in bytes and the bytes that are there.
    pub cut: Option<(usize, Vec<u8>)>,
}

fn be16(p: &[u8], at: usize) -> Result<usize, PageError> {
    p.get(at..at + 2)
        .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
        .ok_or(PageError::Outside(at))
}

fn be32(p: &[u8], at: usize) -> Result<u32, PageError> {
    p.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(PageError::Outside(at))
}

/// Reads a SQLite varint at `at`; returns the value and the next offset.
pub fn varint(p: &[u8], at: usize) -> Result<(u64, usize), PageError> {
    let mut v: u64 = 0;
    for k in 0..9 {
        let b = *p.get(at + k).ok_or(PageError::Varint(at))?;
        if k == 8 {
            return Ok(((v << 8) | u64::from(b), at + 9));
        }
        v = (v << 7) | u64::from(b & 0x7F);
        if b < 0x80 {
            return Ok((v, at + k + 1));
        }
    }
    Err(PageError::Varint(at))
}

fn serial_len(t: u64, at: usize) -> Result<usize, PageError> {
    Ok(match t {
        0 | 8 | 9 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 6,
        6 | 7 => 8,
        10 | 11 => return Err(PageError::ReservedSerial(t)),
        t => usize::try_from((t - 12) / 2).map_err(|_| PageError::Outside(at))?,
    })
}

fn decode_value(p: &[u8], at: usize, t: u64) -> Result<Stored, PageError> {
    let n = serial_len(t, at)?;
    let b = p.get(at..at + n).ok_or(PageError::Outside(at))?;
    Ok(match t {
        0 => Stored::Null,
        8 => Stored::Int(0),
        9 => Stored::Int(1),
        1..=6 => {
            // Big-endian two's complement of 1..8 bytes.
            let neg = b.first().is_some_and(|x| x & 0x80 != 0);
            let mut v: i64 = if neg { -1 } else { 0 };
            for x in b {
                v = (v << 8) | i64::from(*x);
            }
            Stored::Int(v)
        }
        7 => {
            let a: [u8; 8] = b.try_into().map_err(|_| PageError::Outside(at))?;
            let f = f64::from_be_bytes(a);
            if !f.is_finite() {
                return Err(PageError::NonFinite(at));
            }
            Stored::Real(f)
        }
        t if t % 2 == 1 => {
            Stored::Text(String::from_utf8(b.to_vec()).map_err(|_| PageError::NotUtf8(at))?)
        }
        _ => Stored::Blob(b.to_vec()),
    })
}

/// Bytes of a table-leaf payload stored on the page itself (SQLite's local payload rule).
fn local_payload(payload: usize, usable: usize) -> Option<usize> {
    let max_local = usable.checked_sub(35)?;
    if payload <= max_local {
        return Some(payload);
    }
    let min_local = ((usable.checked_sub(12)?) * 32 / 255).checked_sub(23)?;
    let k = min_local + (payload - min_local) % (usable.checked_sub(4)?);
    Some(if k <= max_local { k } else { min_local })
}

/// The children of a table interior page; an error for any other page.
pub fn parse_children(p: &[u8], header_at: usize) -> Result<Page, PageError> {
    match *p.get(header_at).ok_or(PageError::Outside(header_at))? {
        TABLE_INTERIOR => parse(p, header_at),
        kind => Err(PageError::NotTablePage(kind)),
    }
}

/// The cells of a table leaf page with the part of their payload that is on the page. Unlike [`parse`]
/// it does not leave out the cells that continue on overflow pages.
pub fn leaf_cells(p: &[u8], header_at: usize) -> Result<Vec<Cell>, PageError> {
    let kind = *p.get(header_at).ok_or(PageError::Outside(header_at))?;
    if kind != TABLE_LEAF {
        return Err(PageError::NotTablePage(kind));
    }
    let count = be16(p, header_at + 3)?;
    let ptrs = header_at + 8;
    let content = ptrs + 2 * count;
    if count == 0 || content > p.len() {
        return Err(PageError::CellsDoNotFit(count));
    }
    let mut cells = Vec::with_capacity(count);
    for i in 0..count {
        let at = be16(p, ptrs + 2 * i)?;
        if at < content || at >= p.len() {
            return Err(PageError::BadCellPointer(at));
        }
        let (payload, start) = varint(p, at)?;
        let (rowid, start) = varint(p, start)?;
        let payload = usize::try_from(payload).map_err(|_| PageError::BadCell(at))?;
        let length = local_payload(payload, p.len()).ok_or(PageError::BadCell(at))?;
        let end = start.checked_add(length).ok_or(PageError::BadCell(at))?;
        let local = p.get(start..end).ok_or(PageError::BadCell(at))?.to_vec();
        let overflow = if length < payload {
            Some(be32(p, end)?)
        } else {
            None
        };
        cells.push(Cell {
            rowid,
            payload,
            local,
            overflow,
        });
    }
    Ok(cells)
}

/// The values of a record whose end may be missing. The record header must be there.
pub fn record_prefix(p: &[u8]) -> Result<RecordPrefix, PageError> {
    let (length, mut at) = varint(p, 0)?;
    let body = usize::try_from(length)
        .ok()
        .filter(|body| *body <= p.len())
        .ok_or(PageError::BadCell(0))?;
    let mut types = Vec::new();
    while at < body {
        let (serial, next) = varint(p, at)?;
        types.push(serial);
        at = next;
    }
    let mut out = RecordPrefix {
        values: Vec::with_capacity(types.len()),
        cut: None,
    };
    let mut start = body;
    for serial in types {
        let length = serial_len(serial, start)?;
        let end = start.checked_add(length).ok_or(PageError::BadCell(start))?;
        if end > p.len() {
            out.cut = Some((length, p.get(start..).unwrap_or_default().to_vec()));
            break;
        }
        out.values.push(decode_value(p, start, serial)?);
        start = end;
    }
    Ok(out)
}

/// Parses a table page. `header_at` is 100 for page 1 and 0 otherwise.
pub fn parse(p: &[u8], header_at: usize) -> Result<Page, PageError> {
    let kind = *p.get(header_at).ok_or(PageError::Outside(header_at))?;
    let cells = be16(p, header_at + 3)?;
    let content = be16(p, header_at + 5)?;
    let header_len = match kind {
        TABLE_LEAF => 8,
        TABLE_INTERIOR => 12,
        k => return Err(PageError::NotTablePage(k)),
    };
    let ptrs = header_at + header_len;
    if cells == 0 || ptrs + 2 * cells > p.len() || (content != 0 && content < ptrs + 2 * cells) {
        return Err(PageError::CellsDoNotFit(cells));
    }
    if kind == TABLE_INTERIOR {
        let mut children = Vec::with_capacity(cells + 1);
        for i in 0..cells {
            let at = be16(p, ptrs + 2 * i)?;
            if at < ptrs + 2 * cells {
                return Err(PageError::BadCellPointer(at));
            }
            children.push(be32(p, at)?);
            varint(p, at + 4)?;
        }
        children.push(be32(p, header_at + 8)?);
        return Ok(Page::Interior { children });
    }
    let mut records = Vec::with_capacity(cells);
    let mut overflow_cells = 0;
    for i in 0..cells {
        let at = be16(p, ptrs + 2 * i)?;
        if at < ptrs + 2 * cells || at >= p.len() {
            return Err(PageError::BadCellPointer(at));
        }
        let (payload, a) = varint(p, at)?;
        let (rowid, a) = varint(p, a)?;
        let payload = usize::try_from(payload).map_err(|_| PageError::BadCell(at))?;
        let local = local_payload(payload, p.len()).ok_or(PageError::BadCell(at))?;
        if local < payload {
            overflow_cells += 1;
            continue;
        }
        let end = a
            .checked_add(payload)
            .filter(|e| *e <= p.len())
            .ok_or(PageError::BadCell(at))?;
        let body = p.get(..end).ok_or(PageError::BadCell(at))?;
        let (hlen, mut h) = varint(body, a)?;
        let hend = a
            .checked_add(usize::try_from(hlen).map_err(|_| PageError::BadCell(at))?)
            .filter(|e| *e <= end)
            .ok_or(PageError::BadCell(at))?;
        let mut types = Vec::new();
        while h < hend {
            let (t, n) = varint(body, h)?;
            types.push(t);
            h = n;
        }
        let mut v_at = hend;
        let mut values = Vec::with_capacity(types.len());
        for t in types {
            values.push(decode_value(body, v_at, t)?);
            v_at = v_at
                .checked_add(serial_len(t, v_at)?)
                .ok_or(PageError::BadCell(at))?;
        }
        if v_at != end {
            return Err(PageError::BadCell(at));
        }
        records.push((i64::from_le_bytes(rowid.to_le_bytes()), values));
    }
    Ok(Page::Leaf {
        records,
        overflow_cells,
    })
}
