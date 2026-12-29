//! A database outage closes travel (Phase 8 Task 11, G-P8-29): while it holds, World refuses every zone
//! transfer and channel change before anything moves, and the player gets the outage's banner. Issued,
//! the move would end the old zone with a final save the database cannot take, and the client would
//! wait at "Teleport Wait" for as long as the outage lasts.

use super::channels::dorion_channels;
use super::*;
use ro_game::gm::{GmNotice, GmNoticeScope};
use ro_game::world::TravelClosed;

/// The banner of the tests; the server's own text is `ro_server::outage::NOTICE_NO_TRAVEL`.
const TEXT: &str = "Sunucu şu anda kayıt yapamıyor. / The server cannot save at the moment.";
/// The busy notice of a move issued before the outage (K387); the server's own text is
/// `ro_server::outage::NOTICE_MOVE_WAITS`.
const WAITING: &str = "Geçişin bekliyor. / Your move waits.";

impl Fixture {
    /// Closes travel as the server's outage rule does; returns where the banners land.
    async fn close_travel(&self) -> mpsc::Receiver<GmNotice> {
        let (tx, rx) = mpsc::channel(QUEUE);
        self.world
            .close_travel(Some(TravelClosed {
                notice: TEXT.to_owned(),
                waiting_notice: WAITING.to_owned(),
                notices: Some(tx),
            }))
            .await
            .unwrap();
        rx
    }

    /// The outage ended: travel opens again.
    async fn open_travel(&self) {
        self.world.close_travel(None).await.unwrap();
    }

    /// The players and reserved seats of instance `id`.
    async fn load_of(&self, id: u32) -> (usize, usize) {
        let overview = self.world.overview().await.unwrap();
        let view = overview
            .instances
            .iter()
            .find(|v| v.instance_id == id)
            .unwrap();
        (view.players, view.reserved)
    }

    /// The instance World has `character` in.
    async fn instance_of(&self, character: CharacterId) -> Option<InstanceId> {
        self.world
            .instance_of(character)
            .await
            .unwrap()
            .map(|handle| handle.id)
    }
}

/// The banner World sends `character` for a refused move.
fn banner(character: CharacterId) -> GmNotice {
    GmNotice {
        to: GmNoticeScope::Characters(vec![character]),
        text: TEXT.to_owned(),
        top: true,
        shout: None,
    }
}

#[tokio::test]
async fn a_zone_change_during_an_outage_is_refused_with_the_text_and_the_player_stays() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let mut banners = f.close_travel().await;

    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::DatabaseOutage)
    );
    assert_eq!(TransferRefusal::DatabaseOutage.as_str(), "database_outage");
    assert_eq!(banners.try_recv().unwrap(), banner(character));
    assert!(banners.try_recv().is_err(), "one banner for one refusal");
    // The player stays: World keeps it in Dorion channel 1, and Lunaskar holds no seat for it.
    assert_eq!(f.instance_of(character).await, Some(InstanceId(1)));
    assert_eq!(f.load_of(1).await, (1, 0));
    assert_eq!(f.load_of(2).await, (0, 0));

    // Vacuum guard: the same request once the outage ended is issued and holds the seat.
    f.open_travel().await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(issued.zone, LUNASKAR);
    assert_eq!(f.load_of(2).await, (0, 1));
    assert!(banners.try_recv().is_err(), "no banner for an issued move");
}

#[tokio::test]
async fn a_channel_change_during_an_outage_is_refused() {
    let f = fixture(10);
    let [mut d1, _d2, _d3] = dorion_channels(&f, [None, None, None]).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let mut banners = f.close_travel().await;

    assert_eq!(
        f.change_channel(&player, 2, &mut d1).await,
        Err(TransferRefusal::DatabaseOutage)
    );
    assert_eq!(banners.try_recv().unwrap(), banner(character));
    assert!(banners.try_recv().is_err(), "one banner for one refusal");
    assert_eq!(f.instance_of(character).await, Some(InstanceId(1)));
    assert_eq!(f.load_of(1).await, (1, 0));
    assert_eq!(f.load_of(4).await, (0, 0), "channel 2 holds no seat");

    // The refusal started no cooldown: the change goes through at once when the outage has ended
    // (a started cooldown would refuse it as `Cooldown`).
    f.open_travel().await;
    let issued = f.change_channel(&player, 2, &mut d1).await.unwrap();
    assert_eq!(issued.channel.get(), 2);
    assert_eq!(f.load_of(4).await, (0, 1));
}

#[tokio::test]
async fn after_the_outage_ends_the_change_goes_through() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let mut banners = f.close_travel().await;
    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::DatabaseOutage)
    );
    f.open_travel().await;

    // The whole move: issued, the old zone's final save, the arrival at Lunaskar.
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();
    assert_eq!(issued.zone, LUNASKAR);
    assert_eq!(issued.channel.get(), 1);
    f.leave_for(player, LUNASKAR, 1).await;
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
    assert_eq!(arrived.instance.id, InstanceId(2));
    assert_eq!(arrived.row.zone_id, LUNASKAR.0);
    // Only the refused try was told of the outage.
    assert_eq!(banners.try_recv().unwrap(), banner(character));
    assert!(banners.try_recv().is_err());
}

/// K387 (G-P8-29): a zone change World issued before the outage began is not undone. Its player gets the
/// busy notice once, when travel closes, and arrives after the outage as before; a player that does not move
/// gets nothing, and a second closing tells nobody again.
#[tokio::test]
async fn a_move_issued_before_the_outage_waits_and_its_player_gets_the_busy_notice() {
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let (other_account, other) = f.account_with_character("Kaan").await;
    let other_key = f.session(&other_account).await;
    let _staying = f.enter(&other_account, &other_key, other).await;
    let issued = f.transfer(&player, LUNASKAR, &mut dorion).await.unwrap();

    let mut banners = f.close_travel().await;
    let busy = GmNotice {
        to: GmNoticeScope::Characters(vec![character]),
        text: WAITING.to_owned(),
        top: true,
        shout: None,
    };
    assert_eq!(banners.try_recv().unwrap(), busy);
    assert!(
        banners.try_recv().is_err(),
        "one notice, and none for the player that stays"
    );
    // Told once: the rule closes travel again on every change, which tells nobody again.
    let mut again = f.close_travel().await;
    assert!(again.try_recv().is_err(), "a second closing tells nobody");

    // The move waits and is not undone: its seat stays held, and after the outage it arrives.
    assert_eq!(f.load_of(2).await, (0, 1));
    f.open_travel().await;
    f.leave_for(player, LUNASKAR, 1).await;
    let arrived = f
        .teleport_login(&key, issued.hash.as_str(), character)
        .await
        .unwrap();
    assert_eq!(arrived.instance.id, InstanceId(2));
}

#[tokio::test]
async fn closing_travel_twice_and_opening_it_are_idempotent() {
    // The outage rule tells World on every change and again after a restart of its own: a second
    // closing keeps the last text, a second opening changes nothing.
    let f = fixture(10);
    let (mut dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let key = f.session(&account).await;
    let player = f.enter(&account, &key, character).await;
    let _first = f.close_travel().await;
    let mut second = f.close_travel().await;
    assert_eq!(
        f.transfer(&player, LUNASKAR, &mut dorion).await,
        Err(TransferRefusal::DatabaseOutage)
    );
    assert_eq!(second.try_recv().unwrap(), banner(character));
    f.open_travel().await;
    f.open_travel().await;
    assert!(f.transfer(&player, LUNASKAR, &mut dorion).await.is_ok());
}
