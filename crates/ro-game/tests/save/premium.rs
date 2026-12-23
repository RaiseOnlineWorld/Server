//! The account's premiums across entries (Phase 4 Task 14): a real instance, the writer, World and
//! the repository. What a stay changed comes back at the next entry, after a logout and after a
//! channel change; the switch cooldown crosses a channel change; an ended premium leaves the list, and
//! its free resets with it, at any entry (K189 (4)); a deletion is written until it has committed and
//! never after.

use super::*;
use ro_db::{AccountPremium, AccountPremiumSave};
use ro_game::world::{TransferKind, TransferRequest};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

const FARM: i16 = 3;
const XP: i16 = 4;
const BATTLE: i16 = 5;
const NOW_S: i64 = START_MILLIS / 1000;

fn content() -> Content {
    common::content_builder(common::dorion())
        .with_premiums()
        .build()
        .unwrap()
}

/// A stored premium of every server that ends `seconds` after the start.
fn row(premium_type: i16, seconds: i64, is_active: bool) -> AccountPremium {
    AccountPremium {
        premium_type,
        active_server: 0,
        expires_at: jiff::Timestamp::from_second(NOW_S + seconds).unwrap(),
        is_active,
    }
}

fn own(f: &Fixture, account: &AccountRow, rows: &[AccountPremium]) {
    f.characters.inner.set_premiums(
        account.id,
        &AccountPremiumSave {
            rows: rows.to_vec(),
            removed: Vec::new(),
        },
    );
}

/// The stored premiums: kind and mark.
async fn stored(f: &Fixture, character: CharacterId) -> Vec<(i16, bool)> {
    let entry = f.characters.load_entry(character).await.unwrap().unwrap();
    entry
        .premiums
        .iter()
        .map(|p| (p.premium_type, p.is_active))
        .collect()
}

fn kinds(instance: &Instance, id: PlayerId) -> Vec<u8> {
    let premiums = &instance.player(id).unwrap().player.premiums;
    premiums.entries().iter().map(|e| e.kind.0).collect()
}

fn active(instance: &Instance, id: PlayerId) -> Option<u8> {
    let premiums = &instance.player(id).unwrap().player.premiums;
    premiums.active().map(|e| e.kind.0)
}

/// The client's switch to position `index`; the active kind after it.
fn switch(instance: &mut Instance, id: PlayerId, index: u8) -> Option<u8> {
    instance.apply(&mut vec![Effect::SwitchPremium { player: id, index }]);
    active(instance, id)
}

/// A Dorion channel: its instance, the test's way into it, and what World sends to it (the test reads
/// World's answers itself).
struct Channel {
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    from_world: mpsc::Receiver<InstanceInput>,
}

async fn channel(f: &Fixture, persist: PersistHandle, number: u16) -> Channel {
    let (tx, rx) = mpsc::channel(QUEUE);
    let (world_tx, from_world) = mpsc::channel(QUEUE);
    let (notifier, _) = mpsc::channel(1);
    let id = InstanceId(u32::from(number));
    let def = InstanceDef {
        channel: number,
        ..def()
    };
    let deps = f.deps(persist, Vec::new(), WorldNotifier::new(notifier));
    let instance = Instance::new(id, def, deps, rx);
    let mut open = ChannelOpen::new(
        ChannelKey::new(DORION, ChannelNo::new(number).unwrap()),
        "Dorion",
        EndpointId(u32::from(number)),
        InstanceHandle { id, tx: world_tx },
    )
    .unwrap();
    // RFC 5737 documentation range.
    open.address = Some(SocketAddr::V4(SocketAddrV4::new(
        Ipv4Addr::new(203, 0, 113, 42),
        6999 + number,
    )));
    f.world.open_channel(open).await.unwrap();
    Channel {
        instance,
        tx,
        from_world,
    }
}

/// The player of `admission` leaves `from` for channel 2: World's transfer, the instance's final
/// save and the teleport login.
async fn change_channel(
    f: &Fixture,
    from: &mut Channel,
    key: &SessionKey,
    character: CharacterId,
    admission: AdmissionId,
) -> TcpAdmission {
    f.world
        .request_transfer(TransferRequest {
            character,
            admission,
            zone: DORION,
            channel: ChannelNo::new(2),
            kind: TransferKind::ChannelChange,
        })
        .await
        .unwrap();
    let issued = loop {
        let input = completes(from.from_world.recv()).await.unwrap();
        if let InstanceInput::Transfer(answer) = input {
            break answer.outcome.unwrap();
        }
    };
    from.tx
        .send(leave(character, admission, LeaveReason::Disconnected))
        .await
        .unwrap();
    from.instance.tick(f.clock.now());
    assert_eq!(from.instance.player_count(), 0);
    for _ in 0..1000 {
        let login = f.world.resolve_teleport_login_from(
            EndpointId(2),
            key.as_str(),
            issued.hash.as_str(),
            character,
            None,
        );
        match completes(login).await {
            Err(WorldError::TeleportWait) => tokio::task::yield_now().await,
            admitted => return admitted.unwrap(),
        }
    }
    panic!("the final save never opened the barrier");
}

