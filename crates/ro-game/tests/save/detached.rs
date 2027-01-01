//! A stay in a room of prepared characters (Phase 7 Task 17): whatever happens in it, the next entry loads
//! the character as the save before the room left it, but for the battle points and action points the stay earned,
//! which its final write adds (the official guide F 20151, PN 11.0.4). The room itself is not needed for that: the
//! rule hangs on the player (`Player::detach`).

use super::prepared;
use super::uses::cast_item_landing;
use super::*;
use ro_content::deathmatch::PreparedCharacter;
use ro_game::event::free_for_all::character_swap::{Sex, SwapError};
use ro_game::item::{CountingSerials, SlotRef, TxnAction, TxnId, TxnRequest, plan};
use ro_util::{Exp, Gold, NpcId};

const OWN_SWORD_SERIAL: i64 = 7101;
const OWN_POTION_SERIAL: i64 = 7102;

fn content() -> Content {
    common::content_builder(common::dorion())
        .item(item(SWORD, 0, 1))
        .item(item(POTION, 1, 0))
        .deathmatch_character(prepared::warrior(
            SWORD,
            &[(POTION, 0, 500)],
            &[common::SPRINT],
        ))
        .build()
        .unwrap()
}

fn warrior(content: &Content) -> &PreparedCharacter {
    content.deathmatch.get(1, prepared::WARRIOR, 85).unwrap()
}

/// A sword on the hand and ten potions in slot 0: the slot the prepared character has potions in too.
fn belongings() -> StartGrant {
    let start_item = |serial, item_id, container, slot_number, amount| StartItem {
        serial,
        item_id,
        container,
        slot_number,
        amount,
        duration: 100,
        item_flag: 0,
        expiration_hours: None,
    };
    StartGrant {
        items: vec![
            start_item(OWN_SWORD_SERIAL, SWORD, EQUIPMENT, WEAPON_RIGHT, 1),
            start_item(OWN_POTION_SERIAL, POTION, INVENTORY, 0, 10),
        ],
        gold: 500,
        ..StartGrant::default()
    }
}

/// An instance that can draw serials, and a player in it whose stay is detached.
struct Stay {
    f: Fixture,
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    account: AccountRow,
    character: CharacterId,
    admitted: AdmissionId,
    id: PlayerId,
}

async fn stay(persist: impl FnOnce(&Fixture) -> PersistHandle) -> Stay {
    let mut f = fixture(content());
    f.draws_serials = true;
    let persist = persist(&f);
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account_with("Ali", belongings()).await;
    // A saved item buff and the moment its time stands still at.
    let blocker = f.blocker(character).await;
    let PersistJob::Snapshot(mut snapshot) = blocker else {
        panic!("a snapshot")
    };
    snapshot.logged_out_at = Some(jiff::Timestamp::from_millisecond(START_MILLIS).unwrap());
    snapshot.saved_skills = Some(vec![ro_db::SavedSkill {
        magic_id: common::LONG_SPEED_UP,
        expires_at: jiff::Timestamp::from_millisecond(START_MILLIS + 300_000).unwrap(),
    }]);
    f.characters.inner.save_snapshot(&snapshot).await.unwrap();

    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let admitted = admission.admission;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    instance.player_mut(id).unwrap().detach();
    Stay {
        f,
        instance,
        tx,
        account,
        character,
        admitted,
        id,
    }
}

/// Everything the database holds of a character.
type Stored = (
    CharacterRow,
    Vec<ro_db::CharacterItem>,
    Vec<ro_db::SavedSkill>,
);

impl Stay {
    async fn stored(&self) -> Stored {
        (
            self.f
                .characters
                .load(self.character)
                .await
                .unwrap()
                .unwrap(),
            self.f.characters.inner.held_items(self.character),
            saved(&self.f, self.character),
        )
    }

    fn play(&mut self) {
        let content = self.f.content.clone();
        self.instance
            .play_prepared(self.id, warrior(&content), Sex::Male)
            .unwrap();
    }

    fn player(&self) -> &Player {
        &self.instance.player(self.id).unwrap().player
    }

    /// The pieces in slot `index` of the inventory.
    fn pieces(&self, index: u16) -> Option<u32> {
        let at = SlotRef::new(Container::Inventory, index).unwrap();
        self.player().inventory.get(at).map(|item| item.amount)
    }

