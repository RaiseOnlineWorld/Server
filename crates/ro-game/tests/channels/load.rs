//! Channels opened and closed by load (Phase 8 Task 25, G-P8-17, K113 Q3): World is given Dorion's pool
//! (channels 1 to 3) and a fake starter; the instances are fake, the clock is World's injected one.
//! The thresholds are `ro_game::channel_load`'s: 80 % of the seats (5 seats: the fourth player) and ten
//! minutes empty, both guessed.
//! Login names have at least three characters, as every account's must (`ro_db::valid_login_name`).

use super::*;
use ro_game::channel_load::{ChannelPools, EMPTY_FOR};
use ro_game::instance::{ChannelStartError, ChannelStarter, InstanceClosed};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// The first instance id the fake starter gives; the boot's channels of these tests are 1 and 2.
const FIRST_STARTED: u32 = 10;

/// A started channel: its key and its fake instance's queue.
type Started = (ChannelKey, mpsc::Receiver<InstanceInput>);

/// Starts fake instances with `seats` seats. It tells `calls` when World asks, then waits for the gate if
/// it has one, then tells `started` what it started.
struct FakeStarter {
    seats: u32,
    next_id: AtomicU32,
    calls: mpsc::UnboundedSender<ChannelKey>,
    gate: Option<Mutex<std::sync::mpsc::Receiver<()>>>,
    started: mpsc::UnboundedSender<Started>,
}

impl ChannelStarter for FakeStarter {
    fn start(&self, key: ChannelKey) -> Result<ChannelOpen, ChannelStartError> {
        self.calls.send(key).unwrap();
        if let Some(gate) = &self.gate {
            // A dropped gate (the test ended) lets it go on.
            let _ = gate.lock().unwrap().recv();
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel(QUEUE);
        let mut open = ChannelOpen::new(
            key,
            "Dorion",
            EndpointId(u32::from(key.channel.get())),
            InstanceHandle {
                id: InstanceId(id),
                tx,
            },
        )
        .unwrap();
        open.capacity = Some(self.seats);
        let _ = self.started.send((key, rx));
        Ok(open)
    }
}

/// The test's ends of a [`FakeStarter`].
struct Starts {
    calls: mpsc::UnboundedReceiver<ChannelKey>,
    started: mpsc::UnboundedReceiver<Started>,
    /// Lets a gated start go on.
    gate: Option<std::sync::mpsc::Sender<()>>,
}

impl Starts {
    /// The next channel World asks to start.
    async fn next_call(&mut self) -> ChannelKey {
        match tokio::time::timeout(Duration::from_secs(5), self.calls.recv()).await {
            Ok(Some(key)) => key,
            other => panic!("expected a start, got {other:?}"),
        }
    }

    /// Asserts World asks for no start within [`QUIET`].
    async fn no_call(&mut self) {
        if let Ok(Some(key)) = tokio::time::timeout(QUIET, self.calls.recv()).await {
            panic!("expected no start, got one of {key:?}");
        }
    }

    /// The next started channel.
    async fn next_started(&mut self) -> Started {
        match tokio::time::timeout(Duration::from_secs(5), self.started.recv()).await {
            Ok(Some(started)) => started,
            other => panic!("expected a started channel, got {other:?}"),
        }
    }
}

impl Fixture {
    /// World manages Dorion's channels 1 to 3; started channels get `seats` seats.
    async fn manage(&self, seats: u32, gated: bool) -> Starts {
        let dorion = BTreeMap::from([(DORION, vec![ch(1), ch(2), ch(3)])]);
        self.manage_zones(dorion, seats, gated).await
    }

