//! The Phase 1 marker of the RPCs: every RPC named in the `## Sequence` table of
//! `pc-rpc-sequence.md`. The channel of a row gives the class (channel map), a `sub-object X:` names
//! a component class, and a field index in the row must equal the catalog's.

use super::{
    CHANNEL_MAP, CLASS_NET, ChannelMap, LegacyError, Rpc, RpcLayer, SEQUENCE, UdpFixes, convert,
};

/// Marks the RPCs named in the sequence table of `pc-rpc-sequence.md`.
pub(super) fn mark_phase1(
    rpcs: &mut [Rpc],
    layer: &[RpcLayer],
    sequence: &str,
    map: &ChannelMap,
    fixes: &UdpFixes,
) -> Result<(), LegacyError> {
    if !map.is_capture(&fixes.phase1.capture) {
        return Err(convert(
            CHANNEL_MAP,
            &format!("not the capture {}", fixes.phase1.capture),
        ));
    }
    let mut in_table = false;
    let mut rows = 0;
    for (line_no, line) in sequence.lines().enumerate() {
        if line.starts_with("## ") {
            in_table = line.starts_with("## Sequence");
            continue;
        }
        if !in_table || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let (Some(ch), Some(column)) = (cells.get(2), cells.get(4)) else {
            continue;
        };
        let Ok(ch) = ch.parse::<u32>() else {
            continue; // header and separator rows
        };
        let at = |message: String| LegacyError::Source {
            file: SEQUENCE.into(),
            line: line_no + 1,
            message,
        };
        let mut class = map
            .class_of_channel(ch)
            .ok_or_else(|| at(format!("channel {ch} is not in {CHANNEL_MAP}")))?
            .to_owned();
        if column.contains("sub-object") {
            let component = column
                .split_whitespace()
                .find_map(|w| w.strip_suffix(':'))
                .ok_or_else(|| at("sub-object without `<Component>:`".into()))?;
            class = format!("{component}_C");
        }
        let mut marked = 0;
        for (token, rest) in identifiers(column) {
            let Some(i) = rpcs.iter().position(|r| {
                r.class == class && r.client_name.as_deref().unwrap_or(&r.name) == token
            }) else {
                continue;
            };
            let rest = rest.trim_start();
            if let Some(digits) = rest.strip_prefix('(') {
                let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
                // `(122)` or `(169, NPC by path)` is a field index, `(19.8 kbit)` is not.
                let after = rest.chars().nth(1 + digits.len());
                let is_index = matches!(after, Some(')' | ','));
                if let Some(index) = digits.parse::<u16>().ok().filter(|_| is_index) {
                    let actual = layer.get(i).map(|l| l.index);
                    if actual != Some(index) {
                        return Err(at(format!(
                            "{class}.{token}: field index {index} in the table, {actual:?} in {CLASS_NET}"
                        )));
                    }
                }
            }
            if let Some(r) = rpcs.get_mut(i) {
                r.phase = Some(1);
            }
            marked += 1;
        }
        if marked == 0 && !column.contains("property update") {
            return Err(at(format!("the row names no RPC of {class}")));
        }
        rows += 1;
    }
    if rows == 0 {
        return Err(convert(SEQUENCE, "no row in the section `## Sequence`"));
    }
    Ok(())
}

/// The identifiers of a text with the text after each.
fn identifiers(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        let word = c.is_ascii_alphanumeric() || c == '_';
        match (start, word) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                if let (Some(token), Some(rest)) = (text.get(s..i), text.get(i..)) {
                    out.push((token, rest));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}
