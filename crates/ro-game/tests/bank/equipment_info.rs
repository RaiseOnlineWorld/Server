//! A look at another player's equipment (`/playerinfo`, client 17.0.0; Phase 8 Task 35, K258 (3)). Client build
//! 2026-12-04 has no number for these calls, so its simulated client cannot send them: the tests ask the
//! instance itself. The scroll is the real one: "Watcher", item 508220001 of client 17.0.0 (G-P8-71).

use std::time::Duration;

use ro_game::equipment::equipment_slot;
use ro_game::magic::type9::{Stealth, StealthState};
use ro_game::options::{KeptEquipmentInfo, LookTarget, OptionRpc};
use ro_game::unit::PlayerId;
use ro_protocol::enums::{EGmModeType, EPlayerEquipmentInfoReason as Reason, EquipmentType};
use ro_protocol::structs::PlayerEquipmentInfoData;

use super::*;

const NAME: &str = "Kaan_1";
/// The bag slot that holds the asker's Watchers.
const SCROLL_SLOT: u16 = 4;
/// The serial of the asker's stack of Watchers.
const SCROLL_SERIAL: i64 = 7;
/// The serial of a stack of another item in that slot.
const OTHER_SERIAL: i64 = 8;

fn watchers(amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(SCROLL_SERIAL), WATCHER, amount, 0)
}

fn by_name(name: &str) -> LookTarget {
    LookTarget::Name(Some(name.to_owned()))
}

/// The asker with two scrolls, and another player 30 m away.
async fn two_players() -> (Bank, PlayerId, LookTarget) {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(SCROLL_SLOT), watchers(2))]);
    let (other, ids) = b.h.subject(VIEWER + Vec3::X * 3_000.0);
    b.h.instance.player_mut(other).unwrap().name = NAME.to_owned();
    b.h.update();
    let pawn = LookTarget::Pawn(Some(ObjectRef::new(ids.pawn.0)));
    (b, other, pawn)
}

impl Bank {
    /// One look, more than a second after the last one.
    fn look(&mut self, target: &LookTarget) -> Result<PlayerEquipmentInfoData, Reason> {
        self.pass(Duration::from_secs(2));
        self.look_now(target)
    }

    fn look_now(&mut self, target: &LookTarget) -> Result<PlayerEquipmentInfoData, Reason> {
        let viewer = self.h.viewer;
        self.h
            .instance
            .look_at_equipment(viewer, target)
            .map(|shown| {
                assert_eq!(
                    shown.target_player_name.unwrap().to_text().unwrap(),
                    NAME,
                    "whose equipment it is"
                );
                shown.information.unwrap()
            })
    }

    /// The Watchers in the asker's bag; the slot holds nothing else.
    fn scrolls(&self) -> u32 {
        self.player()
            .inventory
            .get(inv(SCROLL_SLOT))
            .map_or(0, |held| {
                assert_eq!(held.item, WATCHER, "the slot of the scrolls");
                held.amount
            })
    }

    fn other(&mut self, id: PlayerId) -> &mut Player {
        self.h.instance.player_mut(id).unwrap()
    }

    /// `target` is refused for `reason`, and the bag is as it was.
    fn look_refused(&mut self, target: &LookTarget, reason: Reason) {
        let before = self.state();
        assert_eq!(self.look(target), Err(reason));
        assert_eq!(self.state(), before, "{reason:?} took something");
        self.no_job();
    }
}