#[tokio::test(start_paused = true)]
async fn the_premium_that_took_over_is_active_after_a_logout() {
    let f = fixture(content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    own(
        &f,
        &account,
        &[row(FARM, 5, true), row(BATTLE, 1000, false)],
    );
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    assert_eq!(active(&instance, id), Some(3));
    f.clock.advance(Duration::from_secs(5));
    instance.tick(f.clock.now());
    assert_eq!(active(&instance, id), Some(5), "Farm has ended");
    tx.send(leave(character, admitted, LeaveReason::Logout))
        .await
        .unwrap();
    instance.tick(f.clock.now());

    let key = f.session(&account).await;
    let again = f.admit(&account, &key, character).await;
    assert_eq!(stored(&f, character).await, [(FARM, false), (BATTLE, true)]);
    let id = f.join(&mut instance, &tx, again, &key).await.unwrap();
    assert_eq!(kinds(&instance, id), [5]);
    let entry = instance.player(id).unwrap().player.premiums.active();
    assert_eq!(
        entry.unwrap().ends_at_s(),
        i32::try_from(NOW_S).unwrap() + 1000
    );
}

#[tokio::test(start_paused = true)]
async fn a_switch_and_its_cooldown_cross_a_channel_change() {
    let f = fixture(content());
    let (persist, _writer) = f.writer();
    let mut first = channel(&f, persist.clone(), 1).await;
    let mut second = channel(&f, persist, 2).await;
    let (account, character) = f.account("Ali").await;
    own(
        &f,
        &account,
        &[
            row(FARM, 1000, true),
            row(XP, 1000, false),
            row(BATTLE, 1000, false),
        ],
    );
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    assert_eq!(admission.last_premium_switch, None);
    let admitted = admission.admission;
    let id = f
        .join(&mut first.instance, &first.tx, admission, &key)
        .await
        .unwrap();
    assert_eq!(switch(&mut first.instance, id, 2), Some(5));

    f.clock.advance(Duration::from_secs(10));
    let moved = change_channel(&f, &mut first, &key, character, admitted).await;
    let id = f
        .join(&mut second.instance, &second.tx, moved, &key)
        .await
        .unwrap();
    assert_eq!(kinds(&second.instance, id), [3, 4, 5]);
    assert_eq!(
        active(&second.instance, id),
        Some(5),
        "the switch was saved"
    );

    assert_eq!(
        switch(&mut second.instance, id, 1),
        Some(5),
        "10 s after it"
    );
    // `PremiumSwitchCooldownMs`.
    let cooldown = Duration::from_secs(60);
    let last = cooldown - Duration::from_secs(10) - Duration::from_millis(1);
    f.clock.advance(last);
    second.instance.tick(f.clock.now());
    assert_eq!(switch(&mut second.instance, id, 1), Some(5), "59.999 s");
    f.clock.advance(Duration::from_millis(1));
    second.instance.tick(f.clock.now());
    assert_eq!(switch(&mut second.instance, id, 1), Some(4), "60 s");
}

#[tokio::test(start_paused = true)]
async fn a_channel_change_is_an_entry_that_ends_the_free_resets_of_an_ended_premium() {
    let f = fixture(content());
    let table = &f.content.premiums;
    let (persist, _writer) = f.writer();
    let mut first = channel(&f, persist.clone(), 1).await;
    let mut second = channel(&f, persist, 2).await;
    let (account, character) = f.account("Ali").await;
    own(&f, &account, &[row(XP, 5, true)]);
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f
        .join(&mut first.instance, &first.tx, admission, &key)
        .await
        .unwrap();
    f.clock.advance(Duration::from_secs(5));
    first.instance.tick(f.clock.now());
    let free = |instance: &Instance, id| {
        let player = &instance.player(id).unwrap().player;
        // The client shows the cost by the list of its last 0x31, so both must agree.
        let listed = player.inventory_sync().unwrap().premium_infos.len();
        (
            player.premiums.free_stat_reset(table),
            player.premiums.free_skill_reset(table),
            listed,
        )
    };
    assert_eq!(active(&first.instance, id), None, "ended");
    assert_eq!(free(&first.instance, id), (true, true, 1));

    let moved = change_channel(&f, &mut first, &key, character, admitted).await;
    let id = f
        .join(&mut second.instance, &second.tx, moved, &key)
        .await
        .unwrap();
    assert_eq!(free(&second.instance, id), (false, false, 0));
}

#[tokio::test(start_paused = true)]
async fn a_row_inserted_after_a_committed_deletion_stays() {
    let f = fixture(content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    own(
        &f,
        &account,
        &[row(FARM, 1000, true), row(BATTLE, 1000, false)],
    );
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let removed = |i: &Instance| {
        i.player(id)
            .unwrap()
            .player
            .premiums
            .save()
            .unwrap()
            .removed
    };

    // The database is slow: until the save commits, every save carries the deletion.
    f.characters.set_open(false);
    let premiums = &mut instance.player_mut(id).unwrap().premiums;
    assert!(premiums.remove(ro_content::PremiumKind(3), NOW_S));
    assert!(instance.queue_save(id));
    for _ in 0..10 {
        instance.tick(f.clock.now());
        tokio::task::yield_now().await;
    }
    assert_eq!(removed(&instance), [(FARM, 0)]);
    assert_eq!(stored(&f, character).await, [(FARM, true), (BATTLE, false)]);
    f.characters.set_open(true);
    tick_until(&mut instance, &f.clock, |i| removed(i).is_empty()).await;
    assert_eq!(stored(&f, character).await, [(BATTLE, true)]);

    // Bought outside the instance while the owner plays: a later save leaves the row.
    own(&f, &account, &[row(FARM, 2000, false)]);
    let before = stored(&f, character).await;
    assert!(before.contains(&(FARM, false)));
    let saved_at = Vec3::new(1.0, 2.0, 3.0);
    move_to(&mut instance, id, saved_at, 0.0);
    assert!(instance.queue_save(id));
    let mut written = false;
    for _ in 0..1000 {
        tokio::task::yield_now().await;
        let row = f.characters.load(character).await.unwrap().unwrap();
        if row.position == IVec3::new(1, 2, 3) {
            written = true;
            break;
        }
    }
    assert!(written, "vacuum guard: the later save was written");
    assert_eq!(stored(&f, character).await, [(FARM, false), (BATTLE, true)]);
}
