//! A room whose result is decided (Phase 7 Task 10): who is paid, who may still come back for it, and that
//! nobody comes in any more.

use super::*;

use ro_db::RewardBasis;
use ro_game::reward::choice::Payments;
use ro_game::world::RoomRoll;
use ro_game::world::event::{RoomPayment, RoomResult};

fn payments(now: &[CharacterId], late: &[CharacterId]) -> Payments {
    let of = |characters: &[CharacterId]| {
        characters
            .iter()
            .map(|character| EventPayment {
                character: *character,
                basis: RewardBasis::default(),
                lines: Vec::new(),
            })
            .collect()
    };
    Payments {
        now: of(now),
        late: of(late),
        drawn: Vec::new(),
    }
}

/// A dungeon with one player inside, one that lost its connection a moment ago, one that did so too long
/// ago, and one on the way in.
struct Scene {
    f: Fixture,
    room: OpenedRoom,
    inside: Player,
    late: (AccountRow, SessionKey, CharacterId),
    lost: CharacterId,
    coming: Player,
    /// Kept open: a closed queue would be an instance that ended.
    _dorion: mpsc::Receiver<InstanceInput>,
}

fn disconnect(player: Player) -> (AccountRow, SessionKey, CharacterId) {
    player.held.leave.report(SaveCommitted::Saved);
    (player.account, player.key, player.character)
}

async fn scene() -> Scene {
    let f = fixture();
    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let mut arrived = Vec::new();
    for name in ["Inside", "Late", "Lost"] {
        let player = f.player(name).await;
        arrived.push(f.arrive(room, player, &mut dorion).await);
    }
    let (_, _, lost) = disconnect(arrived.pop().unwrap());
    f.world.sweep_rooms().await.unwrap();
    f.clock.advance(Duration::from_secs(60));
    let late = disconnect(arrived.pop().unwrap());
    f.world.sweep_rooms().await.unwrap();
    let coming = f.player("Coming").await;
    f.enter(room, &[&coming]).await.unwrap();
    Scene {
        inside: arrived.pop().unwrap(),
        f,
        room,
        late,
        lost,
        coming,
        _dorion: dorion,
    }
}

#[tokio::test]
async fn the_end_pays_who_is_inside_and_who_comes_back_in_time() {
    let mut s = scene().await;
    let run = s.room.run;
    let (account, key, late) = s.late;
    let inside = s.inside.character;
    let roll = s.f.keeper.settle(run).await.unwrap();
    assert_eq!(
        roll,
        RoomRoll {
            inside: vec![inside],
            late: vec![late],
        }
    );
    let paid =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert_eq!(paid, RoomPayment::Paid(vec![inside]));
    s.f.settle().await;
    // At the door: the entry is back. Away for too long: nothing. Both have no record any more.
    let coming = s.coming.character;
    assert_eq!((s.f.ledger.purse(coming), s.f.ledger.purse(s.lost)), (1, 0));
    for gone in [inside, coming, s.lost] {
        assert_eq!(s.f.ledger.record(gone), None);
    }
    assert!(s.f.ledger.record(late).is_some());
    // The late one comes back 59 seconds later: into its old zone, and to its reward, once.
    s.f.clock.advance(Duration::from_secs(59));
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    s.f.settle().await;
    assert_eq!(s.f.ledger.paid(run), [inside, late]);
    assert_eq!(s.f.ledger.record(late), None);
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    s.f.settle().await;
    assert_eq!(s.f.ledger.paid(run), [inside, late]);
}

#[tokio::test]
async fn who_comes_back_too_late_is_not_paid() {
    let mut s = scene().await;
    let run = s.room.run;
    let (account, key, late) = s.late;
    let roll = s.f.keeper.settle(run).await.unwrap();
    let payment =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert!(matches!(payment, RoomPayment::Paid(_)));
    s.f.clock.advance(Duration::from_secs(60));
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    s.f.settle().await;
    assert_eq!(s.f.ledger.paid(run), [s.inside.character]);
    assert_eq!(s.f.ledger.record(late), None);
}

#[tokio::test]
async fn who_comes_back_while_the_end_is_written_is_paid_after_it() {
    let mut s = scene().await;
    let run = s.room.run;
    let (account, key, late) = s.late;
    let roll = s.f.keeper.settle(run).await.unwrap();
    // Between the two steps: the late one logs in, the one inside loses its connection.
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    let (_, _, inside) = disconnect(s.inside);
    s.f.settle().await;
    assert!(s.f.ledger.record(late).is_some());
    assert!(s.f.ledger.record(inside).is_some());
    let payment =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert!(matches!(payment, RoomPayment::Paid(_)));
    assert_eq!(s.f.ledger.paid(run), [inside, late]);
}