// covers: rpc:MMOPlayerController_C.Server_GetPlayerEquipmentInformation
// covers: rpc:MMOPlayerController_C.Server_GetPlayerEquipmentInformationByName
// covers: rpc:MMOPlayerController_C.Client_GetPlayerEquipmentInformation
#[tokio::test]
async fn a_look_takes_one_scroll_and_shows_the_worn_items() {
    let (mut b, other, pawn) = two_players().await;
    let hand = equipment_slot(EquipmentType::WeaponRight).unwrap();
    let mut inventory = Inventory::new();
    inventory.place(hand, sword(99), false).unwrap();
    inventory.place(inv(0), sword(98), false).unwrap();
    let player = b.other(other);
    player.inventory = inventory;
    player.gold = Gold(777);
    player.loyalty = 40;
    player.loyalty_monthly = 4;
    player.combat.attack_power = 321;
    player.stats.strength = 65;
    player.combat.item_bonus.strength = 5;
    player.combat.skill_bonus.strength = 2;
    player.skill_points[5] = 11;
    player.skill_points[8] = 3;
    let level = player.level;

    let shown = b.look(&by_name(&NAME.to_lowercase())).unwrap();
    // Exactly one Watcher went, from the stack it lay in; nothing else of the bag changed.
    assert_eq!(
        b.state(),
        [(
            Container::Inventory,
            SCROLL_SLOT,
            SCROLL_SERIAL,
            WATCHER.0,
            1
        )]
    );
    // The scroll goes as a write behind; its answer comes, or the player would be sent away.
    assert_eq!(b.answer(Ok(())).character, b.h.character);
    let worn: Vec<_> = shown
        .player_equipment_info
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.item_num != 0)
        .map(|(at, slot)| (at, slot.item_num, slot.serial_num))
        .collect();
    assert_eq!(
        worn,
        [(usize::from(hand.index()), SWORD.0, 0)],
        "worn, without its serial"
    );
    assert_eq!(
        (shown.battle_point, shown.seasonal_battle_point),
        (40, 4),
        "the window shows them"
    );
    assert_eq!((shown.attack, shown.player_level), (321, level));
    assert_eq!((shown.str_point, shown.str_point_bonus), (65, 7));
    assert_eq!((shown.skill_tree_point1, shown.skill_point_master), (11, 3));
    // K305 (2): everything the client has a field for, the bag and the gold too; no serial.
    assert_eq!(shown.player_gold, 777);
    let bag: Vec<_> = shown
        .player_inventory_info
        .iter()
        .map(|slot| (slot.slot_number, slot.item_num, slot.serial_num))
        .collect();
    assert_eq!(bag, [(0, SWORD.0, 0)], "the bag, without its serial");

    // The picked pawn is the same player; the last scroll goes.
    assert_eq!(b.look(&pawn).map(|_| ()), Ok(()));
    assert_eq!(b.scrolls(), 0);
}

// covers: rpc:MMOPlayerController_C.Client_GetPlayerEquipmentInformationError
#[tokio::test]
async fn without_a_scroll_nothing_is_shown() {
    let (mut b, _other, _pawn) = two_players().await;
    b.set_items(&[]);
    b.look_refused(&by_name(NAME), Reason::NeedEquipmentViewCoupon);
    // Another stackable item is no Watcher, and it stays where it is.
    b.set_items(&[(inv(SCROLL_SLOT), potions(OTHER_SERIAL, 2))]);
    b.look_refused(&by_name(NAME), Reason::NeedEquipmentViewCoupon);
    assert_eq!(
        b.state(),
        [(Container::Inventory, SCROLL_SLOT, OTHER_SERIAL, POTION.0, 2)],
        "vacuum guard: the bag was not empty"
    );
    // With one Watcher the same look is shown, and the Watcher goes.
    b.set_items(&[(inv(SCROLL_SLOT), watchers(1))]);
    assert_eq!(b.look(&by_name(NAME)).map(|_| ()), Ok(()));
    assert!(b.state().is_empty(), "{:?}", b.state());
    assert_eq!(b.answer(Ok(())).character, b.h.character);
}

/// The scroll `/playerinfo` uses up is "Watcher" of client 17.0.0: `dump_ram_ITEMEXT_22`, `Num` 508220001
/// (`Kind` 100, `Slot` 17, `Countable` 1), the web shop's product 548 (ten pieces).
#[test]
fn the_scroll_is_the_watcher_of_client_17() {
    assert_eq!(WATCHER, ItemId(508_220_001));
}

