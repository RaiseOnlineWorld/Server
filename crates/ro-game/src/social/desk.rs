//! Which objects of an owner are busy: pure data ([`super::actor`] drives it).
//!
//! - A step holds its objects from its start to its end. A command that needs a held one waits, and
//!   commands for one object run in the order they came. A command is judged only when it runs, so it is
//!   judged on what the one before it left.
//! - A frozen object (its rows are read again) refuses at once: nobody knows how long the database takes.
//! - A character has one step or one waiting command at a time, so nobody fills the line alone.
//! - A command that needs no object is judged at once, whatever else its character has: it only asks, or
//!   leaves a word for later.

use std::collections::{BTreeSet, HashMap, VecDeque};

use ro_util::CharacterId;

use super::{RequestId, SocialRefusal};

/// A command that waits for its objects.
#[derive(Debug)]
pub(super) struct Waiting<K, C> {
    pub by: CharacterId,
    pub keys: Vec<K>,
    pub command: C,
}

/// A running step.
#[derive(Debug)]
struct Held<K> {
    by: CharacterId,
    keys: Vec<K>,
}

/// What to do with a command.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Admitted<C> {
    /// Its objects are free: run it now.
    Run(C),
    /// It waits in the desk.
    Waits,
    /// It is refused.
    Refused(C, SocialRefusal),
}

#[derive(Debug)]
pub(super) struct Desk<K, C> {
    last: u64,
    running: HashMap<RequestId, Held<K>>,
    frozen: BTreeSet<K>,
    waiting: VecDeque<Waiting<K, C>>,
    limit: usize,
}

impl<K: Copy + Ord, C> Desk<K, C> {
    /// A desk where at most `limit` commands wait.
    pub fn new(limit: usize) -> Self {
        Self {
            last: 0,
            running: HashMap::new(),
            frozen: BTreeSet::new(),
            waiting: VecDeque::new(),
            limit,
        }
    }

    /// `command` of `by` needs `keys`.
    pub fn admit(&mut self, by: CharacterId, keys: Vec<K>, command: C) -> Admitted<C> {
        if keys.iter().any(|key| self.frozen.contains(key)) {
            return Admitted::Refused(command, SocialRefusal::BeingChecked);
        }
        if keys.is_empty() {
            return Admitted::Run(command);
        }
        let in_line = self.running.values().any(|held| held.by == by)
            || self.waiting.iter().any(|waiting| waiting.by == by);
        if in_line {
            return Admitted::Refused(command, SocialRefusal::Busy);
        }
        let taken = self.held().chain(self.waiting.iter().flat_map(|w| &w.keys));
        if !shares(taken, &keys) {
            return Admitted::Run(command);
        }
        if self.waiting.len() >= self.limit {
            return Admitted::Refused(command, SocialRefusal::Busy);
        }
        self.waiting.push_back(Waiting { by, keys, command });
        Admitted::Waits
    }

    /// A step of `by` starts and holds `keys`.
    pub fn start(&mut self, by: CharacterId, keys: Vec<K>) -> RequestId {
        self.last = self.last.saturating_add(1);
        let request = RequestId(self.last);
        self.running.insert(request, Held { by, keys });
        request
    }

    /// The step `request` ended; its objects, `None` when it is unknown or has ended.
    pub fn end(&mut self, request: RequestId) -> Option<Vec<K>> {
        self.running.remove(&request).map(|held| held.keys)
    }

    /// `keys` are read again. The commands that wait for one of them come back to be refused.
    pub fn freeze(&mut self, keys: &[K]) -> Vec<Waiting<K, C>> {
        self.frozen.extend(keys);
        let (out, stay) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|waiting| shares(waiting.keys.iter(), keys));
        self.waiting = stay;
        Vec::from(out)
    }

    /// `key` was read again.
    pub fn thaw(&mut self, key: K) {
        self.frozen.remove(&key);
    }

    /// The oldest waiting command whose objects are free and wanted by no older one.
    pub fn ready(&mut self) -> Option<Waiting<K, C>> {
        let mut taken: BTreeSet<K> = self.held().copied().collect();
        let index = self.waiting.iter().position(|waiting| {
            let free = !waiting.keys.iter().any(|key| taken.contains(key));
            taken.extend(&waiting.keys);
            free
        })?;
        self.waiting.remove(index)
    }

    /// Every waiting command, to be refused.
    pub fn clear(&mut self) -> VecDeque<Waiting<K, C>> {
        std::mem::take(&mut self.waiting)
    }

    /// Whether no step runs.
    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
    }

    fn held(&self) -> impl Iterator<Item = &K> {
        self.running.values().flat_map(|held| &held.keys)
    }
}

fn shares<'a, K: PartialEq + 'a>(mut some: impl Iterator<Item = &'a K>, keys: &[K]) -> bool {
    some.any(|key| keys.contains(key))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    const A: CharacterId = CharacterId(1);
    const B: CharacterId = CharacterId(2);
    const C: CharacterId = CharacterId(3);
    const D: CharacterId = CharacterId(4);

    fn desk() -> Desk<u32, &'static str> {
        Desk::new(2)
    }

    #[test]
    fn commands_for_one_object_run_one_after_the_other() {
        let mut desk = desk();
        assert_eq!(desk.admit(A, vec![7], "a"), Admitted::Run("a"));
        let step = desk.start(A, vec![7]);
        assert_eq!(desk.admit(B, vec![7], "b"), Admitted::Waits);
        assert_eq!(desk.admit(C, vec![7, 8], "c"), Admitted::Waits);
        // An object an older command waits for is not taken from under it.
        assert_eq!(
            desk.admit(D, vec![8], "d"),
            Admitted::Refused("d", SocialRefusal::Busy),
            "two wait already"
        );
        assert_eq!(desk.admit(D, vec![9], "d"), Admitted::Run("d"));
        assert!(desk.ready().is_none(), "7 is held");
        assert_eq!(desk.end(step), Some(vec![7]));
        assert_eq!(desk.end(step), None, "a step ends once");
        assert_eq!(desk.ready().unwrap().command, "b");
        assert_eq!(desk.ready().unwrap().command, "c");
        assert!(desk.ready().is_none() && desk.is_idle());
    }

    #[test]
    fn a_character_has_one_place_in_the_line() {
        let mut desk = desk();
        desk.start(A, vec![7]);
        assert_eq!(
            desk.admit(A, vec![9], "second"),
            Admitted::Refused("second", SocialRefusal::Busy)
        );
        // Asking holds nothing.
        assert_eq!(desk.admit(A, vec![], "asks"), Admitted::Run("asks"));
        assert_eq!(desk.admit(B, vec![7], "b"), Admitted::Waits);
        assert_eq!(
            desk.admit(B, vec![9], "second"),
            Admitted::Refused("second", SocialRefusal::Busy)
        );
    }

    #[test]
    fn a_frozen_object_refuses_until_it_was_read() {
        let mut desk = desk();
        let step = desk.start(A, vec![7]);
        assert_eq!(desk.admit(B, vec![7], "b"), Admitted::Waits);
        let keys = desk.end(step).unwrap();
        let refused: Vec<_> = desk.freeze(&keys).into_iter().map(|w| w.by).collect();
        assert_eq!(refused, [B]);
        assert_eq!(
            desk.admit(C, vec![7], "c"),
            Admitted::Refused("c", SocialRefusal::BeingChecked)
        );
        assert_eq!(desk.admit(C, vec![8], "c"), Admitted::Run("c"));
        desk.thaw(7);
        assert_eq!(desk.admit(C, vec![7], "c"), Admitted::Run("c"));
    }
}