    /// World manages the channels of `zones` and opens a crashed channel of any zone with a fake starter whose
    /// channels get `seats` seats.
    async fn manage_zones(
        &self,
        zones: BTreeMap<ZoneId, Vec<ChannelNo>>,
        seats: u32,
        gated: bool,
    ) -> Starts {
        let (calls_tx, calls) = mpsc::unbounded_channel();
        let (started_tx, started) = mpsc::unbounded_channel();
        let (gate_tx, gate_rx) = std::sync::mpsc::channel();
        let starter = FakeStarter {
            seats,
            next_id: AtomicU32::new(FIRST_STARTED),
            calls: calls_tx,
            gate: gated.then(|| Mutex::new(gate_rx)),
            started: started_tx,
        };
        let pools = ChannelPools {
            zones,
            starter: Arc::new(starter),
        };
        self.world.manage_channels(pools).await.unwrap();
        Starts {
            calls,
            started,
            gate: gated.then_some(gate_tx),
        }
    }

    /// The open channels as (instance, channel), in channel order.
    async fn open_channels(&self) -> Vec<(u32, u32)> {
        self.world
            .overview()
            .await
            .unwrap()
            .instances
            .iter()
            .map(|i| (i.instance_id, i.channel))
            .collect()
    }

    /// Waits until channel `n` is open.
    async fn wait_open(&self, n: u32) {
        for _ in 0..250 {
            if self.open_channels().await.iter().any(|(_, c)| *c == n) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("channel {n} did not open: {:?}", self.open_channels().await);
    }

    /// Waits until the open channels are `want` (instance, channel).
    async fn wait_channels(&self, want: &[(u32, u32)]) {
        for _ in 0..250 {
            if self.open_channels().await == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("expected {want:?}, open: {:?}", self.open_channels().await);
    }

    /// Instance `id` ends, by a panic or not; `culprit` is the character whose work the panic interrupted.
    async fn ended(&self, id: u32, panicked: bool, culprit: Option<CharacterId>) {
        self.closed
            .send(InstanceClosed {
                id: InstanceId(id),
                panicked,
                culprit,
            })
            .await
            .unwrap();
    }

    /// Moves World's clock on by `seconds` and lets it look at the load.
    async fn after(&self, seconds: u64) {
        self.clock.advance(Duration::from_secs(seconds));
        self.world.review_channels().await.unwrap();
    }

    /// The channel each of `logins` is placed on.
    async fn place(&self, logins: &[&str]) -> Vec<u16> {
        let mut picked = Vec::new();
        for login in logins {
            picked.push(self.select(login).await.unwrap().channel.get());
        }
        picked
    }
}

/// Whether the instance is told to stop within [`QUIET`]; channel lists before it are skipped.
async fn stops(rx: &mut mpsc::Receiver<InstanceInput>) -> bool {
    loop {
        match tokio::time::timeout(QUIET, rx.recv()).await {
            Ok(Some(InstanceInput::Shutdown)) => return true,
            Ok(Some(InstanceInput::ChannelList(_))) => {}
            Ok(Some(other)) => panic!("expected a stop or nothing, got {other:?}"),
            Ok(None) | Err(_) => return false,
        }
    }
}

#[tokio::test]
async fn a_new_channel_opens_before_the_old_ones_are_full() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(5)).await;
    let mut starts = f.manage(5, false).await;
    // 3 of 5 seats: below the limit, nothing starts (vacuum guard).
    assert_eq!(f.place(&["Ada1", "Ada2", "Ada3"]).await, [1, 1, 1]);
    starts.no_call().await;
    // The fourth player takes 4 of 5 seats, 80 %: channel 2 starts while channel 1 still has a seat.
    assert_eq!(f.place(&["Ada4"]).await, [1]);
    assert_eq!(starts.next_call().await, key(2));
    let (started, _ch2) = starts.next_started().await;
    assert_eq!(started, key(2));
    f.wait_open(2).await;
    assert_eq!(f.open_channels().await, [(1, 1), (FIRST_STARTED, 2)]);
    // Fill-first: the last seat of channel 1, then channel 2.
    assert_eq!(f.place(&["Ada5", "Ada6"]).await, [1, 2]);
    // Channel 2 has 1 of 5: nothing more starts.
    starts.no_call().await;
}

#[tokio::test]
async fn two_joins_at_the_limit_open_one_channel() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(5)).await;
    let mut starts = f.manage(5, true).await;
    assert_eq!(
        f.place(&["Ben1", "Ben2", "Ben3", "Ben4"]).await,
        [1, 1, 1, 1]
    );
    assert_eq!(starts.next_call().await, key(2));
    // Channel 2 is still being started when the next player takes the last seat of channel 1: every
    // open channel is full now, but the one on its way counts as free, so no third one starts.
    assert_eq!(f.place(&["Ben5"]).await, [1]);
    starts.no_call().await;
    starts.gate.take().unwrap().send(()).unwrap();
    let _ch2 = starts.next_started().await;
    f.wait_open(2).await;
    assert_eq!(f.open_channels().await, [(1, 1), (FIRST_STARTED, 2)]);
    starts.no_call().await;
}