/// The setting is the other player's; its word counts from the moment it comes.
// covers: rpc:MMOPlayerController_C.Server_StatusChangePlayerEquipmentEnabled
// covers: rpc:MMOPlayerController_C.Client_StatusChangePlayerEquipmentEnabled
#[tokio::test]
async fn a_hidden_player_is_refused_and_no_scroll_is_taken() {
    let (mut b, other, pawn) = two_players().await;
    b.other(other).equipment_info = KeptEquipmentInfo::of_stored(true);
    b.look_refused(&by_name(NAME), Reason::DisabledEquipmentRequests);
    b.look_refused(&pawn, Reason::DisabledEquipmentRequests);
    assert_eq!(b.scrolls(), 2, "K258 (3): a hidden player costs no Watcher");
    b.h.instance
        .option_request(other, OptionRpc::ShowEquipmentInfo(true));
    assert_eq!(
        b.other(other).snapshot().hides_equipment_info,
        Some(false),
        "saved with the character"
    );
    assert!(b.look(&by_name(NAME)).is_ok());
    assert_eq!(b.scrolls(), 1, "vacuum guard: a shown look takes one");
}

/// Neither a stealth nor the GM mode is given away: the answer is that of a name nobody has, by name and by a
/// picked pawn alike, and nothing is taken.
#[tokio::test]
async fn a_stealthed_player_is_answered_like_an_unknown_name() {
    let (mut b, other, pawn) = two_players().await;
    b.look_refused(&by_name("Nobody"), Reason::InvalidPlayer);
    b.look_refused(&LookTarget::Name(None), Reason::InvalidPlayer);
    b.look_refused(&LookTarget::Pawn(None), Reason::InvalidPlayer);
    b.look_refused(
        &LookTarget::Pawn(Some(ObjectRef::new(999_999))),
        Reason::InvalidPlayer,
    );

    let until = b.h.clock.now() + Duration::from_secs(600);
    b.other(other).unit.combat.stealth = Some(Stealth {
        magic: ro_content::MagicId(1),
        state: StealthState::UntilAttacking,
        until,
    });
    b.look_refused(&by_name(NAME), Reason::InvalidPlayer);
    b.look_refused(&pawn, Reason::InvalidPlayer);
    b.other(other).unit.combat.stealth = None;
    // The display's own invisibility is told to the clients the same way (`m_bInvisibilityType`).
    b.other(other).display.invisibility_type = StealthState::UntilMoving.wire();
    b.look_refused(&by_name(NAME), Reason::InvalidPlayer);
    let player = b.other(other);
    player.display.invisibility_type = 0;
    player.authority = ro_game::player::Authority::AuthorityGameMaster;
    player.gm_mode = EGmModeType::GmMode;
    b.look_refused(&by_name(NAME), Reason::InvalidPlayer);
    b.look_refused(&pawn, Reason::InvalidPlayer);
    b.other(other).gm_mode = EGmModeType::NoGmMode;
    assert!(b.look(&by_name(NAME)).is_ok(), "vacuum guard");
    assert_eq!(b.scrolls(), 1, "only the shown look took a scroll");
}

/// Q23, P8-PINFO-1, decided K373 (3) (own channel only; still guessed): a look reaches the players of the
/// asker's own instance. A player of another channel of the same map, or of another map, is answered like
/// a name nobody has, and nothing is taken.
#[tokio::test]
async fn a_player_on_another_map_is_not_found() {
    for (zone, what) in [
        (ZoneId(common::DORION), "another channel of the map"),
        (ro_game::jail::JAIL_ZONE, "another map"),
    ] {
        let (mut b, other, _pawn) = two_players().await;
        b.other(other).name = "Kaan_9".to_owned();
        let mut there = at_the_bank_in(zone, WireDump::off()).await;
        there.set_items(&[(inv(SCROLL_SLOT), watchers(2))]);
        let (far, _) = there.h.subject(VIEWER + Vec3::X * 3_000.0);
        there.h.instance.player_mut(far).unwrap().name = NAME.to_owned();
        there.h.update();

        b.look_refused(&by_name(NAME), Reason::InvalidPlayer);
        assert_eq!(b.scrolls(), 2, "{what}: nothing taken");
        // Vacuum guard: in its own instance the same name is found.
        assert!(there.look(&by_name(NAME)).is_ok(), "{what}");
        assert_eq!(there.scrolls(), 1, "{what}");
    }
}

