//! Stack arithmetic (R-RUST-3): every count is checked, a result that would overflow, reach zero
//! where a stack must remain, or pass the stack maximum is `None`, never a clamp of the total.
//!
//! The stack maximum is the client's (`ItemDef::max_stack`, catalog fact
//! `inventory.stack_maximum`, R3-01): a merge fills the target up to it and leaves the rest in the
//! source, as the client's `MoveInventoryStackFunc` does.

/// What a merge of a source stack into a target stack does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Merge {
    /// Pieces that move from the source to the target.
    pub moved: u32,
    /// Pieces left in the source; 0 = the source stack is used up.
    pub source_left: u32,
    /// Pieces of the target after the merge.
    pub target_after: u32,
}

/// Merges `source` pieces into a stack of `target` pieces that holds at most `max`: the target is
/// filled up to `max`, the rest stays in the source. `None` when either stack is empty, the target
/// is already above `max`, or nothing can move (the target is full).
pub fn merge(source: u32, target: u32, max: u32) -> Option<Merge> {
    if source == 0 || target == 0 {
        return None;
    }
    let room = max.checked_sub(target)?;
    let moved = source.min(room);
    if moved == 0 {
        return None;
    }
    Some(Merge {
        moved,
        source_left: source.checked_sub(moved)?,
        target_after: target.checked_add(moved)?,
    })
}

/// Splits `count` pieces off a stack of `amount`: the pieces left in the stack. `None` when
/// `count` is 0 or the stack would not keep at least one piece (a split never moves a whole
/// stack: that is a move).
pub fn split(amount: u32, count: u32) -> Option<u32> {
    if count == 0 {
        return None;
    }
    amount.checked_sub(count).filter(|left| *left > 0)
}

/// Takes `count` pieces from a stack of `amount`: the pieces left, 0 when the stack is used up.
/// `None` when `count` is 0 or more than the stack holds: a count never goes below zero.
pub fn take(amount: u32, count: u32) -> Option<u32> {
    if count == 0 {
        return None;
    }
    amount.checked_sub(count)
}

/// Adds `count` pieces to a stack of `amount` that holds at most `max`. `None` when `count` is 0,
/// the sum overflows or passes `max`.
pub fn add(amount: u32, count: u32, max: u32) -> Option<u32> {
    if count == 0 {
        return None;
    }
    amount.checked_add(count).filter(|sum| *sum <= max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_never_changes_the_total_and_never_passes_the_maximum() {
        for (source, target, max) in [
            (5, 10, 9999),
            (9999, 9998, 9999),
            (1, 1, 2),
            (700, 9500, 9999),
        ] {
            let merge = merge(source, target, max).unwrap();
            assert_eq!(merge.source_left + merge.target_after, source + target);
            assert!(merge.target_after <= max);
            assert_eq!(merge.moved, source - merge.source_left);
        }
        assert_eq!(merge(5, 9999, 9999), None, "a full target takes nothing");
        assert_eq!(merge(0, 5, 9999), None);
        assert_eq!(merge(5, 0, 9999), None);
        assert_eq!(merge(5, 10_000, 9999), None, "a target above the maximum");
    }

    #[test]
    fn split_take_and_add_refuse_zero_and_overflow() {
        assert_eq!(split(10, 3), Some(7));
        assert_eq!(split(10, 10), None, "a split keeps a piece in the stack");
        assert_eq!(split(10, 0), None);
        assert_eq!(split(10, 11), None);
        assert_eq!(take(10, 10), Some(0));
        assert_eq!(take(10, 11), None);
        assert_eq!(take(10, 0), None);
        assert_eq!(add(9990, 9, 9999), Some(9999));
        assert_eq!(add(9990, 10, 9999), None);
        assert_eq!(add(u32::MAX, 1, u32::MAX), None);
        assert_eq!(add(1, 0, 9999), None);
    }
}
