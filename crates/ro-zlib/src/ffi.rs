//! The only module that talks to zlib. Every `unsafe` block of the crate lives here (R-RUST-9);
//! the items exported to the rest of the crate are safe and enforce zlib's contracts themselves.

#![allow(unsafe_code)]

use std::ffi::{CStr, c_int, c_ulong};
use std::marker::PhantomData;
use std::mem::{MaybeUninit, size_of};

use libz_sys as z;

/// Compression level of the official server (`compress2(..., 6)`).
const LEVEL: c_int = 6;
/// Largest window; with the zlib wrapper this is plain `inflateInit()` behaviour.
const WINDOW_BITS: c_int = 15;
/// The same window without the zlib wrapper: `inflateInit2` reads raw DEFLATE (RFC 1951) for a
/// negative window size.
const RAW_WINDOW_BITS: c_int = -15;

/// The framing of a compressed stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wrapper {
    /// A zlib stream (RFC 1950): header, DEFLATE data, Adler-32 checksum.
    Zlib,
    /// Raw DEFLATE data (RFC 1951) without header or checksum.
    Raw,
}

impl Wrapper {
    fn window_bits(self) -> c_int {
        match self {
            Wrapper::Zlib => WINDOW_BITS,
            Wrapper::Raw => RAW_WINDOW_BITS,
        }
    }
}

/// Why a zlib call did not succeed, reduced to what the callers decide on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// A length does not fit zlib's counters.
    TooLarge,
    /// zlib could not allocate.
    OutOfMemory,
    /// Any other status code (a bug or an unexpected zlib state).
    Other(i32),
}

/// Version string of the linked zlib.
pub(crate) fn version() -> &'static str {
    // SAFETY: `zlibVersion` takes no arguments and returns a pointer to a NUL-terminated
    // string literal inside the statically linked zlib, valid for the whole process lifetime.
    let raw = unsafe { CStr::from_ptr(z::zlibVersion()) };
    raw.to_str().unwrap_or("unknown")
}

/// Upper bound of the compressed size of `len` input bytes (`compressBound`).
pub(crate) fn compress_bound(len: usize) -> Result<usize, Failure> {
    let len = c_ulong::try_from(len).map_err(|_| Failure::TooLarge)?;
    // SAFETY: `compressBound` is a pure arithmetic function of its by-value argument.
    let bound = unsafe { z::compressBound(len) };
    usize::try_from(bound).map_err(|_| Failure::TooLarge)
}

/// `compress2(level 6)` of `input` into the front of `out`; returns the compressed length.
/// `out` must be at least `compress_bound(input.len())` long.
pub(crate) fn compress_level6(input: &[u8], out: &mut [u8]) -> Result<usize, Failure> {
    let source_len = c_ulong::try_from(input.len()).map_err(|_| Failure::TooLarge)?;
    let mut dest_len = c_ulong::try_from(out.len()).map_err(|_| Failure::TooLarge)?;
    // SAFETY: `out` is valid for writes of `dest_len` bytes and `input` for reads of
    // `source_len` bytes (both derived from the slices above); the two slices cannot overlap
    // because one is `&mut` and the other `&`. `dest_len` is a live local that zlib updates.
    // zlib does not retain any of the pointers after returning.
    let status = unsafe {
        z::compress2(
            out.as_mut_ptr(),
            &mut dest_len,
            input.as_ptr(),
            source_len,
            LEVEL,
        )
    };
    match status {
        z::Z_OK => usize::try_from(dest_len).map_err(|_| Failure::TooLarge),
        z::Z_MEM_ERROR => Err(Failure::OutOfMemory),
        other => Err(Failure::Other(other)),
    }
}

/// What one `inflate` call reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    /// Progress was made, more calls are needed.
    Progress,
    /// The whole stream (including the checksum) was consumed.
    StreamEnd,
    /// No progress possible: output buffer full or input exhausted.
    BufferError,
    /// The stream asks for a preset dictionary.
    NeedDictionary,
    /// Invalid header, block, distance or checksum.
    DataError,
    /// zlib could not allocate.
    OutOfMemory,
    /// Any other status code.
    Other(i32),
}

/// Result of one [`Inflater::step`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Step {
    pub(crate) status: Status,
    /// Bytes written to the output slice by this call.
    pub(crate) produced: usize,
    /// Input bytes not consumed yet.
    pub(crate) remaining_input: usize,
}

/// An initialised zlib inflate stream over a borrowed input slice.
///
/// `inflateEnd` runs on drop, on every path after a successful init.
pub(crate) struct Inflater<'input> {
    /// Boxed because zlib keeps a back pointer to the `z_stream` and rejects a moved one.
    /// Held as `MaybeUninit` because the struct has non-null function pointer fields that stay
    /// zero (zlib's "use the default allocator" sentinel), which a typed value could not hold.
    stream: Box<MaybeUninit<z::z_stream>>,
    /// The input slice is read through a raw pointer stored in `stream`.
    input: PhantomData<&'input [u8]>,
}