    fn start(&mut self, action: TxnAction) {
        let player = self.player();
        let txn = plan(
            &player.inventory,
            player.gold,
            &self.f.content.items,
            &self.instance.txn_limits(self.id).unwrap(),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action,
            },
        )
        .unwrap();
        self.instance.apply(&mut vec![Effect::ItemTxn {
            player: self.id,
            txn,
        }]);
    }

    /// Changes everything a save would write.
    fn live_it_up(&mut self) {
        let id = self.id;
        let at = self.f.clock.now();
        self.instance
            .apply(&mut vec![cast_item_landing(id, POTION, 3, at)]);
        move_to(&mut self.instance, id, Vec3::new(9.0, 9.0, 9.0), 45.0);
        let player = self.instance.player_mut(id).unwrap();
        player.level = 85;
        player.exp = Exp(1);
        player.gold = Gold(9_999);
        player.loyalty = 777;
        player.loyalty_monthly = 777;
        player.stat_points = 40;
        player.skill_points[5] = 1;
        player.skill_bar.clear();
        player.unit.health = 1;
        let worn = player.inventory.entries(Container::Equipment).next();
        let serial = worn.unwrap().item.serial;
        player.duration_changed(serial);
    }
}

/// What the database holds after a stay that brought the battle points to 777 (`Stay::live_it_up`): `before` with
/// those, and nothing else.
fn with_stay_points(before: &Stored) -> Stored {
    let mut expected = before.clone();
    expected.0.loyalty = 777;
    expected.0.loyalty_monthly = 777;
    expected
}

#[tokio::test(start_paused = true)]
async fn room_character_is_never_saved() {
    for reason in [
        LeaveReason::Logout,
        LeaveReason::Transfer,
        LeaveReason::Disconnected,
        LeaveReason::Kicked,
    ] {
        let mut s = stay(|f| f.writer().0).await;
        let before = s.stored().await;
        assert_eq!((before.1.len(), before.2.len()), (2, 1), "not vacuous");
        s.play();
        s.live_it_up();
        // Two periodic saves would have been due.
        for _ in 0..2 {
            s.f.clock.advance(SAVE_INTERVAL);
            s.instance.tick(s.f.clock.now());
        }
        s.tx.send(leave(s.character, s.admitted, reason))
            .await
            .unwrap();
        s.instance.tick(s.f.clock.now());
        assert_eq!(s.instance.player_count(), 0);

        // The next login is let in once the battle points are written, and finds everything else as it was.
        let key = s.f.session(&s.account).await;
        let again = completes(s.f.admit(&s.account, &key, s.character)).await;
        let expected = with_stay_points(&before);
        assert_ne!(before.0.loyalty, 777, "not vacuous");
        assert_eq!(s.stored().await, expected, "{reason:?}");
        assert_eq!(again.row, expected.0);
        let own = s.f.player(&again);
        assert!(!own.is_detached());
        assert_eq!((own.level, own.gold), (1, Gold(500)));
        assert_eq!(own.inventory.all().count(), 2, "the own sword and potions");
    }
}

/// The player that never chose plays its own character in the room: its stay is as detached.
#[tokio::test(start_paused = true)]
async fn who_never_chose_changes_nothing_either() {
    let mut s = stay(|f| f.writer().0).await;
    let before = s.stored().await;
    s.live_it_up();
    assert_eq!(s.pieces(0), Some(7), "three of the own potions, in memory");
    s.f.clock.advance(SAVE_INTERVAL);
    s.instance.tick(s.f.clock.now());
    s.tx.send(leave(s.character, s.admitted, LeaveReason::Disconnected))
        .await
        .unwrap();
    s.instance.tick(s.f.clock.now());
    let key = s.f.session(&s.account).await;
    completes(s.f.admit(&s.account, &key, s.character)).await;
    assert_eq!(s.stored().await, with_stay_points(&before));
}

/// F 20151 and PN 11.0.4: the battle points and action points a stay earns go back with its final write, also across a
/// second choice of a character in the room, and nothing else of the stay.
#[tokio::test(start_paused = true)]
async fn the_points_of_the_stay_go_back_and_nothing_else() {
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let mut s = stay(|_| persist).await;
    let start = s.player().loyalty;
    s.play();
    let id = s.id;
    s.instance.player_mut(id).unwrap().loyalty += 40;
    s.instance.player_mut(id).unwrap().earn_action_points(5);
    // A new character after a death: the points of the first one stay the stay's.
    s.play();
    assert_eq!(s.player().loyalty, start + 40, "shown");
    s.instance.player_mut(id).unwrap().loyalty += 2;
    s.tx.send(leave(s.character, s.admitted, LeaveReason::Logout))
        .await
        .unwrap();
    s.instance.tick(s.f.clock.now());
    assert_eq!(s.instance.player_count(), 0);
    let Ok(PersistJob::DetachedPoints {
        character, points, ..
    }) = jobs.try_recv()
    else {
        panic!("the battle points of the stay")
    };
    assert_eq!(character, s.character);
    assert_eq!(
        (points.battle_points, points.action_points),
        (42, 5),
        "the points of the stay"
    );
    assert!(
        matches!(jobs.try_recv(), Err(TryRecvError::Empty)),
        "nothing else"
    );
}

