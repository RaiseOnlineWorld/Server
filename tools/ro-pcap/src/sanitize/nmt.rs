//! NMT bodies are bit streams (8-bit message index, then the fields). Strings are found with
//! `ro-bitstream`; the bit count never changes.

use super::{Kind, LayoutError, Sanitizer, kv};
use ro_bitstream::BitReader;

/// Longest FString the sanitizer will look at.
const MAX_CHARS: usize = 4096;

/// Where the character data of an ANSI FString sits.
struct Span {
    start_bit: usize,
    /// Characters without the terminating NUL.
    chars: usize,
}

fn read_ansi_span(reader: &mut BitReader<'_>) -> Result<Option<Span>, LayoutError> {
    let save_num = i32::from_le_bytes(
        reader
            .read_u32_le()
            .map_err(|_| LayoutError("nmt string header"))?
            .to_le_bytes(),
    );
    if save_num == 0 {
        return Ok(None);
    }
    let count = usize::try_from(save_num).map_err(|_| LayoutError("nmt wide string"))?;
    if count > MAX_CHARS {
        return Err(LayoutError("nmt string too long"));
    }
    let start_bit = reader.position();
    let raw = reader
        .read_bytes(count)
        .map_err(|_| LayoutError("nmt string body"))?;
    let chars = if raw.last() == Some(&0) {
        count - 1
    } else {
        count
    };
    Ok(Some(Span { start_bit, chars }))
}

pub(crate) fn read_at(
    bytes: &[u8],
    bits: usize,
    start_bit: usize,
    count: usize,
) -> Option<Vec<u8>> {
    let mut reader = BitReader::new(bytes, bits);
    let mut skip = start_bit;
    while skip > 0 {
        let step = skip.min(32);
        reader.read_bits(u32::try_from(step).ok()?).ok()?;
        skip -= step;
    }
    reader.read_bytes(count).ok()
}

/// Writes `data` at bit offset `start_bit` (LSB first), leaving every other bit alone.
pub(crate) fn write_at(bytes: &mut [u8], start_bit: usize, data: &[u8]) {
    for (i, byte) in data.iter().enumerate() {
        for bit in 0..8 {
            let pos = start_bit + i * 8 + bit;
            let value = (byte >> bit) & 1;
            if let Some(slot) = bytes.get_mut(pos / 8) {
                let mask = 1u8 << (pos % 8);
                *slot = if value == 1 {
                    *slot | mask
                } else {
                    *slot & !mask
                };
            }
        }
    }
}

fn rewrite(
    bytes: &mut [u8],
    bits: usize,
    span: &Span,
    edit: impl FnOnce(&mut Vec<u8>),
) -> Result<(), LayoutError> {
    let mut data =
        read_at(bytes, bits, span.start_bit, span.chars).ok_or(LayoutError("nmt string read"))?;
    edit(&mut data);
    write_at(bytes, span.start_bit, &data);
    Ok(())
}

/// Sanitizes one NMT body in place. `bits` and the byte length stay as they are.
///
/// # Errors
/// `LayoutError` if the index byte disagrees with `index` or a named string is cut off.
pub(crate) fn sanitize_body(
    sanitizer: &mut Sanitizer,
    name: &str,
    index: u8,
    bytes: &mut [u8],
    bits: usize,
) -> Result<(), LayoutError> {
    let mut reader = BitReader::new(bytes, bits);
    let first = reader
        .read_bits(8)
        .map_err(|_| LayoutError("nmt body too short"))?;
    if first != u64::from(index) {
        return Err(LayoutError("nmt index byte differs from the record"));
    }
    let mut spans = Vec::new();
    match name {
        // NMT_Login: ClientResponse FString, then the URL FString with the credential blob.
        "Login" => {
            let response = read_ansi_span(&mut reader)?;
            let url = read_ansi_span(&mut reader)?;
            spans.push((response, Kind::NmtClientResponse, false));
            spans.push((url, Kind::LoginKvOther, true));
        }
        // NMT_Challenge: one FString.
        "Challenge" => spans.push((read_ansi_span(&mut reader)?, Kind::NmtChallenge, false)),
        _ => {}
    }
    for (span, kind, is_kv) in spans {
        let Some(span) = span else { continue };
        rewrite(bytes, bits, &span, |data| {
            if is_kv {
                kv::sanitize(sanitizer, data);
            } else {
                let replacement = sanitizer.replace(data, kind);
                data.copy_from_slice(&replacement);
            }
        })?;
    }
    net_over_bit_positions(sanitizer, bytes, bits, 8);
    Ok(())
}

/// Safety net: every bit position from `first_bit` on that starts a plausible ANSI FString gets
/// the token net.
pub(crate) fn net_over_bit_positions(
    sanitizer: &mut Sanitizer,
    bytes: &mut [u8],
    bits: usize,
    first_bit: usize,
) {
    let mut pos = first_bit;
    while pos + 40 <= bits {
        let header = read_at(bytes, bits, pos, 4).and_then(|h| <[u8; 4]>::try_from(h).ok());
        let count = header
            .map(i32::from_le_bytes)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (6..=600).contains(n) && pos + 32 + n * 8 <= bits);
        let body = count.and_then(|n| read_at(bytes, bits, pos + 32, n));
        if let Some(mut data) = body {
            let nul_ok = data.pop() == Some(0);
            if nul_ok && data.iter().all(|b| (0x20..=0x7e).contains(b)) {
                let before = data.clone();
                sanitizer.net(&mut data);
                if data != before {
                    write_at(bytes, pos + 32, &data);
                }
            }
        }
        pos += 1;
    }
}