/// The same as too late, but its place is given up while the end is being written: nothing stays behind for it.
#[tokio::test]
async fn who_gives_its_place_up_while_the_end_is_written_gets_nothing() {
    let mut s = scene().await;
    let run = s.room.run;
    let (account, key, late) = s.late;
    let roll = s.f.keeper.settle(run).await.unwrap();
    s.f.clock.advance(Duration::from_secs(60));
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    s.f.settle().await;
    let payment =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert!(matches!(payment, RoomPayment::Paid(_)));
    assert_eq!(s.f.ledger.record(late), None);
    s.f.keeper.pay_the_late().await;
    assert_eq!(s.f.ledger.paid(run), [s.inside.character]);
}

#[tokio::test]
async fn nobody_enters_a_settled_room_and_it_settles_once() {
    let s = scene().await;
    let roll = s.f.keeper.settle(s.room.run).await;
    assert!(roll.is_some());
    assert_eq!(s.f.keeper.settle(s.room.run).await, None);
    let next = s.f.player("Next").await;
    assert!(matches!(
        s.f.enter(s.room, &[&next]).await,
        Err(EnterRoomError::Refused(RoomRefusal::NotOpen))
    ));
    assert_eq!(s.f.ledger.purse(next.character), 1);
    let views = s.f.world.rooms().await.unwrap();
    assert_eq!(views.len(), 1);
    assert!(views[0].settled && !views[0].closing);
}

#[tokio::test]
async fn a_key_entry_that_world_refuses_is_released() {
    // The records of a member with a key are written by its item transaction, before World is asked.
    let f = fixture();
    let _dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let room = f.open(dungeon()).await;
    let ali = f.player("Ali").await;
    let members = vec![member(ali.character)];
    f.ledger
        .enter(&f.keeper.batch(room, &members))
        .await
        .unwrap();
    // It logged out while the key was being paid.
    disconnect(ali);
    f.world.sweep_rooms().await.unwrap();
    let character = members[0].entrant.character;
    let refused = f.keeper.enter_paid(room, members).await;
    assert!(
        matches!(refused, Err(EnterRoomError::Refused(RoomRefusal::NotReady(c))) if c == character)
    );
    assert_eq!(f.ledger.record(character), None);
    assert_eq!(f.ledger.purse(character), 1);
}

/// P9-484: a paid end the database refuses for good pays nobody, ends the record as `unpaid` (not as a failed
/// instance), and says so, so that the room does not show its result as paid.
#[tokio::test]
async fn a_refused_paid_end_is_not_reported_as_paid() {
    let s = scene().await;
    let run = s.room.run;
    let (_, _, late) = s.late;
    let roll = s.f.keeper.settle(run).await.unwrap();
    s.f.ledger.refuse_finish();
    let payment =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert_eq!(payment, RoomPayment::Unpaid);
    assert!(payment.paid().is_empty());
    assert_eq!(s.f.ledger.end_of(run), Some(Some(EndReason::Unpaid)));
    // The end took every record with it: nothing waits for the late one, not even at the stop.
    assert_eq!(s.f.ledger.record(late), None);
    s.f.keeper.pay_the_late().await;
    assert_eq!(s.f.ledger.paid(run), Vec::<CharacterId>::new());
}

/// P9-483: the instance of a paid room ends before the room is closed. The late member's place is given up
/// with a `Left` notice, so its record and held reward go; it is not paid from the gone room when it comes
/// back within its 60 seconds, nor at the stop.
#[tokio::test]
async fn an_instance_that_ends_after_the_paid_end_leaves_no_late_member_behind() {
    let mut s = scene().await;
    let run = s.room.run;
    let (account, key, late) = s.late;
    let inside = s.inside.character;
    let roll = s.f.keeper.settle(run).await.unwrap();
    let payment =
        s.f.keeper
            .pay(
                run,
                &roll,
                RoomResult::default(),
                payments(&roll.inside, &roll.late),
            )
            .await;
    assert_eq!(payment, RoomPayment::Paid(vec![inside]));
    assert!(s.f.ledger.record(late).is_some(), "held for the late one");
    s.f.closed
        .send(InstanceClosed {
            id: s.inside.held.instance.id,
            panicked: true,
            culprit: None,
        })
        .await
        .unwrap();
    s.f.settle().await;
    assert_eq!(s.f.open_rooms().await, 0);
    assert_eq!(s.f.ledger.record(late), None, "its place is given up");
    // Back within its 60 seconds: in its old zone, and nothing is paid from the gone room.
    s.f.clock.advance(Duration::from_secs(30));
    assert_eq!(s.f.select(&account, &key, late).await.zone, DORION);
    s.f.settle().await;
    s.f.keeper.pay_the_late().await;
    assert_eq!(s.f.ledger.paid(run), [inside]);
}
