//! Read-only sharing of the content with reload (R-ARCH-3, spec section 10).
//!
//! **A reload** ([`ContentHandle::replace`]) swaps one pointer. Every instance looks at it once, before
//! its tick begins ([`ContentHandle::newer_than`]: no lock, no wait), and works through that whole tick
//! with what it found; so a tick never sees two contents, and no two instances need to change at the
//! same moment.
//!
//! **What a reload may change** ([`ReplaceRefused`]): values. The build, the web shop's products and what
//! exists (items, skills, NPCs) stay, because characters, bodies and orders name them by number. More
//! than that takes a restart.
//!
//! **The old content** is not freed by whoever lets go of it last, which could be a tick: freeing it takes
//! as long as dropping every table. The handle keeps it until nobody else holds it
//! ([`ContentHandle::free_retired`]).

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use arc_swap::ArcSwap;
use ro_util::ClientBuild;

use crate::Content;

/// Why a content cannot take the place of the current one while the server runs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplaceRefused {
    /// It was imported for another client.
    #[error("the content is of build {new}, the server runs {current}")]
    Build {
        /// The build of the refused content.
        new: ClientBuild,
        /// The build the server runs.
        current: ClientBuild,
    },
    /// Rows the running game may name are gone.
    #[error("{count} row(s) of content.{table} are gone, the first is {first}")]
    Missing {
        /// The table.
        table: &'static str,
        /// The lowest key that is gone.
        first: i32,
        /// How many are gone.
        count: usize,
    },
    /// The web shop's products differ; the shop's pages keep those of the start.
    #[error("the web shop's products differ; they change with a restart")]
    CashShop,
}

/// The current content, shared: a clone is the same handle. A tick takes one snapshot at its start and
/// uses only that. Snapshots taken before a replace keep the content they were taken from for as long as
/// they are held.
#[derive(Clone)]
pub struct ContentHandle(Arc<Shared>);

struct Shared {
    current: ArcSwap<Content>,
    /// Replaced contents somebody may still hold. Touched by reloads only, never by a tick.
    retired: Mutex<Vec<Arc<Content>>>,
}

impl Shared {
    fn retired(&self) -> MutexGuard<'_, Vec<Arc<Content>>> {
        self.retired.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ContentHandle {
    /// Shares `content` as the current content.
    pub fn new(content: Content) -> Self {
        Self(Arc::new(Shared {
            current: ArcSwap::from_pointee(content),
            retired: Mutex::default(),
        }))
    }

    /// The current content. Lock-free; take it once per tick, not per lookup.
    pub fn snapshot(&self) -> Arc<Content> {
        self.0.current.load_full()
    }

    /// The current content when it is another one than `held`; `None` while nothing changed. Lock-free and
    /// without a count while nothing changed: made for the start of every tick.
    pub fn newer_than(&self, held: &Arc<Content>) -> Option<Arc<Content>> {
        let current = self.0.current.load();
        (!Arc::ptr_eq(&current, held)).then(|| Arc::clone(&current))
    }

    /// Whether [`Self::replace`] would take `new`: asked before an edit is committed.
    ///
    /// # Errors
    /// [`ReplaceRefused`].
    pub fn check(&self, new: &Content) -> Result<(), ReplaceRefused> {
        may_follow(&self.snapshot(), new)
    }

    /// Makes `new` the current content. Holders of earlier snapshots are not affected. The ground heights,
    /// which are files and no tables, go over from the current content when `new` has none.
    ///
    /// Reloads come one after the other: the caller sees to that.
    ///
    /// # Errors
    /// [`ReplaceRefused`]; the current content then stays.
    pub fn replace(&self, mut new: Content) -> Result<(), ReplaceRefused> {
        let current = self.snapshot();
        may_follow(&current, &new)?;
        if new.ground.is_empty() {
            new.ground.clone_from(&current.ground);
        }
        // Kept before the swap, so that no instance can be the last to hold it.
        self.0.retired().push(current);
        self.0.current.store(Arc::new(new));
        self.free_retired();
        Ok(())
    }

    /// Frees the replaced contents nobody holds any more; how many are still held. Takes as long as
    /// dropping them, so never in a tick.
    pub fn free_retired(&self) -> usize {
        let mut retired = self.0.retired();
        let (held, free): (Vec<_>, Vec<_>) = retired
            .drain(..)
            .partition(|content| Arc::strong_count(content) > 1);
        let still_held = held.len();
        *retired = held;
        drop(retired);
        drop(free);
        still_held
    }
}

/// Whether `new` may follow `current` in a running server.
fn may_follow(current: &Content, new: &Content) -> Result<(), ReplaceRefused> {
    if new.build != current.build {
        return Err(ReplaceRefused::Build {
            new: new.build.clone(),
            current: current.build.clone(),
        });
    }
    let ids = |content: &Content| {
        [
            (
                "item",
                content.items.iter().map(|d| d.item.item_id.0).collect(),
            ),
            (
                "magic",
                content.magic.defs().map(|d| d.base.magic_id.0).collect(),
            ),
            ("npc_template", content.npcs.ids().map(|id| id.0).collect()),
            (
                "npc_stat",
                content.npc_stats.ids().map(|id| id.0).collect::<Vec<i32>>(),
            ),
        ]
    };
    for ((table, old), (_, kept)) in ids(current).into_iter().zip(ids(new)) {
        let kept: std::collections::HashSet<i32> = kept.into_iter().collect();
        let gone: Vec<i32> = old.into_iter().filter(|id| !kept.contains(id)).collect();
        if let Some(first) = gone.iter().min() {
            return Err(ReplaceRefused::Missing {
                table,
                first: *first,
                count: gone.len(),
            });
        }
    }
    if new.cash_shop != current.cash_shop {
        return Err(ReplaceRefused::CashShop);
    }
    Ok(())
}

impl fmt::Debug for ContentHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContentHandle")
            .field("build", &self.0.current.load().build)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ContentBuilder;
    use crate::{Item, ItemDef};
    use ro_util::ItemId;

