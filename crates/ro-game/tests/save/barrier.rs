//! The final save on leave and the handover barrier: logout and return, the barrier across an
//! instance panic, the full persistence queue, the waiting final save, the periodic spread and a
//! failed join.

use super::*;

#[tokio::test(start_paused = true)]
async fn moved_player_logs_out_and_comes_back_at_the_same_position() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();

    let target = Vec3::new(1234.0, -5678.0, 90.0);
    move_to(&mut instance, id, target, 135.0);
    f.clock.advance(Duration::from_secs(5));
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0);

    // The next login waits for the final save, then loads what it wrote.
    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(again.row.position, IVec3::new(1234, -5678, 90));
    assert_eq!(again.row.rotation_yaw, 135.0);
    assert_eq!(again.row.zone_id, DORION.0);
    assert_eq!(again.row.game_total_seconds, 5);
    let logged_out = jiff::Timestamp::from_millisecond(START_MILLIS + 5_000).unwrap();
    assert_eq!(again.row.logged_out_at, Some(logged_out));
    let player = f.player(&again);
    assert_eq!(player.unit.position, target);
    assert_eq!(player.unit.yaw_deg, 135.0);
}

/// Review r2-client-input-2 (official guide F 17072): the materials gathered since the last gathering captcha go with
/// the character from one stay to the next, as the upgrade tally does (K324): a relog, a zone change or a channel change
/// does not start the count again.
#[tokio::test(start_paused = true)]
async fn the_gathering_captcha_count_survives_a_relog() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    assert_eq!(
        admission.gathered_counted, 0,
        "vacuum guard: nothing counted yet"
    );
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    assert!(instance.set_gathered_since_captcha(id, 49));
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0);

    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(again.gathered_counted, 49);
    let id = f.join(&mut instance, &tx, again, &key).await.unwrap();
    assert_eq!(
        instance.gathered_since_captcha(id),
        Some(49),
        "the next stay counts on"
    );
}

#[tokio::test(start_paused = true)]
async fn final_save_is_committed_before_the_next_admission() {
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    let first = f.session(&account).await;
    let admission = f.admit(&account, &first, character).await;
    let id = f.join(&mut instance, &tx, admission, &first).await.unwrap();
    move_to(&mut instance, id, Vec3::new(500.0, 600.0, 700.0), 10.0);

    // The database is slow: the final save waits at the gate.
    f.characters.set_open(false);
    let second = f.session(&account).await;
    // The selection tells the instance to drop the old player (single active session).
    let mut login = f.login_task(&account, &second, character).await;
    tick_until(&mut instance, &f.clock, |i| i.player_count() == 0).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the next admission completed before the final save was committed"
    );

    f.characters.set_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    assert_eq!(admission.row.position, IVec3::new(500, 600, 700));
    assert_eq!(admission.row.rotation_yaw, 10.0);
}

#[tokio::test(start_paused = true)]
async fn an_instance_panic_keeps_the_barrier_until_the_departed_players_final_save() {
    // Review I-1: a player left, its final save waits for the database, then its instance panics.
    // The panic must not open the barrier: the next login waits for the final save's report.
    let f = fixture(common::content());
    let (persist, _writer) = f.writer();
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handle = f
        .spawned(persist, vec![Box::new(PanicWhenArmed(armed.clone()))])
        .await;
    let (account, character) = f.account("Ali").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let (tcp_out, client) = common::connection(f.clock.clone()).await;
    f.clients.lock().unwrap().push(client);
    handle
        .tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key.clone(),
            tcp_out,
        })))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;

    // The database is slow: the logout's final save waits at the gate.
    f.characters.set_open(false);
    handle
        .tx
        .send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    // The instance panics; its supervisor reports the panic to World.
    armed.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(handle.tx.is_closed(), "the instance task ended");

    // A second channel of Dorion takes the next selection (the panicked one left the registry).
    let (channel2, _channel2_inputs) = mpsc::channel(QUEUE);
    f.world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::new(2).unwrap()),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(2),
                    tx: channel2,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, character).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the panic opened the barrier before the final save was committed"
    );
    // The final save commits: its report opens the barrier, and the login loads what it wrote.
    f.characters.set_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    assert_eq!(admission.instance.id, InstanceId(2));
    assert!(
        admission.row.logged_out_at.is_some(),
        "the login loaded the final save"
    );
}