impl<'input> Inflater<'input> {
    /// `inflateInit2` (32 KiB window, `wrapper`'s framing) over `input`.
    pub(crate) fn new(input: &'input [u8], wrapper: Wrapper) -> Result<Self, Failure> {
        let avail_in = u32::try_from(input.len()).map_err(|_| Failure::TooLarge)?;
        let struct_size =
            c_int::try_from(size_of::<z::z_stream>()).map_err(|_| Failure::TooLarge)?;
        let mut stream: Box<MaybeUninit<z::z_stream>> = Box::new(MaybeUninit::zeroed());
        let raw = stream.as_mut_ptr();
        // SAFETY: `raw` points to a live, properly aligned, zero-initialised allocation of a
        // `z_stream`. All-zero is the documented initial state (next_in/next_out null, counters
        // zero, zalloc/zfree/opaque zero meaning "default allocator"); the writes below go
        // through raw field pointers so no typed `z_stream` (with its non-null fn pointers)
        // is ever materialised. zlib only reads `next_in`; the `*mut` cast never leads to a write.
        unsafe {
            (&raw mut (*raw).next_in).write(input.as_ptr().cast_mut());
            (&raw mut (*raw).avail_in).write(avail_in);
        }
        // SAFETY: `raw` is valid as above; `zlibVersion()` is a NUL-terminated static string and
        // `struct_size` is `sizeof(z_stream)` of the very bindings used here, which is what
        // `inflateInit2_` checks to detect header/library mismatches.
        let status =
            unsafe { z::inflateInit2_(raw, wrapper.window_bits(), z::zlibVersion(), struct_size) };
        match status {
            z::Z_OK => Ok(Self {
                stream,
                input: PhantomData,
            }),
            z::Z_MEM_ERROR => Err(Failure::OutOfMemory),
            other => Err(Failure::Other(other)),
        }
    }

    /// Runs `inflate(flush)` writing into `out`.
    pub(crate) fn step(&mut self, out: &mut [u8], flush: Flush) -> Result<Step, Failure> {
        let avail_out = u32::try_from(out.len()).map_err(|_| Failure::TooLarge)?;
        let raw = self.stream.as_mut_ptr();
        // SAFETY: `raw` is the initialised stream owned by `self`. `out` is valid for writes of
        // `avail_out` bytes for the duration of the call, and zlib does not keep `next_out`
        // beyond it (we overwrite it on every call and never read it between calls). `next_in`
        // still points into the input slice the `'input` lifetime keeps alive. All field
        // accesses use raw pointers, no references to the struct are created.
        let (status, left_out, left_in) = unsafe {
            (&raw mut (*raw).next_out).write(out.as_mut_ptr());
            (&raw mut (*raw).avail_out).write(avail_out);
            let status = z::inflate(raw, flush.code());
            (
                status,
                (&raw const (*raw).avail_out).read(),
                (&raw const (*raw).avail_in).read(),
            )
        };
        let produced = avail_out.saturating_sub(left_out);
        Ok(Step {
            status: match status {
                z::Z_OK => Status::Progress,
                z::Z_STREAM_END => Status::StreamEnd,
                z::Z_BUF_ERROR => Status::BufferError,
                z::Z_NEED_DICT => Status::NeedDictionary,
                z::Z_DATA_ERROR => Status::DataError,
                z::Z_MEM_ERROR => Status::OutOfMemory,
                other => Status::Other(other),
            },
            produced: usize::try_from(produced).map_err(|_| Failure::TooLarge)?,
            remaining_input: usize::try_from(left_in).map_err(|_| Failure::TooLarge)?,
        })
    }
}

impl Drop for Inflater<'_> {
    fn drop(&mut self) {
        // SAFETY: the stream was successfully initialised by `inflateInit2_` in `new` and is
        // ended exactly once, here. The status is ignored: it only reports an inconsistent
        // stream, and there is nothing left to do about it while dropping.
        let _ = unsafe { z::inflateEnd(self.stream.as_mut_ptr()) };
    }
}

/// The flush modes this crate uses.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Flush {
    /// `Z_NO_FLUSH`: stream through as much as fits.
    None,
    /// `Z_FINISH`: the caller expects the whole stream to end in this call.
    Finish,
}

impl Flush {
    fn code(self) -> c_int {
        match self {
            Flush::None => z::Z_NO_FLUSH,
            Flush::Finish => z::Z_FINISH,
        }
    }
}
