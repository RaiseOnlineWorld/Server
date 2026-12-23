//! The drop caps' round trip with World (R-ARCH-3; fix round 1 of Task 30's review, I-2), with the
//! harness's real World and a second, fake instance registered in it: the reporting instance's
//! pending item clears on World's answer to its own increment only; another instance hears the
//! counts; a channel opened later starts from them; World counts no drop past the cap; a report
//! that does not reach World clears the pending item where it was made.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ro_content::DropLimit;
use ro_game::instance::{DropLimitPort, InstanceHandle, InstanceId, InstanceInput};
use ro_game::loot::DropLimitIncrement;
use ro_game::loot::limits::{DropCounts, DropLimitCounters};
use ro_game::world::{ChannelKey, ChannelNo, ChannelOpen, WorldDropLimits};
use tokio::sync::mpsc;

use super::flow::kill;
use super::{POTION, content, harness};
use crate::remote::Harness;
use crate::zone_join::{DORION, ENDPOINT};

/// The potion's cap row: at most `maximum` drops.
fn cap(maximum: u32) -> DropLimit {
    DropLimit {
        maximum_drop: maximum,
        reset_minutes: 1,
        rune_maximum_drop: 0,
        rune_reset_minutes: 1,
    }
}

/// A port that keeps the reports and answers `queued`.
#[derive(Debug)]
struct HeldPort {
    queued: bool,
    reports: Mutex<Vec<(InstanceId, DropLimitIncrement)>>,
}

impl HeldPort {
    fn new(queued: bool) -> Arc<Self> {
        Arc::new(Self {
            queued,
            reports: Mutex::new(Vec::new()),
        })
    }
}

impl DropLimitPort for HeldPort {
    fn report(&self, from: InstanceId, increment: DropLimitIncrement) -> bool {
        self.reports.lock().unwrap().push((from, increment));
        self.queued
    }
}

/// Registers a fake instance `id` of Dorion (channel `id`) in the harness's World.
async fn fake_instance(h: &Harness, id: u32) -> mpsc::Receiver<InstanceInput> {
    let (tx, rx) = mpsc::channel(64);
    h.world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::new(u16::try_from(id).unwrap()).unwrap()),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(id),
                    tx,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    rx
}

/// The next drop-cap counts `rx` hears (other inputs, such as channel lists, are skipped).
async fn next_counts(rx: &mut mpsc::Receiver<InstanceInput>) -> (DropCounts, bool) {
    loop {
        let input = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("World answers")
            .expect("the queue is open");
        if let InstanceInput::DropLimitCounts { item, counts, own } = input {
            assert_eq!(item, POTION);
            return (counts, own);
        }
    }
}

/// Lets World handle what is queued and the instance take what World sent.
async fn settle(h: &mut Harness) {
    h.world.instances().await.unwrap();
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
    h.tick();
}

fn drops(n: u32) -> DropCounts {
    DropCounts {
        drops: n,
        rune_drops: 0,
    }
}

#[tokio::test]
async fn a_capped_drop_goes_round_world_to_every_instance() {
    let (mut h, npc, _jobs) = harness(content(|b| b.drop_limit(POTION, cap(5)))).await;
    let mut other = fake_instance(&h, 2).await;
    h.instance
        .set_drop_limit_port(Arc::new(WorldDropLimits::new(h.world.clone())));
    kill(&mut h, npc);
    assert_eq!(h.instance.drop_limits().pending(), Some(POTION));
    settle(&mut h).await;
    // The reporting instance: its own answer clears its pending item.
    assert_eq!(h.instance.drop_limits().pending(), None);
    assert_eq!(h.instance.drop_limits().counts(POTION), drops(1));
    // The other instance hears the counts, not as its own.
    assert_eq!(next_counts(&mut other).await, (drops(1), false));
    // A channel opened later starts from World's counts.
    let mut later = fake_instance(&h, 3).await;
    assert_eq!(next_counts(&mut later).await, (drops(1), false));
}

#[tokio::test]
async fn world_counts_no_drop_past_the_cap() {
    let (mut h, _npc, _jobs) = harness(content(|b| b.drop_limit(POTION, cap(1)))).await;
    let mut other = fake_instance(&h, 2).await;
    let increment = DropLimitIncrement {
        item: POTION,
        drops: 1,
        rune_drops: 0,
        item_cap: Some(1),
        rune_cap: None,
    };
    // Two instances admitted the potion before World answered the first (the soft cap, G-P3-125).
    assert!(h.world.report_drop_limit(InstanceId(2), increment));
    assert!(h.world.report_drop_limit(InstanceId(1), increment));
    settle(&mut h).await;
    // Instance 2 hears its own answer and the other's, each at the cap (in either order).
    let mut heard = vec![next_counts(&mut other).await, next_counts(&mut other).await];
    heard.sort_by_key(|(_, own)| *own);
    assert_eq!(heard, [(drops(1), false), (drops(1), true)]);
    assert_eq!(h.instance.drop_limits().counts(POTION), drops(1));
    // The counters alone.
    let mut counters = DropLimitCounters::default();
    assert!(!counters.add(increment).past_cap);
    let past = counters.add(increment);
    assert!(past.past_cap);
    assert_eq!(past.counts, drops(1));
    assert_eq!(counters.snapshot(), [(POTION, drops(1))]);
}

#[tokio::test]
async fn another_instances_answer_leaves_the_pending_item() {
    let (mut h, npc, _jobs) = harness(content(|b| b.drop_limit(POTION, cap(5)))).await;
    let port = HeldPort::new(true);
    h.instance.set_drop_limit_port(port.clone());
    kill(&mut h, npc);
    let reports = port.reports.lock().unwrap().clone();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].0, h.instance.id());
    assert_eq!(reports[0].1.item_cap, Some(5));
    let answer = |counts, own| InstanceInput::DropLimitCounts {
        item: POTION,
        counts,
        own,
    };
    // Another instance's answer: the counts, the pending item stays.
    h.input(answer(drops(3), false));
    assert_eq!(h.instance.drop_limits().pending(), Some(POTION));
    assert_eq!(h.instance.drop_limits().counts(POTION), drops(3));
    // The own answer clears it.
    h.input(answer(drops(4), true));
    assert_eq!(h.instance.drop_limits().pending(), None);
    // An older answer arriving late lowers nothing.
    h.input(answer(drops(2), false));
    assert_eq!(h.instance.drop_limits().counts(POTION), drops(4));
}

#[tokio::test]
async fn a_report_that_does_not_reach_world_clears_the_pending_item_here() {
    let (mut h, npc, _jobs) = harness(content(|b| b.drop_limit(POTION, cap(5)))).await;
    h.instance.set_drop_limit_port(HeldPort::new(false));
    kill(&mut h, npc);
    assert_eq!(h.instance.drop_limits().pending(), None);
    assert_eq!(h.instance.drop_limits().counts(POTION), drops(1));
}
