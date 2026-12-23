//! A read-only Windows minidump reader. The file is never loaded whole and never memory mapped (no
//! `unsafe`): reads seek into the file and go through a small block cache. Every header value is
//! bounds checked against the file size; a read outside the captured memory is an error that names the
//! address.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const SIGNATURE: u32 = 0x504D_444D; // "MDMP"
const STREAM_MODULE_LIST: u32 = 4;
const STREAM_MEMORY_LIST: u32 = 5;
const STREAM_MEMORY64_LIST: u32 = 9;
const MODULE_ENTRY_SIZE: u64 = 108;
/// Caps on header-declared counts; a real dump of this client has a few hundred modules and ~20k ranges.
const MAX_STREAMS: u32 = 4096;
const MAX_MODULES: u32 = 65_536;
const MAX_RANGES: u64 = 4_000_000;
const MAX_NAME_BYTES: u32 = 64 * 1024;
/// Largest single read. Table containers are far smaller; the cap stops a corrupt count from
/// allocating gigabytes.
pub const MAX_READ: u64 = 256 * 1024 * 1024;
const BLOCK: u64 = 64 * 1024;
const CACHE_BLOCKS: usize = 2048;

/// `base + off` for an address derived from dump data. An overflow means the pointer is bogus: it is an
/// error naming `base`, never a panic.
pub fn at(base: u64, off: u64) -> Result<u64> {
    base.checked_add(off).ok_or(Error::NotCaptured {
        addr: base,
        len: off,
    })
}

/// Address of element `index` of an array of `stride`-byte elements at `base` (checked).
pub fn element(base: u64, index: u64, stride: u64) -> Result<u64> {
    index
        .checked_mul(stride)
        .and_then(|o| base.checked_add(o))
        .ok_or(Error::NotCaptured {
            addr: base,
            len: index.saturating_mul(stride),
        })
}

/// Byte length of `n` elements of `size` bytes starting at `base` (checked).
pub fn span(base: u64, n: u64, size: u64) -> Result<u64> {
    n.checked_mul(size).ok_or(Error::NotCaptured {
        addr: base,
        len: u64::MAX,
    })
}

/// One loaded module as listed in the dump.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// File name without directory.
    pub name: String,
    /// Base address of the image.
    pub base: u64,
    /// SizeOfImage.
    pub size: u32,
    /// PE TimeDateStamp.
    pub time_date_stamp: u32,
    /// PE CheckSum.
    pub checksum: u32,
}

#[derive(Debug, Clone, Copy)]
struct Range {
    start: u64,
    size: u64,
    file_offset: u64,
}

struct Inner {
    file: File,
    cache: HashMap<u64, Vec<u8>>,
}

/// An open minidump.
pub struct Minidump {
    path: PathBuf,
    file_len: u64,
    ranges: Vec<Range>,
    modules: Vec<Module>,
    inner: RefCell<Inner>,
}

impl std::fmt::Debug for Minidump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Minidump")
            .field("path", &self.path)
            .field("ranges", &self.ranges.len())
            .finish()
    }
}

fn le_u32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(s.try_into().ok()?))
}

fn le_u64(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(s.try_into().ok()?))
}

fn bad(what: &str) -> Error {
    Error::Minidump(what.to_owned())
}

impl Minidump {
    /// Opens a minidump and reads its directory, module list and memory list.
    pub fn open(path: &Path) -> Result<Self> {
        let io = |source| Error::Io {
            path: path.to_owned(),
            source,
        };
        let file = File::open(path).map_err(io)?;
        let file_len = file.metadata().map_err(io)?.len();
        let mut dump = Self {
            path: path.to_owned(),
            file_len,
            ranges: Vec::new(),
            modules: Vec::new(),
            inner: RefCell::new(Inner {
                file,
                cache: HashMap::new(),
            }),
        };
        let header = dump.file_bytes(0, 32)?;
        if le_u32(&header, 0) != Some(SIGNATURE) {
            return Err(bad("not a minidump (signature)"));
        }
        let count = le_u32(&header, 8).ok_or_else(|| bad("header"))?;
        let dir_rva = le_u32(&header, 12).ok_or_else(|| bad("header"))?;
        if count > MAX_STREAMS {
            return Err(bad("too many streams"));
        }
        let dir = dump.file_bytes(u64::from(dir_rva), u64::from(count) * 12)?;
        for i in 0..count as usize {
            let at = i * 12;
            let (Some(kind), Some(size), Some(rva)) =
                (le_u32(&dir, at), le_u32(&dir, at + 4), le_u32(&dir, at + 8))
            else {
                return Err(bad("stream directory"));
            };
            match kind {
                STREAM_MODULE_LIST if dump.modules.is_empty() => {
                    dump.read_modules(u64::from(rva), u64::from(size))?
                }
                STREAM_MEMORY64_LIST => dump.read_memory64(u64::from(rva))?,
                STREAM_MEMORY_LIST => dump.read_memory32(u64::from(rva))?,
                _ => {}
            }
        }
        dump.ranges.sort_by_key(|r| r.start);
        for pair in dump.ranges.windows(2) {
            if let [a, b] = pair
                && a.start.checked_add(a.size).is_none_or(|end| end > b.start)
            {
                return Err(bad("overlapping memory ranges"));
            }
        }
        Ok(dump)
    }