/// The prepared potions lie in the slot the own ones have in the database: a decrement by slot would take
/// from them.
#[tokio::test(start_paused = true)]
async fn room_potions_do_not_touch_the_real_bag() {
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let mut s = stay(|_| persist).await;
    s.play();
    assert_eq!(s.pieces(0), Some(500));
    let at = s.f.clock.now();
    s.instance
        .apply(&mut vec![cast_item_landing(s.id, POTION, 1, at)]);
    assert_eq!(s.pieces(0), Some(499), "the room's potion is used");
    s.f.clock.advance(SAVE_INTERVAL);
    s.instance.tick(s.f.clock.now());
    s.tx.send(leave(s.character, s.admitted, LeaveReason::Logout))
        .await
        .unwrap();
    s.instance.tick(s.f.clock.now());
    assert_eq!(s.instance.player_count(), 0);
    assert!(matches!(jobs.try_recv(), Err(TryRecvError::Empty)));
}

#[tokio::test(start_paused = true)]
async fn items_cannot_leave_the_room() {
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let mut s = stay(|_| persist).await;
    s.play();
    let slot = |container, index| SlotRef::new(container, index).unwrap();
    // Inside the bag they move, and a split makes a new stack.
    s.start(TxnAction::Move {
        from: slot(Container::Inventory, 0),
        to: slot(Container::Inventory, 5),
    });
    assert_eq!((s.pieces(0), s.pieces(5)), (None, Some(500)));
    s.start(TxnAction::Split {
        from: slot(Container::Inventory, 5),
        to: slot(Container::Inventory, 6),
        count: 100,
    });
    assert_eq!((s.pieces(5), s.pieces(6)), (Some(400), Some(100)));
    // Into the bank, which outlives the room: refused, and nothing waits.
    s.start(TxnAction::BankMove {
        from: slot(Container::Inventory, 6),
        to: slot(Container::Bank, 0),
        count: 100,
        npc: NpcId(9029),
    });
    assert_eq!(s.pieces(6), Some(100));
    assert!(!s.player().has_pending_txn());
    assert!(!s.player().inventory.has_locks());
    assert!(
        matches!(jobs.try_recv(), Err(TryRecvError::Empty)),
        "no item change is queued"
    );
}

/// The registry knows the items of the played character only, and lets the player go with them.
#[tokio::test(start_paused = true)]
async fn the_serials_follow_the_played_character() {
    let mut s = stay(|f| f.writer().0).await;
    let holds = |s: &Stay, serial| s.instance.serials().holder(ro_util::ItemSerial(serial));
    assert_eq!(holds(&s, OWN_SWORD_SERIAL), Some(s.id));
    s.play();
    assert_eq!(holds(&s, OWN_SWORD_SERIAL), None);
    assert_eq!(s.instance.serials().len(), 2);
    s.play();
    assert_eq!(s.instance.serials().len(), 2, "chosen again");
    s.tx.send(leave(s.character, s.admitted, LeaveReason::Logout))
        .await
        .unwrap();
    s.instance.tick(s.f.clock.now());
    assert!(s.instance.serials().is_empty());
}

/// Outside such a room nobody gets a prepared character: it would be saved over the own one.
#[tokio::test(start_paused = true)]
async fn an_attached_player_never_plays_a_prepared_character() {
    let mut f = fixture(content());
    f.draws_serials = true;
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account_with("Ali", belongings()).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    assert_eq!(
        instance.play_prepared(id, warrior(&f.content), Sex::Male),
        Err(SwapError::NotDetached)
    );
    assert_eq!(instance.player(id).unwrap().player.level, 1);
}

/// The serials of the room's items (tests of this module only).
pub(super) fn serials() -> CountingSerials {
    CountingSerials::starting_at(5_000_000)
}