/// The scroll's transaction is refused at its start (here the writer has stopped, so the queue takes nothing):
/// nothing is shown and the scroll stays (K258 (3)). The asker hears the refusal of a look without a scroll
/// (guessed: no reason of the client's list fits better).
#[tokio::test]
async fn a_refused_transaction_shows_nothing() {
    let (mut b, _other, _pawn) = two_players().await;
    b.jobs.close();
    let before = b.state();
    assert_eq!(
        b.look(&by_name(NAME)).map(|_| ()),
        Err(Reason::NeedEquipmentViewCoupon)
    );
    assert_eq!(b.state(), before, "the scroll stays");
    assert_eq!(b.scrolls(), 2, "vacuum guard: the asker held two");
}

/// K305 (2): the window shows what the client has a field for, the character's own gold and bag among them.
/// What is the account's (the bank's gold and items, the account) and where the player stands is in no field
/// (plan Task 35). The answer is taken apart without a rest pattern: a member a later client adds stops this
/// test from compiling until somebody judged it.
#[tokio::test]
async fn the_answer_never_holds_account_gold_or_position() {
    /// The gold in the hands of the player looked at.
    const CARRIED: i64 = 777;
    /// The gold in its bank, which is the account's.
    const BANKED: i64 = 1_357_924_680;
    /// Its account.
    const ACCOUNT: i64 = 864_209_753;
    let (mut b, other, _pawn) = two_players().await;
    let player = b.other(other);
    player.gold = Gold(CARRIED);
    player.bank_money = Gold(BANKED);
    player.account = ro_util::AccountId(ACCOUNT);
    let mut inventory = Inventory::new();
    inventory.place(inv(0), sword(98), false).unwrap();
    inventory.place(bank(0), potions(97, 3), true).unwrap();
    player.inventory = inventory;

    let shown = b.look(&by_name(NAME)).unwrap();
    let text = format!("{shown:?}");
    for (what, value) in [("the bank's gold", BANKED), ("the account", ACCOUNT)] {
        assert!(
            !text.contains(&value.to_string()),
            "{what} is shown: {text}"
        );
    }
    let PlayerEquipmentInfoData {
        buff_list: _,
        player_equipment_info: _,
        player_inventory_info,
        player_crafting_info: _,
        player_nation: _,
        player_class: _,
        player_race: _,
        gear_score: _,
        player_gold,
        battle_point: _,
        seasonal_battle_point: _,
        player_level: _,
        player_awake_level: _,
        player_primary_rank: _,
        player_secondary_rank: _,
        attack: _,
        defence: _,
        max_hp: _,
        max_mana: _,
        str_point: _,
        str_point_bonus: _,
        hp_point: _,
        hp_point_bonus: _,
        dex_point: _,
        dex_point_bonus: _,
        mp_point: _,
        mp_point_bonus: _,
        int_point: _,
        int_point_bonus: _,
        fire_resist: _,
        cold_resist: _,
        light_resist: _,
        magic_resist: _,
        disease_resist: _,
        poison_resist: _,
        dagger_r: _,
        sword_r: _,
        axe_r: _,
        mace_r: _,
        spear_r: _,
        bow_r: _,
        skill_tree_point1: _,
        skill_tree_point2: _,
        skill_tree_point3: _,
        skill_point_master: _,
    } = shown;
    // The 45 members of the struct of client 17.0.0: none is a position, an account or a bank.
    assert_eq!(player_gold, CARRIED, "the gold in the hands, K305 (2)");
    let bag: Vec<_> = player_inventory_info
        .iter()
        .map(|slot| (slot.slot_number, slot.item_num))
        .collect();
    assert_eq!(bag, [(0, SWORD.0)], "the bag without the bank");
}

#[tokio::test]
async fn nobody_looks_at_oneself() {
    let (mut b, _other, _pawn) = two_players().await;
    let own = b.player().name.clone();
    b.look_refused(&by_name(&own), Reason::SelfTarget);
}