/// A system that, once `armed` is set, uses one piece of the stack in inventory slot 0 of every
/// player (a write-behind Consume: the memory changes at once, the decrement is queued).
struct UseOnce(Arc<std::sync::atomic::AtomicBool>);

impl System for UseOnce {
    fn name(&self) -> &'static str {
        "use_once"
    }

    fn run(&self, instance: &Instance, _: std::time::Instant, out: &mut Vec<Effect>) {
        if !self.0.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let at = ro_game::item::SlotRef::new(Container::Inventory, 0).unwrap();
        for (id, placed) in instance.players() {
            let player = &placed.player;
            let txn = ro_game::item::plan(
                &player.inventory,
                player.gold,
                &instance.content().items,
                &instance.txn_limits(id).unwrap(),
                ro_game::item::TxnRequest {
                    id: ro_game::item::TxnId::DRAFT,
                    character: player.character,
                    action: ro_game::item::TxnAction::Use { at, count: 1 },
                },
            )
            .unwrap();
            out.push(Effect::ItemTxn { player: id, txn });
        }
    }
}

/// Final review B I-1: a player's instance panics while the player's item transaction (a potion
/// used, written behind) still waits for the database. The panic drops the player's leave
/// reporter, but its report waits for a fence queued behind that transaction: the next login loads
/// only after the decrement committed, so it never holds the used potion again.
#[tokio::test(start_paused = true)]
async fn an_instance_panic_keeps_the_barrier_until_the_players_item_writes_are_done() {
    let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(item(POTION, 1, 2))
        .build()
        .unwrap();
    let f = fixture(content);
    let (persist, _writer) = f.writer();
    let used = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handle = f
        .spawned(
            persist,
            vec![
                Box::new(UseOnce(used.clone())),
                Box::new(PanicWhenArmed(armed.clone())),
            ],
        )
        .await;
    let start = StartGrant {
        items: vec![StartItem {
            serial: 7002,
            item_id: POTION,
            container: INVENTORY,
            slot_number: 0,
            amount: 5,
            duration: 0,
            item_flag: 0,
            expiration_hours: None,
        }],
        ..StartGrant::default()
    };
    let (account, character) = f.account_with("Ali", start).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let (tcp_out, client) = common::connection(f.clock.clone()).await;
    f.clients.lock().unwrap().push(client);
    handle
        .tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key.clone(),
            tcp_out,
        })))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;

    // The database is slow for items: the potion's decrement waits at the gate.
    f.characters.set_items_open(false);
    used.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        !used.load(std::sync::atomic::Ordering::SeqCst),
        "vacuum guard: the potion was used"
    );
    // The instance panics with the player inside.
    armed.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(handle.tx.is_closed(), "the instance task ended");

    let (channel2, _channel2_inputs) = mpsc::channel(QUEUE);
    f.world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::new(2).unwrap()),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(2),
                    tx: channel2,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, character).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the panic opened the barrier before the item write was done"
    );
    // The decrement commits: the fence is answered, the barrier opens, the load sees 4 potions.
    f.characters.set_items_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    let potions: i32 = admission
        .items
        .iter()
        .filter(|i| i.item_id == POTION)
        .map(|i| i.amount)
        .sum();
    assert_eq!(potions, 4, "the used potion is gone in the loaded row");
}

#[tokio::test(start_paused = true)]
async fn persist_full_queue_does_not_block_the_tick() {
    let f = fixture(common::content());
    // One job fills the queue; the test plays the writer.
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(1).unwrap());
    let (mut instance, tx) = f.instance(persist.clone()).await;
    let (account, character) = f.account("Ali").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    move_to(&mut instance, id, Vec3::new(1.0, 2.0, 3.0), 0.0);
    persist.try_enqueue(f.blocker(character).await).unwrap();

    // The leave and a shutdown in the same tick: the full queue refuses the final save, the tick
    // returns and the instance keeps the save instead of ending.
    tx.send(leave(character, admitted, LeaveReason::Disconnected))
        .await
        .unwrap();
    tx.send(InstanceInput::Shutdown).await.unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0);
    assert_eq!(instance.unsent_final_saves(), 1);
    assert!(instance.is_stopped());
    assert!(
        !instance.is_finished(),
        "a refused final save keeps the instance"
    );
    instance.tick(f.clock.now());
    assert_eq!(instance.unsent_final_saves(), 1, "never dropped");

    // It is never reported as saved: the next login stays at the barrier.
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, character).await;
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());

    // Room in the queue: the next tick offers the final save again.
    assert!(matches!(jobs.recv().await, Some(PersistJob::Snapshot(_))));
    instance.tick(f.clock.now());
    assert_eq!(instance.unsent_final_saves(), 0);
    assert!(instance.is_finished());
    let Some(PersistJob::FinalSave { snapshot, done }) = jobs.recv().await else {
        panic!("expected the final save");
    };
    assert_eq!(snapshot.id, character);
    assert_eq!(snapshot.position, Vec3::new(1.0, 2.0, 3.0));
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());

    // The writer commits it: World opens the barrier.
    f.characters.inner.save_snapshot(&snapshot).await.unwrap();
    done.send(SaveCommitted::Saved).unwrap();
    let admission = completes(login).await.unwrap().unwrap();
    assert_eq!(admission.row.position, IVec3::new(1, 2, 3));
}

