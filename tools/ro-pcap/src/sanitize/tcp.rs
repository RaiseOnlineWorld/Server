//! Per-message rules for TCP frames. A message is `opcode, [sub-op], fields...` after the
//! cipher trailer handling and the zlib envelope have been dealt with by the caller.
//!
//! Messages that carry identities are parsed with their layout (`layout`); everything else only
//! gets the token safety net. The outcome lists the byte ranges the layout allows to change, so
//! the caller can prove that nothing else did.

use super::layout::{self, Plan};
use super::{Kind, LayoutError, Sanitizer, kv};

/// Direction of a frame relative to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    C2s,
    S2c,
}

/// What `sanitize_message` did and what it may have touched.
#[derive(Debug)]
pub(crate) struct Outcome {
    /// True if a layout covered the message.
    pub(crate) parsed: bool,
    /// Byte ranges the layout names as identity fields (empty if not parsed).
    pub(crate) identity: Vec<(usize, usize)>,
    /// Byte ranges changed by the token safety net.
    pub(crate) net: Vec<(usize, usize)>,
}

fn replace_range(sanitizer: &mut Sanitizer, msg: &mut [u8], range: (usize, usize), kind: Kind) {
    let original = msg.get(range.0..range.1).unwrap_or_default().to_vec();
    let replacement = sanitizer.replace(&original, kind);
    if let Some(slot) = msg.get_mut(range.0..range.1) {
        slot.copy_from_slice(&replacement);
    }
}

/// Replaces a little-endian u32 character or account id, consistently with the same id written
/// as decimal text elsewhere (login blob, other messages).
fn replace_id(sanitizer: &mut Sanitizer, msg: &mut [u8], at: usize) {
    let Some(raw) = msg
        .get(at..at + 4)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
    else {
        return;
    };
    let value = u32::from_le_bytes(raw);
    // 0 and -1 are the documented "none" values; every other value in a field that a layout
    // names as a character or account id is an id, however small.
    if value == 0 || value == u32::MAX {
        return;
    }
    let replacement = sanitizer.replace(value.to_string().as_bytes(), Kind::BinaryId);
    let parsed = std::str::from_utf8(&replacement)
        .ok()
        .and_then(|t| t.parse::<u32>().ok());
    if let (Some(new), Some(slot)) = (parsed, msg.get_mut(at..at + 4)) {
        slot.copy_from_slice(&new.to_le_bytes());
    }
}

fn plan_for(dir: Dir, msg: &[u8]) -> Result<Option<Plan>, LayoutError> {
    let opcode = msg.first().copied().ok_or(LayoutError("empty message"))?;
    let sub = msg.get(1).copied();
    Ok(match (dir, opcode) {
        (Dir::C2s, 0x01) => Some(layout::login_request(msg)?),
        (Dir::S2c, 0x01) => Some(layout::login_result(msg)?),
        (Dir::S2c, 0x78) => Some(layout::tunnel(msg)?),
        (Dir::S2c, 0x03) => match sub {
            Some(1) => Some(layout::self_spawn(msg)?),
            Some(5) => Some(layout::full_list(msg)?),
            Some(6) => Some(layout::remote_list(msg)?),
            _ => None,
        },
        (Dir::S2c, 0x08) if sub.is_some_and(|s| layout::party_update_len(s).is_some()) => {
            Some(layout::party_update(msg)?)
        }
        (Dir::S2c, 0x31) if sub == Some(1) => Some(layout::inventory_sync(msg)?),
        // Chat, clan and name messages carry player names and free text. Their layouts are
        // not parsed yet, and scanning for text would corrupt numbers: stop instead.
        (_, 0x27) | (Dir::S2c, 0x15 | 0x79) => {
            return Err(LayoutError("text message without a layout parser"));
        }
        _ => None,
    })
}

/// The player and clan names that a layout names in one TCP frame payload as `tcp-frames.jsonl`
/// holds it (a compressed frame, opcode 0x04, is inflated first): the texts the sanitizer
/// replaced. For the regression test over the committed fixtures (Phase 3 Task 26 fix round 3,
/// review S-1).
///
/// # Errors
/// A fixed reason when the frame does not inflate or does not match its layout.
pub fn tcp_name_texts(c2s: bool, payload: &[u8]) -> Result<Vec<Vec<u8>>, &'static str> {
    use crate::convert::{OPCODE_ZLIB, ZLIB_HEADER};
    let inflated;
    let msg = if payload.first() == Some(&OPCODE_ZLIB) {
        let Some(&[_, lo, hi]) = payload.get(..ZLIB_HEADER) else {
            return Err("a compressed frame is too short");
        };
        let len = usize::from(u16::from_le_bytes([lo, hi]));
        let stream = payload
            .get(ZLIB_HEADER..)
            .ok_or("a compressed frame is too short")?;
        inflated =
            ro_zlib::decompress(stream, len).map_err(|_| "a compressed frame does not inflate")?;
        inflated.as_slice()
    } else {
        payload
    };
    let dir = if c2s { Dir::C2s } else { Dir::S2c };
    let plan = plan_for(dir, msg).map_err(|e| e.0)?;
    Ok(plan
        .map(|plan| {
            plan.texts
                .iter()
                .filter(|(_, _, kind)| kind.is_name())
                .filter_map(|(start, end, _)| msg.get(*start..*end).map(<[u8]>::to_vec))
                .collect()
        })
        .unwrap_or_default())
}

/// Sanitizes one message in place; the length never changes.
///
/// # Errors
/// `LayoutError` if the message does not match its layout or has no parser for its text.
pub(crate) fn sanitize_message(
    sanitizer: &mut Sanitizer,
    dir: Dir,
    msg: &mut [u8],
) -> Result<Outcome, LayoutError> {
    let plan = plan_for(dir, msg)?;
    let parsed = plan.is_some();
    let mut identity = Vec::new();
    if let Some(plan) = plan {
        identity = plan.ranges();
        if let Some((start, end)) = plan.kv
            && let Some(region) = msg.get_mut(start..end)
        {
            kv::sanitize(sanitizer, region);
        }
        for (start, end, kind) in &plan.texts {
            replace_range(sanitizer, msg, (*start, *end), *kind);
        }
        for at in &plan.ids {
            replace_id(sanitizer, msg, *at);
        }
    }
    let net = sanitizer.net(msg);
    Ok(Outcome {
        parsed,
        identity,
        net,
    })
}
