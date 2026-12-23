//! The `?Key=Value?Key=Value` blob of the login request (TCP opcode 0x01 and the NMT Login URL).

use super::{Kind, Sanitizer};

/// Values this short are flags or counters (`LoginType=1`, `MyClanId=0`), not identities.
const MIN_VALUE_LEN: usize = 3;

fn kind_for(key: &str, value: &[u8]) -> Kind {
    let k = key.to_ascii_lowercase();
    if k.contains("token") {
        Kind::LoginKvToken
    } else if k.contains("hash") {
        Kind::LoginKvTeleportHash
    } else if k.contains("session") {
        Kind::LoginKvSessionKey
    } else if k.contains("name") {
        Kind::LoginKvAccountName
    } else if k.contains("puid")
        || k.contains("device")
        || k.contains("hwid")
        || k.contains("hardware")
    {
        Kind::LoginKvDeviceId
    } else if k.ends_with("id") && value.iter().all(u8::is_ascii_digit) {
        Kind::LoginKvNumericId
    } else {
        Kind::LoginKvOther
    }
}

/// Replaces the values of a key-value blob in place, keeping keys, separators and length.
/// `LoginType` and values shorter than three bytes stay.
pub(super) fn sanitize(sanitizer: &mut Sanitizer, region: &mut [u8]) {
    let mut pos = 0;
    while pos < region.len() {
        let end = region
            .get(pos..)
            .and_then(|rest| rest.iter().position(|b| *b == b'?' || *b == b'&'))
            .map_or(region.len(), |n| pos + n);
        let segment = region.get(pos..end).unwrap_or_default();
        if let Some(eq) = segment.iter().position(|b| *b == b'=') {
            let key = String::from_utf8_lossy(segment.get(..eq).unwrap_or_default()).into_owned();
            let value_start = pos + eq + 1;
            let value = region.get(value_start..end).unwrap_or_default().to_vec();
            if !key.eq_ignore_ascii_case("LoginType") && value.len() >= MIN_VALUE_LEN {
                let replacement = sanitizer.replace(&value, kind_for(&key, &value));
                if let Some(slot) = region.get_mut(value_start..end) {
                    slot.copy_from_slice(&replacement);
                }
            }
        }
        pos = end + 1;
    }
}
