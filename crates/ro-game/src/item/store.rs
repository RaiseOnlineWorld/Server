//! The filled slots of an [`super::Inventory`].
//!
//! Every change of an item works on a copy of the inventory (planned, checked, applied), the wear of
//! each landed hit included, which makes four copies. Each container's slots are therefore shared
//! between the copies and copied only when one of them changes: a hit copies the worn equipment, not
//! the inventory, the bags and the bank beside it (the bank since Phase 4 Task 8, review M-7; the other
//! containers since Task 9).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Container, Held, SlotRef};

type Slots = BTreeMap<SlotRef, Held>;

/// The filled slots, by container and slot.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Store {
    inventory: Arc<Slots>,
    equipment: Arc<Slots>,
    bag: Arc<Slots>,
    bank: Arc<Slots>,
}

impl Store {
    /// The map that holds the slots of `container`.
    fn map(&self, container: Container) -> &Slots {
        match container {
            Container::Inventory => &self.inventory,
            Container::Equipment => &self.equipment,
            Container::Bag => &self.bag,
            Container::Bank => &self.bank,
        }
    }

    /// [`Self::map`] to change it: copied first when another copy shares it.
    fn map_mut(&mut self, container: Container) -> &mut Slots {
        Arc::make_mut(match container {
            Container::Inventory => &mut self.inventory,
            Container::Equipment => &mut self.equipment,
            Container::Bag => &mut self.bag,
            Container::Bank => &mut self.bank,
        })
    }

    pub(super) fn get(&self, at: &SlotRef) -> Option<&Held> {
        self.map(at.container()).get(at)
    }

    pub(super) fn get_mut(&mut self, at: &SlotRef) -> Option<&mut Held> {
        self.map_mut(at.container()).get_mut(at)
    }

    pub(super) fn contains_key(&self, at: &SlotRef) -> bool {
        self.map(at.container()).contains_key(at)
    }

    pub(super) fn insert(&mut self, at: SlotRef, held: Held) {
        self.map_mut(at.container()).insert(at, held);
    }

    pub(super) fn remove(&mut self, at: &SlotRef) -> Option<Held> {
        self.map_mut(at.container()).remove(at)
    }

    /// Every filled slot, by container and slot: the bank is the last container.
    pub(super) fn iter(&self) -> impl Iterator<Item = (&SlotRef, &Held)> {
        Container::ALL
            .into_iter()
            .flat_map(|container| self.map(container))
    }

    /// The filled slots of `container`, by slot.
    pub(super) fn of(&self, container: Container) -> impl Iterator<Item = (&SlotRef, &Held)> {
        self.map(container).iter()
    }

    pub(super) fn len(&self) -> usize {
        Container::ALL
            .into_iter()
            .fold(0, |sum, c| sum.saturating_add(self.map(c).len()))
    }

    pub(super) fn is_empty(&self) -> bool {
        Container::ALL.into_iter().all(|c| self.map(c).is_empty())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use ro_util::{ItemId, ItemSerial};

    use super::super::ItemInstance;
    use super::*;

    fn at(container: Container, index: u16) -> SlotRef {
        SlotRef::new(container, index).unwrap()
    }

    fn held(serial: i64) -> Held {
        Held {
            instance: ItemInstance::plain(ItemSerial(serial), ItemId(1), 1, 0),
            stack: false,
        }
    }

    /// A change copies the container it is in, and nothing else: the copies go on sharing the others,
    /// and a slot another copy holds stays as it was.
    #[test]
    fn a_copy_shares_every_container_but_the_one_it_changes() {
        let mut store = Store::default();
        for (serial, container) in (1..).zip(Container::ALL) {
            store.insert(at(container, 0), held(serial));
        }
        for changed in Container::ALL {
            let mut copy = store.clone();
            copy.get_mut(&at(changed, 0)).unwrap().instance.duration = 5;
            for container in Container::ALL {
                assert_eq!(
                    std::ptr::eq(store.map(container), copy.map(container)),
                    container != changed,
                    "{container:?} after a change of {changed:?}"
                );
            }
            let kept = store.get(&at(changed, 0)).unwrap();
            assert_eq!(kept.instance.duration, 0, "the other copy stands");
            copy.remove(&at(changed, 0)).unwrap();
            copy.insert(at(changed, 1), held(9));
            assert!(store.contains_key(&at(changed, 0)) && !copy.contains_key(&at(changed, 0)));
            assert_eq!((store.len(), copy.len()), (4, 4));
        }
        assert!(Store::default().is_empty() && !store.is_empty());
    }

    /// The order of the slots is that of their containers: the bank comes last.
    #[test]
    fn every_slot_comes_by_container_and_slot() {
        let mut store = Store::default();
        for (serial, container) in (1..).zip(Container::ALL.into_iter().rev()) {
            store.insert(at(container, 1), held(serial));
            store.insert(at(container, 0), held(serial + 10));
        }
        let order: Vec<SlotRef> = store.iter().map(|(slot, _)| *slot).collect();
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(order, sorted);
        assert_eq!(order.len(), 8);
        for container in Container::ALL {
            let of: Vec<SlotRef> = store.of(container).map(|(slot, _)| *slot).collect();
            assert_eq!(of, [at(container, 0), at(container, 1)]);
        }
    }
}