/// Captured log output (a `tracing_subscriber` writer).
#[derive(Clone, Default)]
struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    fn count(&self, needle: &str) -> usize {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .matches(needle)
            .count()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The value of the rendered sample `name{labels}`.
fn sample(rendered: &str, sample: &str) -> Option<f64> {
    rendered
        .lines()
        .find_map(|line| line.strip_prefix(sample)?.trim().parse().ok())
}

#[tokio::test(start_paused = true)]
async fn a_waiting_final_save_logs_once_per_second_and_counts_every_attempt() {
    // Controller ruling (Task 29): a final save the full queue keeps refusing is offered again every
    // tick; each refusal is counted, its `error` line comes at most once per second per character.
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _logs = tracing::subscriber::set_default(subscriber);
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let _metrics = metrics::set_default_local_recorder(&recorder);

    let f = fixture(common::content());
    let (persist, _jobs) = PersistHandle::unattached(NonZeroUsize::new(1).unwrap());
    let (mut instance, tx) = f.instance(persist.clone()).await;
    let (account, character) = f.account("Ali").await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    f.join(&mut instance, &tx, admission, &key).await.unwrap();
    persist.try_enqueue(f.blocker(character).await).unwrap();
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();

    // 30 ticks inside one second: one refusal line (the queue's own, at the first attempt).
    for _ in 0..30 {
        instance.tick(f.clock.now());
    }
    assert_eq!(instance.unsent_final_saves(), 1);
    let queue_line = "persistence queue is full, save refused";
    let waiting_line = "final save still waiting in the instance";
    assert_eq!(captured.count(queue_line), 1);
    assert_eq!(captured.count(waiting_line), 0);
    // One second later the waiting save is logged again, once.
    f.clock.advance(Duration::from_secs(1));
    instance.tick(f.clock.now());
    instance.tick(f.clock.now());
    assert_eq!(captured.count(waiting_line), 1);
    // Every attempt is counted: 30 + 2.
    assert_eq!(
        sample(
            &metrics.render(),
            "ro_persist_rejected_total{reason=\"full\"}"
        ),
        Some(32.0)
    );
}

#[tokio::test(start_paused = true)]
async fn periodic_saves_are_spread_over_the_interval() {
    let f = fixture(common::content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    let (ali, ali_char) = f.account("Ali").await;
    let (kaan, kaan_char) = f.account("Kaan").await;

    let key = f.session(&ali).await;
    let admission = f.admit(&ali, &key, ali_char).await;
    assert!(f.join(&mut instance, &tx, admission, &key).await.is_some());
    f.clock.advance(Duration::from_secs(20));
    let key = f.session(&kaan).await;
    let admission = f.admit(&kaan, &key, kaan_char).await;
    assert!(f.join(&mut instance, &tx, admission, &key).await.is_some());

    // One tick per second from Ali's join + 21 s to + 150 s.
    let mut saves = Vec::new();
    for second in 21..=150_u64 {
        f.clock.advance(Duration::from_secs(1));
        instance.tick(f.clock.now());
        loop {
            match jobs.try_recv() {
                Ok(PersistJob::Snapshot(s)) => saves.push((s.id, second, s.game_total_seconds)),
                Ok(PersistJob::FinalSave { .. }) => panic!("nobody left"),
                Ok(PersistJob::ItemTxn(_)) => panic!("nobody changed an item"),
                Ok(PersistJob::Barrier { .. }) => panic!("no instance was lost"),
                Ok(PersistJob::Trade(_)) => panic!("nobody traded"),
                Ok(PersistJob::Social(_)) => panic!("nobody paid a social service"),
                Ok(PersistJob::Quest(_)) => panic!("nobody has a quest"),
                Ok(PersistJob::DetachedPoints { .. }) => panic!("no detached stay"),
                Ok(PersistJob::NoticedSnapshot { .. }) => panic!("no premium was removed"),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => panic!("queue closed"),
            }
        }
    }
    // Each player saves every 60 s from its own join: the two are 20 s apart, not in one burst.
    assert_eq!(
        saves,
        vec![
            (ali_char, 60, 60),
            (kaan_char, 80, 60),
            (ali_char, 120, 120),
            (kaan_char, 140, 120),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn an_instance_that_fell_behind_saves_once_then_every_interval_from_then() {
    // K94 P13: a tick late by more than an interval gives one save, not a burst of catch-up saves;
    // the next one comes an interval after it.
    let f = fixture(common::content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    let (ali, ali_char) = f.account("Ali").await;
    let key = f.session(&ali).await;
    let admission = f.admit(&ali, &key, ali_char).await;
    assert!(f.join(&mut instance, &tx, admission, &key).await.is_some());

    let mut saves = Vec::new();
    let mut drain = |jobs: &mut mpsc::Receiver<PersistJob>, at: u64| loop {
        match jobs.try_recv() {
            Ok(PersistJob::Snapshot(s)) => saves.push((at, s.game_total_seconds)),
            Ok(PersistJob::FinalSave { .. }) => panic!("nobody left"),
            Ok(PersistJob::ItemTxn(_)) => panic!("nobody changed an item"),
            Ok(PersistJob::Barrier { .. }) => panic!("no instance was lost"),
            Ok(PersistJob::Trade(_)) => panic!("nobody traded"),
            Ok(PersistJob::Social(_)) => panic!("nobody paid a social service"),
            Ok(PersistJob::Quest(_)) => panic!("nobody has a quest"),
            Ok(PersistJob::DetachedPoints { .. }) => panic!("no detached stay"),
            Ok(PersistJob::NoticedSnapshot { .. }) => panic!("no premium was removed"),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => panic!("queue closed"),
        }
    };
    // The instance stalls for 200 s, then ticks every second up to 300 s after the join.
    f.clock.advance(Duration::from_secs(200));
    instance.tick(f.clock.now());
    drain(&mut jobs, 200);
    for second in 201..=300_u64 {
        f.clock.advance(Duration::from_secs(1));
        instance.tick(f.clock.now());
        drain(&mut jobs, second);
    }
    assert_eq!(saves, vec![(200, 200), (260, 260)]);
}

#[tokio::test(start_paused = true)]
async fn failed_join_sends_no_final_save_but_still_releases_the_barrier() {
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let content = common::content_builder(common::dorion())
        .item(item(POTION, 1, 2))
        .build()
        .unwrap();
    let f = fixture(content);
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(8).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    // The character is of a class the content has no coefficient for: the instance cannot build its
    // player, so the join fails inside the instance (a bad stored container is refused at creation now).
    let account = f.accounts.create("Ali", &hash()).await.unwrap();
    let character = f
        .character_of(
            &account,
            "Ali_hero",
            StartGrant::default(),
            NO_COEFFICIENT_CLASS,
        )
        .await;
    let first = f.session(&account).await;
    let admission = f.admit(&account, &first, character).await;

    // A newer login of the account waits for the first admission's leave.
    let second = f.session(&account).await;
    let mut login = f.login_task(&account, &second, character).await;
    assert!(tokio::time::timeout(PARKED, &mut login).await.is_err());

    // The join is refused: the admission is dropped and reports `NotLoaded`.
    assert_eq!(f.join(&mut instance, &tx, admission, &first).await, None);
    assert_eq!(instance.player_count(), 0);

    completes(login).await.unwrap().unwrap();
    // The barrier opened on `NotLoaded`, not on a failed final save (review M-4).
    assert_eq!(
        sample(&metrics.render(), "ro_world_failed_final_saves_total").unwrap_or(0.0),
        0.0
    );
    for _ in 0..3 {
        f.clock.advance(SAVE_INTERVAL);
        instance.tick(f.clock.now());
    }
    assert!(
        matches!(jobs.try_recv(), Err(TryRecvError::Empty)),
        "a player that never entered is never saved"
    );
}
