//! The drop caps of the generator (`fpl` §5.3, `direct_item` and `group_pick`; `content.item_drop_limit`,
//! Rise `DopLimit`): `ItemMaxDrop` against its running counter, `ItemRuinMaxDrop` against its own,
//! 0 = no cap, and the pending capped item (`g_pending_limit_item`, `0x14C485D7C`) that stops every
//! capped drop until it clears.
//!
//! **Who owns the counters (R-ARCH-3).** The client's counters are server-wide, so World owns them.
//! An instance holds the counts it was last given ([`DropLimitView`]); a capped drop increments
//! the view, sets the instance's pending item and queues the increment for World
//! ([`DropLimitView::take_increments`]); the pending item clears when World's answer to the
//! instance's own increment of that item arrives ([`DropLimitView::apply_world`]), or at once when
//! the report could not reach World ([`DropLimitView::settle_locally`]). This mirrors the client's
//! `ServerDropLimitUpdate` / `ClinetDropLimitUpdate` round trip; when the official server clears it
//! is open (`fpl` O10), so this reading is registered (`docs/phase-3/guessed-values.md`). The reset
//! periods of `item_drop_limit` are not read by the generator.
//!
//! **Fix round 1 of the task review (I-2).** Another instance's answer updates the counts and leaves
//! the pending item; counts are merged by their maximum (they only grow, and World's answers can
//! arrive out of order); World refuses an increment past the cap the increment carries
//! ([`DropLimitCounters::add`]) and gives a channel opened later its counts
//! ([`DropLimitCounters::snapshot`]). The cap stays soft across instances: two instances can
//! admit the same capped item before World answers the first (registered with G-P3-125).

use std::collections::BTreeMap;

use ro_content::DropLimit;
use ro_util::ItemId;

/// The running counters of one capped item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DropCounts {
    /// `ItemCurrentDrop`.
    pub drops: u32,
    /// `ItemCurrentRuinDrop`.
    pub rune_drops: u32,
}

/// One capped drop an instance reports to World.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropLimitIncrement {
    /// The item.
    pub item: ItemId,
    /// Drops added to `ItemCurrentDrop` (0 or 1).
    pub drops: u32,
    /// Drops added to `ItemCurrentRuinDrop` (0 or 1).
    pub rune_drops: u32,
    /// `ItemMaxDrop` of the item's cap row (`None`: no cap), so World refuses a drop past it.
    pub item_cap: Option<u32>,
    /// `ItemRuinMaxDrop` of the item's cap row (`None`: no cap).
    pub rune_cap: Option<u32>,
}

/// What the caps let a drop of a capped item do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// The item does not drop.
    Refused,
    /// The item drops; `runes`: its rune step runs (false when the rune cap is reached: the record
    /// keeps the earlier rune block).
    Admitted {
        /// Whether the rune step runs.
        runes: bool,
    },
}

/// An instance's view of the server-wide drop counters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropLimitView {
    counts: BTreeMap<ItemId, DropCounts>,
    pending: Option<ItemId>,
    increments: Vec<DropLimitIncrement>,
}

impl DropLimitView {
    /// The counts of `item` as the instance knows them.
    pub fn counts(&self, item: ItemId) -> DropCounts {
        self.counts.get(&item).copied().unwrap_or_default()
    }

    /// The pending capped item (`g_pending_limit_item`), while World has not answered.
    pub fn pending(&self) -> Option<ItemId> {
        self.pending
    }

    /// The caps of `item` (`lim`) against the view: the body's steps of `direct_item` and
    /// `group_pick`. A pending item stops every item with a cap row; a reached item cap refuses; a
    /// reached rune cap lets the item drop without its rune step. Every increment sets the pending
    /// item and is queued for World.
    pub fn admit(&mut self, item: ItemId, lim: &DropLimit) -> Admission {
        if self.pending.is_some() {
            return Admission::Refused;
        }
        let mut counts = self.counts(item);
        let mut increment = DropLimitIncrement {
            item,
            drops: 0,
            rune_drops: 0,
            item_cap: lim.item_cap(),
            rune_cap: lim.rune_cap(),
        };
        if let Some(cap) = lim.item_cap() {
            if cap <= counts.drops {
                return Admission::Refused;
            }
            counts.drops = counts.drops.saturating_add(1);
            increment.drops = 1;
        }
        let mut runes = true;
        if let Some(cap) = lim.rune_cap() {
            if cap <= counts.rune_drops {
                runes = false;
            } else {
                counts.rune_drops = counts.rune_drops.saturating_add(1);
                increment.rune_drops = 1;
            }
        }
        if increment.drops != 0 || increment.rune_drops != 0 {
            self.counts.insert(item, counts);
            self.pending = Some(item);
            self.increments.push(increment);
        }
        Admission::Admitted { runes }
    }

    /// The increments since the last call, for World.
    pub fn take_increments(&mut self) -> Vec<DropLimitIncrement> {
        std::mem::take(&mut self.increments)
    }

    /// World's counts of `item` after an increment: merged into the view's by their maximum (a
    /// count only grows; answers can arrive out of order). `own`: the answer to this instance's own
    /// increment, which clears the pending item when it is this item; another instance's answer
    /// (or a channel's opening counts) leaves it.
    pub fn apply_world(&mut self, item: ItemId, counts: DropCounts, own: bool) {
        let held = self.counts(item);
        self.counts.insert(
            item,
            DropCounts {
                drops: held.drops.max(counts.drops),
                rune_drops: held.rune_drops.max(counts.rune_drops),
            },
        );
        if own && self.pending == Some(item) {
            self.pending = None;
        }
    }

    /// The pending item clears without World's answer: there is no World (the view's counts are
    /// the server's), or the report of `item` could not reach it (the view's counts stand, so the
    /// instance's capped drops do not stop for good).
    pub fn settle_locally(&mut self, item: ItemId) {
        if self.pending == Some(item) {
            self.pending = None;
        }
    }
}

/// What World's counters did with an increment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropAdded {
    /// The item's counts after it.
    pub counts: DropCounts,
    /// A part of the increment was refused: the item's or its rune count was at its cap already.
    pub past_cap: bool,
}

/// World's counters of every capped item (R-ARCH-3): the one place a server-wide count changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DropLimitCounters {
    counts: BTreeMap<ItemId, DropCounts>,
}

impl DropLimitCounters {
    /// Adds `increment` within the caps it carries: a part past its cap is refused (`past_cap`),
    /// so a count never passes its cap.
    pub fn add(&mut self, increment: DropLimitIncrement) -> DropAdded {
        let counts = self.counts.entry(increment.item).or_default();
        let mut past_cap = false;
        let mut count = |held: &mut u32, by: u32, cap: Option<u32>| {
            if by == 0 {
                return;
            }
            if cap.is_some_and(|cap| *held >= cap) {
                past_cap = true;
            } else {
                *held = held.saturating_add(by);
            }
        };
        count(&mut counts.drops, increment.drops, increment.item_cap);
        count(
            &mut counts.rune_drops,
            increment.rune_drops,
            increment.rune_cap,
        );
        DropAdded {
            counts: *counts,
            past_cap,
        }
    }

    /// The counts of every item counted so far (what a channel opened later starts from).
    pub fn snapshot(&self) -> Vec<(ItemId, DropCounts)> {
        self.counts.iter().map(|(item, c)| (*item, *c)).collect()
    }

    /// The counts of `item`.
    pub fn counts(&self, item: ItemId) -> DropCounts {
        self.counts.get(&item).copied().unwrap_or_default()
    }
}