#[tokio::test]
async fn an_empty_channel_closes_after_its_wait() {
    assert_eq!(EMPTY_FOR, Duration::from_secs(600));
    let f = fixture(10);
    let mut ch1 = f.open(1, 1, None).await;
    let mut ch2 = f.open(2, 2, None).await;
    assert_eq!(next_list(&mut ch1).await.len(), 2, "channel 2 opened");
    let _starts = f.manage(10, false).await;
    // One second short of the wait: it stays (vacuum guard).
    f.after(599).await;
    assert_eq!(f.open_channels().await, [(1, 1), (2, 2)]);
    assert!(!stops(&mut ch2).await, "channel 2 stops too early");
    f.after(1).await;
    assert_eq!(f.open_channels().await, [(1, 1)]);
    assert!(stops(&mut ch2).await, "the closed channel's instance stops");
    // Channel 1 is told that the list has one channel left, and keeps running.
    let list = next_list(&mut ch1).await;
    assert_eq!(numbers(&list), [(1, 7000, "Dorion 1")]);
    assert!(!stops(&mut ch1).await);
    // Nobody is placed on the closed channel.
    assert_eq!(f.place(&["Cem1"]).await, [1]);
}

#[tokio::test]
async fn the_first_channel_never_closes() {
    let f = fixture(10);
    let mut ch1 = f.open(1, 1, None).await;
    let mut ch2 = f.open(2, 2, None).await;
    let _starts = f.manage(10, false).await;
    f.after(9_000).await;
    // The wait is over for both: channel 2 closes (vacuum guard), channel 1 stays.
    assert!(stops(&mut ch2).await);
    f.after(9_000).await;
    assert_eq!(f.open_channels().await, [(1, 1)]);
    assert!(!stops(&mut ch1).await, "the first channel stops");
}

#[tokio::test]
async fn a_player_who_returns_to_a_closed_channel_is_placed_by_fill_first() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    let mut starts = f.manage(10, false).await;
    // While channel 2 is open, a character last seen there returns to it (K127, vacuum guard).
    assert_eq!(f.select_stored("Kaan", 2).await.unwrap().channel.get(), 2);
    // Its seat holds channel 2 until the ticket ends (60 s); the wait counts from then.
    f.after(600).await;
    assert_eq!(f.open_channels().await, [(1, 1), (2, 2)]);
    f.after(600).await;
    assert_eq!(f.open_channels().await, [(1, 1)]);
    // K121 U-4: its channel is closed, so the next character last seen there goes by fill-first.
    let selection = f.select_stored("Ali", 2).await.unwrap();
    assert_eq!(
        (
            selection.channel,
            selection.instance,
            selection.zone_endpoint
        ),
        (ChannelNo::FIRST, InstanceId(1), EndpointId(1))
    );
    // One player on channel 1 opens nothing.
    starts.no_call().await;
}