/// A pawn is picked, so it has to be in sight; a name reaches over the map.
#[tokio::test]
async fn a_picked_player_out_of_sight_is_too_far() {
    let (mut b, other, pawn) = two_players().await;
    b.h.move_to(other, VIEWER + Vec3::X * 60_000.0);
    b.h.update();
    b.look_refused(&pawn, Reason::DistanceError);
    assert!(b.look(&by_name(NAME)).is_ok());
}

#[tokio::test]
async fn two_requests_in_one_tick_take_one_scroll() {
    let (mut b, _other, _pawn) = two_players().await;
    assert!(b.look(&by_name(NAME)).is_ok());
    assert_eq!(b.look_now(&by_name(NAME)), Err(Reason::Cooldown));
    assert_eq!(b.scrolls(), 1);
    // A refused look counts too, so names cannot be tried out quickly.
    assert_eq!(b.look(&by_name("Nobody")), Err(Reason::InvalidPlayer));
    assert_eq!(b.look_now(&by_name(NAME)), Err(Reason::Cooldown));
    assert_eq!(b.scrolls(), 1);
}

#[tokio::test]
async fn the_dead_do_not_look() {
    let (mut b, _other, _pawn) = two_players().await;
    b.player_mut().activity.posture = ro_protocol::enums::PlayerResHpType::PlayerUserDead;
    assert_eq!(b.look(&by_name(NAME)), Err(Reason::AuthorityError));
    assert_eq!(b.scrolls(), 2);
}

/// The switch is the character's: saved with it and loaded at its next entry (K258 (3); the column's own round
/// trip is `ro-db` `the_equipment_setting_survives_a_new_login`). The login repeats the client's setting, which
/// writes nothing.
#[tokio::test]
async fn the_switch_survives_a_new_login() {
    let (mut b, other, _pawn) = two_players().await;
    b.other(other).name = "Kaan_9".to_owned();
    let login = b.h.zone_login("Ayse", VIEWER + Vec3::Y * 2_000.0).await;
    let stored = b.h.instance.player_id(login.character).unwrap();
    b.other(stored).name = NAME.to_owned();
    assert!(
        b.look(&by_name(NAME)).is_ok(),
        "vacuum guard: shown at first"
    );
    b.commit_scroll();

    b.h.instance
        .option_request(stored, OptionRpc::ShowEquipmentInfo(false));
    let snapshot = b.other(stored).snapshot();
    assert_eq!(snapshot.hides_equipment_info, Some(true));
    // The writer's part: the save reaches the stored row.
    ro_db::CharacterRepo::save_snapshot(b.h.characters.as_ref(), &snapshot)
        .await
        .unwrap();
    let entry = ro_db::CharacterRepo::load_entry(b.h.characters.as_ref(), login.character)
        .await
        .unwrap()
        .unwrap();
    assert!(entry.row.hides_equipment_info, "stored");
    // The next entry: the character as it is loaded from that row.
    let entered = common::player(&entry.row, 1);
    assert!(entered.equipment_info.is_hidden(), "loaded");
    b.other(stored).equipment_info = entered.equipment_info;
    // The client repeats its setting after the entry: nothing new to write.
    b.h.instance
        .option_request(stored, OptionRpc::ShowEquipmentInfo(false));
    assert_eq!(b.other(stored).snapshot().hides_equipment_info, None);
    assert_eq!(
        b.look(&by_name(NAME)).map(|_| ()),
        Err(Reason::DisabledEquipmentRequests)
    );
    assert_eq!(b.scrolls(), 1, "a hidden player costs no Watcher");
}

impl Bank {
    /// Commits the scroll of the last look; jobs of other kinds queued meanwhile (an entry's) are passed over.
    fn commit_scroll(&mut self) {
        loop {
            match self.jobs.try_recv() {
                Ok(PersistJob::ItemTxn(job)) => {
                    assert_eq!(job.record.character, self.h.character, "the asker's scroll");
                    job.done.send(Ok(())).unwrap();
                    self.h.tick();
                    return;
                }
                Ok(_) => {}
                Err(error) => panic!("the scroll's transaction is queued: {error:?}"),
            }
        }
    }
}
