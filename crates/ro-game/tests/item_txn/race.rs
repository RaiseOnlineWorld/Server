//! The Collection Race Plus counts used-up items (K391 (1)): every carried-out Consume transaction is told to the
//! event service with the item and the pieces, both the use of a cast's item kept in memory (a potion, an arrow) and a
//! Consume written behind (a planned use). A refused use, an item the race does not watch and a race that is not
//! running count nothing.

use super::*;
use ro_game::event::collection_race::progress::RaceEvent;
use ro_game::event::collection_race::race::RaceWatch;
use ro_game::event::message::{EventInput, EventReport, EventReporter, RaceReport};
use std::collections::BTreeSet;
use tokio::sync::mpsc::UnboundedReceiver;

impl World {
    /// Connects the instance to an event service and tells it that a race counting the uses of `items` runs; the
    /// service's end is returned.
    fn race_watching(&mut self, items: &[ItemId]) -> UnboundedReceiver<EventReport> {
        let (service, heard) = EventReporter::channel();
        let watch = RaceWatch {
            items: items.iter().copied().collect::<BTreeSet<_>>(),
            ..RaceWatch::default()
        };
        self.tx
            .try_send(InstanceInput::Event(EventInput::Connect(service)))
            .expect("the instance's inbound queue takes the service");
        self.tx
            .try_send(InstanceInput::Event(EventInput::Race(Some(Arc::new(
                watch,
            )))))
            .expect("the instance's inbound queue takes the race");
        self.tick();
        heard
    }
}

/// The used-up items the instance reported so far: (character, item, pieces, party size).
fn used_up(heard: &mut UnboundedReceiver<EventReport>) -> Vec<(CharacterId, ItemId, u32, usize)> {
    std::iter::from_fn(|| heard.try_recv().ok())
        .filter_map(|report| match report {
            EventReport::Race(RaceReport::Did(deeds)) => Some(deeds),
            _ => None,
        })
        .flatten()
        .filter_map(|deed| match deed.event {
            RaceEvent::Consume(item, pieces) => {
                Some((deed.character, item, pieces, deed.party_size))
            }
            _ => None,
        })
        .collect()
}

/// A potion's use kept in memory counts its pieces once, the next tick.
#[test]
fn a_use_kept_in_memory_counts_its_pieces() {
    let mut w = world();
    let mut heard = w.race_watching(&[POTION]);
    assert!(used_up(&mut heard).is_empty(), "nothing used yet");
    w.land_item(POTION, 2, Some(inv(0)));
    w.land_item(POTION, 1, None);
    w.no_job();
    assert_eq!(w.state(), (100, vec![(0, 1, 37), (1, 2, 1)]));
    w.tick();
    assert_eq!(
        used_up(&mut heard),
        [(HERO, POTION, 2, 1), (HERO, POTION, 1, 1)]
    );
    w.tick();
    assert!(used_up(&mut heard).is_empty(), "told once");
}

/// A use the stack cannot pay changes nothing and counts nothing.
#[test]
fn a_refused_use_counts_nothing() {
    let mut w = world();
    let mut heard = w.race_watching(&[POTION]);
    w.land_item(POTION, 41, Some(inv(0)));
    assert_eq!(w.state(), (100, vec![(0, 1, 40), (1, 2, 1)]));
    w.tick();
    assert!(used_up(&mut heard).is_empty());
}

/// A Consume written behind (a planned use of the stack) counts when it is carried out, before its commit.
#[test]
fn a_consume_written_behind_counts_its_pieces() {
    let mut w = world();
    let mut heard = w.race_watching(&[POTION]);
    w.start(TxnAction::Use {
        at: inv(0),
        count: 3,
    });
    let job = w.next_job();
    assert!(
        !job.record.ops.is_empty(),
        "the use is queued for its write"
    );
    assert_eq!(w.state(), (100, vec![(0, 1, 37), (1, 2, 1)]));
    w.tick();
    assert_eq!(used_up(&mut heard), [(HERO, POTION, 3, 1)]);
}

/// An item the race does not watch, and any use while no race runs, count nothing.
#[test]
fn an_item_the_race_does_not_watch_counts_nothing() {
    let mut w = world();
    let mut heard = w.race_watching(&[SWORD]);
    w.land_item(POTION, 1, Some(inv(0)));
    w.tick();
    assert!(used_up(&mut heard).is_empty());
    w.tx.try_send(InstanceInput::Event(EventInput::Race(None)))
        .expect("the instance's inbound queue takes the race's end");
    w.tick();
    w.land_item(POTION, 1, Some(inv(0)));
    w.tick();
    assert!(used_up(&mut heard).is_empty());
    assert_eq!(w.state(), (100, vec![(0, 1, 38), (1, 2, 1)]));
}