/// A channel closed by load and needed again is started anew by the starter, as a new instance: the
/// starter is the one place a channel's level and monsters are set up, the same as at the boot. That
/// the new instance has its monsters is the server's starter's test, with the plan's name
/// `a_reopened_channel_has_its_monsters`; this one shows that World asks for the start and routes to it.
#[tokio::test]
async fn a_reopened_channel_is_started_anew() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(2)).await;
    let mut ch2 = f.open(2, 2, Some(2)).await;
    let mut starts = f.manage(2, false).await;
    f.after(600).await;
    assert!(stops(&mut ch2).await);
    assert_eq!(f.open_channels().await, [(1, 1)]);
    // 1 of 2 seats is 50 %: nothing (vacuum guard); 2 of 2 starts channel 2 again.
    assert_eq!(f.place(&["Dan1"]).await, [1]);
    starts.no_call().await;
    assert_eq!(f.place(&["Dan2"]).await, [1]);
    assert_eq!(starts.next_call().await, key(2));
    let _new = starts.next_started().await;
    f.wait_open(2).await;
    assert_eq!(f.open_channels().await, [(1, 1), (FIRST_STARTED, 2)]);
    let selection = f.select("Dan3").await.unwrap();
    assert_eq!(
        (selection.channel.get(), selection.instance),
        (2, InstanceId(FIRST_STARTED))
    );
}

/// A start that fails takes the channel out of the pool until the restart: World does not ask again and
/// again, and the zone keeps the channels it has.
#[tokio::test]
async fn a_channel_that_fails_to_start_is_not_asked_for_again() {
    struct Broken(mpsc::UnboundedSender<ChannelKey>);
    impl ChannelStarter for Broken {
        fn start(&self, key: ChannelKey) -> Result<ChannelOpen, ChannelStartError> {
            self.0.send(key).unwrap();
            Err(ChannelStartError::NoRow(key))
        }
    }
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(1)).await;
    let (tx, mut calls) = mpsc::unbounded_channel();
    let pools = ChannelPools {
        zones: BTreeMap::from([(DORION, vec![ch(2), ch(1)])]),
        starter: Arc::new(Broken(tx)),
    };
    f.world.manage_channels(pools).await.unwrap();
    assert_eq!(f.place(&["Eda1"]).await, [1]);
    let first = tokio::time::timeout(Duration::from_secs(5), calls.recv()).await;
    assert_eq!(first.unwrap(), Some(key(2)));
    f.world.review_channels().await.unwrap();
    f.world.review_channels().await.unwrap();
    assert!(
        tokio::time::timeout(QUIET, calls.recv()).await.is_err(),
        "channel 2 was asked for again"
    );
    assert_eq!(f.open_channels().await, [(1, 1)]);
}

/// When the server stops, World hands over the instances of the channels it opened by load with the rooms'
/// (the boot's own channels are the caller's), and no channel opens by load any more.
#[tokio::test]
async fn the_stop_hands_over_the_channels_opened_by_load() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, Some(5)).await;
    let mut starts = f.manage(5, false).await;
    assert_eq!(
        f.place(&["Fay1", "Fay2", "Fay3", "Fay4"]).await,
        [1, 1, 1, 1]
    );
    assert_eq!(starts.next_call().await, key(2));
    let _ch2 = starts.next_started().await;
    f.wait_open(2).await;
    let handed: Vec<InstanceId> = f
        .world
        .stop_rooms()
        .await
        .unwrap()
        .iter()
        .map(|handle| handle.id)
        .collect();
    assert_eq!(handed, [InstanceId(FIRST_STARTED)]);
    // Channel 2 reaches 4 of 5 seats, which opened channel 3 before the stop (vacuum guard above); now
    // nothing starts.
    assert_eq!(
        f.place(&["Fay5", "Fay6", "Fay7", "Fay8", "Fay9"]).await,
        [1, 2, 2, 2, 2]
    );
    starts.no_call().await;
    assert_eq!(f.open_channels().await, [(1, 1), (FIRST_STARTED, 2)]);
}