    fn item(id: i32) -> Item {
        Item {
            item_id: ItemId(id),
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 0,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable: 0,
        }
    }

    fn content(build: &str, items: &[i32]) -> Content {
        let mut builder = ContentBuilder::new(ClientBuild::new(build).unwrap());
        for id in items {
            builder = builder.item_def(ItemDef::from_item(item(*id)));
        }
        builder.build().unwrap()
    }

    #[test]
    fn a_handle_tells_only_of_a_change() {
        let handle = ContentHandle::new(content("2026-12-04", &[1]));
        let held = handle.snapshot();
        assert!(handle.newer_than(&held).is_none());
        handle.clone().replace(content("2026-12-04", &[1])).unwrap();
        let new = handle
            .newer_than(&held)
            .expect("a clone is the same handle");
        assert!(!Arc::ptr_eq(&held, &new));
        assert!(handle.newer_than(&new).is_none());
    }

    #[test]
    fn a_content_that_lost_something_is_refused_and_the_current_one_stays() {
        let handle = ContentHandle::new(content("2026-12-04", &[1, 2, 3]));
        let held = handle.snapshot();
        assert_eq!(
            handle.replace(content("2026-12-04", &[1])),
            Err(ReplaceRefused::Missing {
                table: "item",
                first: 2,
                count: 2
            })
        );
        assert!(matches!(
            handle.replace(content("2026-12-17", &[1, 2, 3])),
            Err(ReplaceRefused::Build { .. })
        ));
        assert!(handle.newer_than(&held).is_none());
        handle
            .replace(content("2026-12-04", &[1, 2, 3, 4]))
            .unwrap();
    }

    #[test]
    fn the_old_content_is_freed_by_the_reload_and_not_by_its_last_holder() {
        let handle = ContentHandle::new(content("2026-12-04", &[1]));
        let held = handle.snapshot();
        let old = Arc::downgrade(&held);
        handle.replace(content("2026-12-04", &[1])).unwrap();
        assert_eq!(handle.free_retired(), 1, "an instance still holds it");
        drop(held);
        assert!(old.upgrade().is_some(), "the holder freed nothing");
        assert_eq!(handle.free_retired(), 0);
        assert!(old.upgrade().is_none());
    }
}