    /// The modules listed in the dump.
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// The module with this file name (case-insensitive).
    pub fn module(&self, name: &str) -> Option<&Module> {
        self.modules
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// The captured ranges as `(start, size)`, sorted by address.
    pub fn ranges(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.ranges.iter().map(|r| (r.start, r.size))
    }

    fn read_modules(&mut self, rva: u64, size: u64) -> Result<()> {
        let head = self.file_bytes(rva, 4)?;
        let n = le_u32(&head, 0).ok_or_else(|| bad("module list"))?;
        if n > MAX_MODULES || u64::from(n) * MODULE_ENTRY_SIZE + 4 > size {
            return Err(bad("module list count"));
        }
        let body = self.file_bytes(rva + 4, u64::from(n) * MODULE_ENTRY_SIZE)?;
        let entry = usize::try_from(MODULE_ENTRY_SIZE).map_err(|_| bad("entry size"))?;
        for i in 0..usize::try_from(n).map_err(|_| bad("module count"))? {
            let at = i * entry;
            let field = |off: usize| le_u32(&body, at + off).ok_or_else(|| bad("module entry"));
            let base = le_u64(&body, at).ok_or_else(|| bad("module entry"))?;
            let (size, checksum, stamp, name_rva) = (field(8)?, field(12)?, field(16)?, field(20)?);
            let len_bytes = self.file_bytes(u64::from(name_rva), 4)?;
            let len = le_u32(&len_bytes, 0).ok_or_else(|| bad("module name"))?;
            if len > MAX_NAME_BYTES || len % 2 != 0 {
                return Err(bad("module name length"));
            }
            let raw = self.file_bytes(u64::from(name_rva) + 4, u64::from(len))?;
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            let full = String::from_utf16(&units).map_err(|_| bad("module name is not UTF-16"))?;
            let name = full
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_owned();
            self.modules.push(Module {
                name,
                base,
                size,
                time_date_stamp: stamp,
                checksum,
            });
        }
        Ok(())
    }

    fn read_memory64(&mut self, rva: u64) -> Result<()> {
        let head = self.file_bytes(rva, 16)?;
        let n = le_u64(&head, 0).ok_or_else(|| bad("memory64 list"))?;
        let mut offset = le_u64(&head, 8).ok_or_else(|| bad("memory64 list"))?;
        if n > MAX_RANGES {
            return Err(bad("memory64 range count"));
        }
        let body = self.file_bytes(rva + 16, n * 16)?;
        for i in 0..usize::try_from(n).map_err(|_| bad("range count"))? {
            let (Some(start), Some(size)) = (le_u64(&body, i * 16), le_u64(&body, i * 16 + 8))
            else {
                return Err(bad("memory64 descriptor"));
            };
            self.push_range(start, size, offset)?;
            offset = offset
                .checked_add(size)
                .ok_or_else(|| bad("memory64 offsets overflow"))?;
        }
        Ok(())
    }

    fn read_memory32(&mut self, rva: u64) -> Result<()> {
        let head = self.file_bytes(rva, 4)?;
        let n = le_u32(&head, 0).ok_or_else(|| bad("memory list"))?;
        if u64::from(n) > MAX_RANGES {
            return Err(bad("memory range count"));
        }
        let body = self.file_bytes(rva + 4, u64::from(n) * 16)?;
        for i in 0..usize::try_from(n).map_err(|_| bad("range count"))? {
            let (Some(start), Some(size), Some(at)) = (
                le_u64(&body, i * 16),
                le_u32(&body, i * 16 + 8),
                le_u32(&body, i * 16 + 12),
            ) else {
                return Err(bad("memory descriptor"));
            };
            self.push_range(start, u64::from(size), u64::from(at))?;
        }
        Ok(())
    }

    fn push_range(&mut self, start: u64, size: u64, file_offset: u64) -> Result<()> {
        if size == 0 {
            return Ok(());
        }
        let end = file_offset
            .checked_add(size)
            .ok_or_else(|| bad("range overflow"))?;
        if end > self.file_len || start.checked_add(size).is_none() {
            return Err(bad("memory range outside the file"));
        }
        self.ranges.push(Range {
            start,
            size,
            file_offset,
        });
        Ok(())
    }

    /// Reads raw file bytes (headers only), bounds checked against the file length.
    fn file_bytes(&self, offset: u64, len: u64) -> Result<Vec<u8>> {
        if len > MAX_READ
            || offset
                .checked_add(len)
                .is_none_or(|end| end > self.file_len)
        {
            return Err(bad("structure outside the file"));
        }
        let mut out = vec![0; usize::try_from(len).map_err(|_| bad("length"))?];
        let mut inner = self.inner.borrow_mut();
        let io = |source| Error::Io {
            path: self.path.clone(),
            source,
        };
        inner.file.seek(SeekFrom::Start(offset)).map_err(io)?;
        inner.file.read_exact(&mut out).map_err(io)?;
        Ok(out)
    }

    fn range_index(&self, addr: u64) -> Option<usize> {
        let i = self
            .ranges
            .partition_point(|r| r.start <= addr)
            .checked_sub(1)?;
        let r = self.ranges.get(i)?;
        (addr - r.start < r.size).then_some(i)
    }

    /// True if `[addr, addr + len)` is entirely captured.
    pub fn is_captured(&self, addr: u64, len: u64) -> bool {
        self.plan(addr, len).is_ok()
    }

    /// Splits a virtual read into file pieces `(file_offset, length)`; contiguous ranges may be crossed.
    fn plan(&self, addr: u64, len: u64) -> Result<Vec<(u64, u64)>> {
        let not = || Error::NotCaptured { addr, len };
        if addr.checked_add(len).is_none() {
            return Err(not());
        }
        let mut pieces = Vec::new();
        let (mut at, mut left) = (addr, len);
        let mut i = self.range_index(addr).ok_or_else(not)?;
        while left > 0 {
            let r = self.ranges.get(i).ok_or_else(not)?;
            if at < r.start || at - r.start >= r.size {
                return Err(not());
            }
            let take = left.min(r.size - (at - r.start));
            pieces.push((r.file_offset + (at - r.start), take));
            at += take;
            left -= take;
            i += 1;
        }
        Ok(pieces)
    }

    /// Reads `len` bytes of captured memory at virtual address `addr`.
    pub fn read(&self, addr: u64, len: u64) -> Result<Vec<u8>> {
        if len > MAX_READ {
            return Err(Error::ReadTooLarge {
                addr,
                len,
                cap: MAX_READ,
            });
        }
        let pieces = self.plan(addr, len)?;
        let mut out =
            Vec::with_capacity(usize::try_from(len).map_err(|_| Error::NotCaptured { addr, len })?);
        for (offset, n) in pieces {
            self.copy_file(offset, n, &mut out)?;
        }
        Ok(out)
    }

    fn copy_file(&self, mut offset: u64, mut n: u64, out: &mut Vec<u8>) -> Result<()> {
        while n > 0 {
            let block = offset / BLOCK;
            let within = usize::try_from(offset % BLOCK).map_err(|_| bad("offset"))?;
            let take = n.min(BLOCK - offset % BLOCK);
            self.ensure_block(block)?;
            let inner = self.inner.borrow();
            let data = inner.cache.get(&block).ok_or_else(|| bad("block cache"))?;
            let end = within + usize::try_from(take).map_err(|_| bad("length"))?;
            let slice = data
                .get(within..end)
                .ok_or_else(|| bad("read past the end of the file"))?;
            out.extend_from_slice(slice);
            offset += take;
            n -= take;
        }
        Ok(())
    }

    fn ensure_block(&self, block: u64) -> Result<()> {
        if self.inner.borrow().cache.contains_key(&block) {
            return Ok(());
        }
        let start = block * BLOCK;
        let len = BLOCK.min(self.file_len.saturating_sub(start));
        let data = self.file_bytes(start, len)?;
        let mut inner = self.inner.borrow_mut();
        if inner.cache.len() >= CACHE_BLOCKS {
            inner.cache.clear();
        }
        inner.cache.insert(block, data);
        Ok(())
    }

    /// Reads a little-endian u8.
    pub fn u8(&self, addr: u64) -> Result<u8> {
        Ok(self.array::<1>(addr)?[0])
    }

    /// Reads a little-endian u16.
    pub fn u16(&self, addr: u64) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array(addr)?))
    }

    /// Reads a little-endian u32.
    pub fn u32(&self, addr: u64) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array(addr)?))
    }

    /// Reads a little-endian i32.
    pub fn i32(&self, addr: u64) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array(addr)?))
    }

    /// Reads a little-endian u64 (pointers).
    pub fn u64(&self, addr: u64) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array(addr)?))
    }

    fn array<const N: usize>(&self, addr: u64) -> Result<[u8; N]> {
        let v = self.read(addr, N as u64)?;
        v.try_into().map_err(|_| Error::NotCaptured {
            addr,
            len: N as u64,
        })
    }
}