/// K274 (3), G-P8-24: a channel whose instance panicked opens again by itself, as a new instance, in a zone
/// whose channels open by load and in one whose channels the boot opened; the other channel is not touched.
/// A channel that stopped on request is not opened again (vacuum guard).
#[tokio::test]
async fn a_crashed_channel_opens_again_by_itself() {
    let pooled = BTreeMap::from([(DORION, vec![ch(1), ch(2), ch(3)])]);
    for zones in [BTreeMap::new(), pooled] {
        let is_pooled = !zones.is_empty();
        let f = fixture(10);
        let mut ch1 = f.open(1, 1, None).await;
        let _ch2 = f.open(2, 2, None).await;
        let mut starts = f.manage_zones(zones, 10, false).await;
        starts.no_call().await;
        f.ended(2, true, None).await;
        assert_eq!(starts.next_call().await, key(2), "pooled: {is_pooled}");
        let _new = starts.next_started().await;
        f.wait_channels(&[(1, 1), (FIRST_STARTED, 2)]).await;
        assert!(!stops(&mut ch1).await, "the other channel stops");
        // A character last seen on the crashed channel comes back to it, now the new instance.
        let selection = f
            .select_stored(&format!("Gul{is_pooled}"), 2)
            .await
            .unwrap();
        assert_eq!(
            (selection.channel.get(), selection.instance),
            (2, InstanceId(FIRST_STARTED))
        );
        // Stopped on request: closed, and nothing starts.
        f.ended(FIRST_STARTED, false, None).await;
        f.wait_channels(&[(1, 1)]).await;
        starts.no_call().await;
    }
}

/// The brake of K274 (3): a channel that crashes again with nobody to blame (a bad row, a timer) stays closed
/// until the restart instead of starting and crashing in a loop (guessed: `HELD_AFTER_PANICS` within
/// `PANIC_WINDOW`, the numbers of the held-back rule); one crash after the window opens it again.
#[tokio::test]
async fn a_channel_that_keeps_crashing_with_nobody_to_blame_stays_closed() {
    use ro_game::world::{HELD_AFTER_PANICS, PANIC_WINDOW};
    assert_eq!(HELD_AFTER_PANICS, 2);
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    let mut starts = f.manage_zones(BTreeMap::new(), 10, false).await;
    // Two crashes a window apart: each opens it again (vacuum guard).
    f.ended(2, true, None).await;
    assert_eq!(starts.next_call().await, key(2));
    let _first = starts.next_started().await;
    f.wait_channels(&[(1, 1), (FIRST_STARTED, 2)]).await;
    f.clock.advance(PANIC_WINDOW);
    f.ended(FIRST_STARTED, true, None).await;
    assert_eq!(starts.next_call().await, key(2));
    let _second = starts.next_started().await;
    let second = FIRST_STARTED + 1;
    f.wait_channels(&[(1, 1), (second, 2)]).await;
    // The second crash within the window: closed for good.
    f.clock.advance(Duration::from_secs(1));
    f.ended(second, true, None).await;
    f.wait_channels(&[(1, 1)]).await;
    starts.no_call().await;
    assert_eq!(f.select_stored("Hale", 2).await.unwrap().channel.get(), 1);
}

/// The held-back rule is the brake when a character's work breaks the channel: the channel opens again
/// after each crash, and the character that broke it twice cannot enter (Phase 8 Task 11).
#[tokio::test]
async fn a_character_that_crashes_a_channel_twice_is_held_back_and_the_channel_opens() {
    let f = fixture(10);
    let _ch1 = f.open(1, 1, None).await;
    let _ch2 = f.open(2, 2, None).await;
    let mut starts = f.manage_zones(BTreeMap::new(), 10, false).await;
    let (account, session, culprit) = f.player("Ilke").await;
    f.ended(2, true, Some(culprit)).await;
    assert_eq!(starts.next_call().await, key(2));
    let _first = starts.next_started().await;
    f.wait_channels(&[(1, 1), (FIRST_STARTED, 2)]).await;
    // One crash holds nobody back (vacuum guard).
    assert!(f.world.held_characters().await.unwrap().is_empty());
    f.ended(FIRST_STARTED, true, Some(culprit)).await;
    assert_eq!(starts.next_call().await, key(2));
    let _second = starts.next_started().await;
    f.wait_channels(&[(1, 1), (FIRST_STARTED + 1, 2)]).await;
    assert_eq!(f.world.held_characters().await.unwrap(), [culprit]);
    let refused = f.world.select(account.id, &session, culprit).await;
    assert!(
        matches!(refused, Err(WorldError::HeldBack(c)) if c == culprit),
        "{refused:?}"
    );
}
