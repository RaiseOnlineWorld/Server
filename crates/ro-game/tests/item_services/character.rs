//! The character services (Phase 4 Task 34; K206 (3), K208, K209): each request's checks and codes, the
//! one transaction that takes its item and changes the character, and what follows the commit.

#[path = "character/battle_points.rs"]
mod battle_points;
#[path = "character/class_left.rs"]
mod class_left;
#[path = "character/coupon.rs"]
mod coupon;
#[path = "character/effects.rs"]
mod effects;
#[path = "character/hand_over.rs"]
mod hand_over;
#[path = "character/job.rs"]
mod job;
#[path = "character/nation.rs"]
mod nation;
#[path = "character/refused.rs"]
mod refused;

use std::time::Duration;

use ro_content::test_support::ContentBuilder;
use ro_content::{CharacterClass, ClassStart, Nation, PlayerClass, Race, ValueStatus};
use ro_db::{
    CharacterRepo, IdentityChange, ItemRepo, ItemTxnRecord, ResetPoints, ServiceChange,
    StoredIdentity,
};
use ro_game::item::{Container, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::PersistJob;
use ro_game::player::Player;
use ro_protocol::enums::{AuthorityTypes, ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{FString, TcpMessage};
use ro_util::{AccountId, Clock, ItemId, ZoneId};

use crate::{SWORD, Services, flagged, held, inv, rows, services};

pub const NAME_SCROLL: ItemId = ItemId(810_410_200);
pub const NATION_SCROLL: ItemId = ItemId(810_410_500);
pub const RACE_SCROLL: ItemId = ItemId(810_411_700);
pub const ELITE: ItemId = ItemId(810_410_100);
pub const ROYAL: ItemId = ItemId(810_412_500);
/// `ServerEconomyReason::CharacterService`.
const REASON: i16 = 1007;
/// `EPremiumType`: Elite and Royal.
const ELITE_KIND: u8 = 1;
const ROYAL_KIND: u8 = 2;
/// 720 hours, the coupons' `duration`.
pub const COUPON_HOURS: i32 = 720;
const COUPON_S: i32 = COUPON_HOURS * 3600;
const COOLDOWN: Duration = Duration::from_secs(60);
const LEVEL: i32 = 60;
/// `2 x level - 18` (K184).
const FREE_SKILL: i32 = 102;
pub use effects::{COUNTERPARTS, FREE_SPRINT};

fn start(nation: Nation, race: Race, family: CharacterClass, class: PlayerClass) -> ClassStart {
    ClassStart {
        nation,
        ..crate::common::start(
            race,
            family,
            class,
            [70, 70, 60, 50, 40],
            (41, 21),
            ValueStatus::Observed,
        )
    }
}

/// The rows the services move between, beside the harness's own (a male orc warrior and mage), and the
/// premiums. `HumanWarriorFemale` has the counterpart's class but the other sex.
pub fn content_rows(builder: ContentBuilder) -> ContentBuilder {
    use CharacterClass::{Mage, Rogue, Warrior};
    [
        // A class no button of 106 names, though the content has it.
        start(
            Nation::Karus,
            Race::OrcPriestMale,
            Mage,
            PlayerClass::LunaskarMage,
        ),
        start(
            Nation::Karus,
            Race::OrcWarriorFemale,
            Warrior,
            PlayerClass::Warlord,
        ),
        start(
            Nation::Karus,
            Race::OrcRogueMale,
            Rogue,
            PlayerClass::BountyHunter,
        ),
        start(
            Nation::Elmorad,
            Race::HumanWarriorFemale,
            Warrior,
            PlayerClass::ProteanKnight,
        ),
        start(
            Nation::Elmorad,
            Race::HumanWarriorBarbar,
            Warrior,
            PlayerClass::ProteanKnight,
        ),
    ]
    .into_iter()
    .fold(
        nation::area_skills(effects::skills(builder)),
        ContentBuilder::class_start,
    )
    .class_coefficient(crate::common::coefficient(
        PlayerClass::LunaskarMage,
        0.0010,
        0.0018,
        0.0,
    ))
    .class_coefficient(crate::common::coefficient(
        PlayerClass::ProteanKnight,
        0.0026,
        0.0,
        0.003,
    ))
    .with_premiums()
}

fn busy(s: &mut Services) {
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsFish;
}

const NAME: &str = "Newname";

fn scroll(item: ItemId) -> ItemInstance {
    held(1, item, 1)
}

/// A level-60 orc warrior with the scroll `item` in slot 3.
async fn with(item: ItemId) -> Services {
    let mut s = services().await;
    s.set_items(&[(inv(3), scroll(item))]);
    s.player_mut().level = LEVEL;
    let p = s.player();
    // Vacuum guard of every nation, race and job below.
    assert_eq!(
        (p.nation, p.race, p.class),
        (Nation::Karus, Race::OrcWarriorMale, PlayerClass::Warlord)
    );
    s
}

fn stored() -> StoredIdentity {
    StoredIdentity {
        nation: 1,
        race: 8,
        class: 106,
    }
}

fn state(p: &Player) -> (String, Nation, Race, PlayerClass) {
    (p.name.clone(), p.nation, p.race, p.class)
}

fn ask_name(s: &mut Services, name: &str) {
    s.social_rpc(&social::ServerCharacterNameChangeRequestParams {
        new_character_name: Some(FString::new(name)),
    });
}

fn ask_nation(s: &mut Services, nation: Nation) {
    s.social_rpc(&social::ServerCharacterNationChangeRequestParams {
        new_character_nation: Some(nation),
    });
}

fn ask_race(s: &mut Services, race: Race) {
    s.social_rpc(&social::ServerCharacterRaceChangeRequestParams {
        new_character_race: Some(race),
    });
}

fn press_job(s: &mut Services, button: i32) {
    s.social_rpc(&social::JobChangeRequestParams {
        i_job_index: Some(button),
    });
}

/// The name results since `mark`: code, name, slot.
fn names(s: &Services, mark: usize) -> Vec<(i32, String, i32)> {
    s.controller_calls::<social::ClientCharacterNameChangeResultParams>(mark)
        .into_iter()
        .map(|p| {
            (
                p.i_result_code.unwrap_or(0),
                p.new_character_name.unwrap().to_text().unwrap(),
                p.used_coupon_slot.unwrap_or(0),
            )
        })
        .collect()
}

type NationResult = (i32, Option<Nation>, Option<Race>, Option<PlayerClass>, i32);

fn nations(s: &Services, mark: usize) -> Vec<NationResult> {
    s.controller_calls::<social::ClientCharacterNationChangeResultParams>(mark)
        .into_iter()
        .map(|p| {
            (
                p.i_result_code.unwrap_or(0),
                p.new_character_nation,
                p.new_character_race,
                p.new_character_class,
                p.used_coupon_slot.unwrap_or(0),
            )
        })
        .collect()
}

fn races(s: &Services, mark: usize) -> Vec<(i32, Option<Race>, i32)> {
    s.controller_calls::<social::ClientCharacterRaceChangeResultParams>(mark)
        .into_iter()
        .map(|p| {
            (
                p.i_result_code.unwrap_or(0),
                p.new_character_race,
                p.used_coupon_slot.unwrap_or(0),
            )
        })
        .collect()
}

fn jobs(s: &Services, mark: usize) -> Vec<(i32, Option<PlayerClass>, Option<Race>, i32)> {
    s.controller_calls::<social::ClientCharacterJobChangeResultParams>(mark)
        .into_iter()
        .map(|p| {
            (
                p.i_result_code.unwrap_or(0),
                p.new_character_class,
                p.new_character_race,
                p.used_coupon_slot.unwrap_or(0),
            )
        })
        .collect()
}

/// `record` takes the one scroll and logs it.
fn took(record: &ItemTxnRecord, item: ItemId) {
    assert_eq!(rows(record), (vec![(item.0, -1, REASON)], vec![]));
    assert_eq!(record.gold, None);
}

/// Wears a sword in slot 6 of the equipment.
fn wear(s: &mut Services) {
    let at = SlotRef::new(Container::Equipment, 6).unwrap();
    s.player_mut()
        .inventory
        .place(at, held(9, SWORD, 1), false)
        .unwrap();
}

// covers: rpc:SocialSystemComponent_C.Server_CharacterNameChangeRequest rpc:SocialSystemComponent_C.Client_CharacterNameChangeResult
#[tokio::test]
async fn a_new_name_takes_its_scroll_and_follows_the_commit() {
    let mut s = with(NAME_SCROLL).await;
    let old = s.player().name.clone();
    let mark = s.mark();
    ask_name(&mut s, NAME);
    assert_eq!(s.player().name, old, "nothing before the commit");
    assert_eq!(names(&s, mark), [], "no result before the commit");
    let record = s.answer(Ok(()));
    took(&record, NAME_SCROLL);
    assert_eq!(
        record.service.as_deref(),
        Some(&ServiceChange::Name {
            from: old,
            to: NAME.to_owned(),
        })
    );
    assert_eq!(s.player().name, NAME);
    assert_eq!(s.items(), []);
    assert_eq!(names(&s, mark), [(0, NAME.to_owned(), 3)]);
}

/// The merchant and the orders of a character stand under its name: the market reads it again after the commit.
#[tokio::test]
async fn the_market_reads_a_new_name() {
    use crate::link::{Market, ports_to};
    let mut s = with(NAME_SCROLL).await;
    let market = std::sync::Arc::new(Market::default());
    s.told_world.social.set(ports_to(market.clone())).unwrap();
    let me = s.player().character;
    let told = || {
        let asks = market.0.lock().unwrap();
        let is_mine = |ask: &&ro_game::social::MarketCommand| matches!(ask, ro_game::social::MarketCommand::Reread(who) if *who == me);
        asks.iter().filter(is_mine).count()
    };
    ask_name(&mut s, NAME);
    assert_eq!(told(), 0, "nothing before the commit");
    s.answer(Ok(()));
    assert_eq!(told(), 1);
}

#[tokio::test]
async fn a_name_is_refused_with_the_clients_codes() {
    type Change = fn(&mut Services);
    let none: Change = |_| {};
    let cases: [(&str, &str, Change, i32); 9] = [
        ("two characters", "ab", none, 1),
        ("21 characters", "abcdefghijklmnopqrstu", none, 1),
        ("a space", "new name", none, 2),
        ("another alphabet", "n\u{e4}me", none, 2),
        ("no scroll", NAME, |s| s.set_items(&[]), 4),
        (
            "another scroll",
            NAME,
            |s| {
                s.set_items(&[(inv(3), scroll(RACE_SCROLL))]);
            },
            4,
        ),
        (
            "a protected scroll",
            NAME,
            |s| {
                let sealed = flagged(scroll(NAME_SCROLL), ItemFlag::ItemFlagSealedSoulbound);
                s.set_items(&[(inv(3), sealed)]);
            },
            4,
        ),
        ("fishing", NAME, busy, 5),
        ("its own name", "", none, 3),
    ];
    for (what, name, change, code) in cases {
        let mut s = with(NAME_SCROLL).await;
        change(&mut s);
        let before = (state(s.player()), s.items());
        let name = if name.is_empty() {
            before.0.0.clone()
        } else {
            name.to_owned()
        };
        let mark = s.mark();
        ask_name(&mut s, &name);
        assert_eq!(names(&s, mark), [(code, before.0.0.clone(), -1)], "{what}");
        s.no_job();
        assert_eq!((state(s.player()), s.items()), before, "{what}");
    }
    // Vacuum guard: the bounds themselves pass.
    for name in ["abc", "abcdefghijklmnopqrst"] {
        let mut s = with(NAME_SCROLL).await;
        ask_name(&mut s, name);
        s.answer(Ok(()));
        assert_eq!(s.player().name, name);
    }
}

#[tokio::test]
async fn a_name_in_use_keeps_the_scroll() {
    for (failure, code) in [
        (ItemTxnFailure::NameTaken, 3),
        (ItemTxnFailure::Conflict, 6),
    ] {
        let mut s = with(NAME_SCROLL).await;
        let old = s.player().name.clone();
        let mark = s.mark();
        ask_name(&mut s, NAME);
        s.answer(Err(failure));
        assert_eq!(names(&s, mark), [(code, old.clone(), -1)]);
        assert_eq!(s.player().name, old);
        assert_eq!(s.items(), [(inv(3), scroll(NAME_SCROLL))]);
    }
}

/// Two requests at once: with two scrolls and different services the second still waits.
#[tokio::test]
async fn a_second_service_waits_for_the_first() {
    let mut s = with(NAME_SCROLL).await;
    s.set_items(&[
        (inv(3), scroll(NAME_SCROLL)),
        (inv(4), held(2, NAME_SCROLL, 1)),
        (inv(5), held(3, RACE_SCROLL, 1)),
    ]);
    let mark = s.mark();
    ask_name(&mut s, NAME);
    s.rest();
    ask_name(&mut s, "Othername");
    s.rest();
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.rest();
    press_job(&mut s, 3);
    assert_eq!(names(&s, mark).iter().map(|r| r.0).collect::<Vec<_>>(), [5]);
    assert_eq!(races(&s, mark).iter().map(|r| r.0).collect::<Vec<_>>(), [7]);
    assert_eq!(jobs(&s, mark).iter().map(|r| r.0).collect::<Vec<_>>(), [5]);
    s.answer(Ok(()));
    s.no_item_job();
    assert_eq!(s.player().name, NAME);
    assert_eq!(s.items().len(), 2, "one scroll is gone");
}

// covers: rpc:SocialSystemComponent_C.Server_CharacterNationChangeRequest rpc:SocialSystemComponent_C.Client_CharacterNationChangeResult
#[tokio::test]
async fn a_new_nation_moves_the_account() {
    let mut s = with(NATION_SCROLL).await;
    let account: AccountId = s.player().account;
    let mark = s.mark();
    ask_nation(&mut s, Nation::Elmorad);
    let record = s.answer(Ok(()));
    took(&record, NATION_SCROLL);
    let Some(ServiceChange::Nation { from, change, exit }) = record.service.as_deref() else {
        panic!("a nation change, got {:?}", record.service);
    };
    assert_eq!(*from, stored());
    // K411 (12): the account's characters on a Karus map go to the Elmorad town of Dorion.
    let zones = &s.h.instance.content().zones;
    let dorion = zones.default_level(ZoneId(7000)).unwrap();
    let town = zones
        .start_point(&dorion.level_path, Nation::Elmorad)
        .unwrap();
    let karus = zones
        .start_point(&dorion.level_path, Nation::Karus)
        .unwrap();
    assert_ne!(town.location_cm, karus.location_cm, "vacuum guard");
    assert_eq!(
        *exit,
        ro_db::NationMapExit {
            zones: vec![2000, 3000],
            zone: 7000,
            position: town.location_cm.round().as_ivec3().to_array(),
        }
    );
    let IdentityChange::Nation {
        account: moved,
        nation,
        races: mapping,
        ..
    } = change
    else {
        panic!("the whole account, got {change:?}");
    };
    assert_eq!((*moved, *nation), (account, 2));
    {
        let changes = s.told_world.changes.lock().unwrap();
        let told: Vec<_> = changes.iter().map(|c| (c.character, c.nation)).collect();
        assert_eq!(told, [(s.player().character, 2)], "World hears it once");
    }
    let mine = mapping.iter().find(|m| m.from == 8).unwrap();
    assert_eq!((mine.race, mine.class), (10, 206), "the man, not the woman");
    let (_, nation, race, class) = state(s.player());
    assert_eq!(
        (nation, race, class),
        (
            Nation::Elmorad,
            Race::HumanWarriorBarbar,
            PlayerClass::ProteanKnight
        )
    );
    assert_eq!(
        nations(&s, mark),
        [(0, Some(nation), Some(race), Some(class), 3)]
    );
    // The self state is long enough for the compressed envelope.
    let resynced = s.h.tcp.drain().await.into_iter().find_map(|msg| {
        let msg = match msg {
            TcpMessage::ZlibEnvelopeS2c(e) => *e.compressed_block,
            other => other,
        };
        match msg {
            TcpMessage::ActorSpawnSelfFull(state) => Some(state.character.player_class),
            _ => None,
        }
    });
    assert_eq!(resynced, Some(class), "the character resync");
}

#[tokio::test]
async fn a_nation_is_refused_with_the_clients_codes() {
    type Change = fn(&mut Services);
    let none: Change = |_| {};
    let cases: [(&str, Nation, Change, i32); 5] = [
        ("its own", Nation::Karus, none, 1),
        ("no nation", Nation::None, none, 7),
        ("no scroll", Nation::Elmorad, |s| s.set_items(&[]), 3),
        ("gear", Nation::Elmorad, wear, 5),
        ("fishing", Nation::Elmorad, busy, 6),
    ];
    for (what, nation, change, code) in cases {
        let mut s = with(NATION_SCROLL).await;
        change(&mut s);
        let before = (state(s.player()), s.items());
        let mark = s.mark();
        ask_nation(&mut s, nation);
        let kept = (
            code,
            Some(Nation::Karus),
            Some(Race::OrcWarriorMale),
            Some(PlayerClass::Warlord),
            -1,
        );
        assert_eq!(nations(&s, mark), [kept], "{what}");
        s.no_job();
        assert_eq!((state(s.player()), s.items()), before, "{what}");
    }
    // A mage has no counterpart in the test rows.
    let mut s = with(NATION_SCROLL).await;
    s.player_mut().race = Race::OrcMageMale;
    s.player_mut().class = PlayerClass::Archmage;
    let mark = s.mark();
    ask_nation(&mut s, Nation::Elmorad);
    assert_eq!(nations(&s, mark)[0].0, 7);
    s.no_job();
}

/// K252 (2): the database finds an unfinished quest of another character of the account. The scroll stays, the
/// client shows its own text about quests, and a line says whose quest it is.
#[tokio::test]
async fn a_nation_is_refused_while_another_character_has_a_quest() {
    let theirs = "Another character of your account has an unfinished quest.".to_owned();
    for (failure, code, said) in [
        (ItemTxnFailure::AccountQuests, 4, vec![(theirs, false)]),
        (ItemTxnFailure::Conflict, 7, Vec::new()),
    ] {
        let mut s = with(NATION_SCROLL).await;
        let before = (state(s.player()), s.items());
        let _ = s.lines().await;
        let mark = s.mark();
        ask_nation(&mut s, Nation::Elmorad);
        s.answer(Err(failure));
        let told = nations(&s, mark);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!((told[0].0, told[0].4), (code, -1));
        assert_eq!(s.lines().await, said);
        assert_eq!((state(s.player()), s.items()), before, "the scroll is kept");
        assert!(s.told_world.changes.lock().unwrap().is_empty());
        // Nothing holds the scroll any more: the next request pays with it.
        s.h.clock.advance(std::time::Duration::from_secs(2));
        ask_nation(&mut s, Nation::Elmorad);
        s.answer(Ok(()));
        assert_eq!((s.player().nation, s.items()), (Nation::Elmorad, vec![]));
    }
}

// covers: rpc:SocialSystemComponent_C.Server_CharacterRaceChangeRequest rpc:SocialSystemComponent_C.Client_CharacterRaceChangeResult
#[tokio::test]
async fn a_new_race_keeps_the_job() {
    let mut s = with(RACE_SCROLL).await;
    let mark = s.mark();
    ask_race(&mut s, Race::OrcWarriorFemale);
    let record = s.answer(Ok(()));
    took(&record, RACE_SCROLL);
    assert_eq!(
        record.service.as_deref(),
        Some(&ServiceChange::Identity {
            from: stored(),
            change: IdentityChange::Character {
                character: s.player().character,
                race: 15,
                class: 106,
                points: None,
            },
        })
    );
    let p = s.player();
    assert_eq!(
        (p.race, p.class),
        (Race::OrcWarriorFemale, PlayerClass::Warlord)
    );
    assert_eq!(races(&s, mark), [(0, Some(Race::OrcWarriorFemale), 3)]);
}

/// K411 (14), F 31017 / F 17293: after a gender change the look is the default one of the new race, in memory and in
/// the next save; the colours stay (`guessed`, RE-3.3).
#[tokio::test]
async fn a_new_race_takes_the_default_look() {
    let mut s = with(RACE_SCROLL).await;
    let chosen = ro_db::Appearance {
        skin_color_index: 2,
        eye_index: 3,
        hair_index: 4,
        hair_color: -5,
        head_tattoo_image_index: 1,
        mask_scalar: 40,
        fade_distance: 30,
        morph_array: vec![7; ro_db::MORPH_ARRAY_LEN],
        ..s.player().appearance.clone()
    };
    s.player_mut().appearance = chosen.clone();
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.answer(Ok(()));
    let content = s.h.instance.content();
    let expected = ro_content::creation::default_appearance(
        Race::OrcWarriorFemale,
        &content.appearance,
        &chosen,
    );
    assert_ne!(expected, chosen, "vacuum guard");
    let p = s.player();
    assert_eq!(p.race, Race::OrcWarriorFemale);
    assert_eq!(p.appearance, expected);
    assert_eq!(p.appearance.hair_color, -5, "the colours stay");
    assert_eq!(p.snapshot().appearance, expected, "the next save writes it");
}

/// R-ARCH-7 and K411 (14) (review r2-persistence-4, r2-lifecycle-3): the gender change's transaction writes the race
/// alone, so the default look is saved right after its commit, not at the next periodic save: a crash in between must
/// not leave the new race with the old race's look, which no login repairs.
#[tokio::test]
async fn a_gender_change_saves_the_default_look_at_once() {
    let mut s = with(RACE_SCROLL).await;
    let snapshots = |s: &mut Services| -> Vec<ro_db::Appearance> {
        std::iter::from_fn(|| s.jobs.try_recv().ok())
            .filter_map(|job| match job {
                PersistJob::Snapshot(snapshot) => Some(snapshot.appearance),
                _ => None,
            })
            .collect()
    };
    let chosen = ro_db::Appearance {
        hair_index: 4,
        mask_scalar: 40,
        morph_array: vec![7; ro_db::MORPH_ARRAY_LEN],
        ..s.player().appearance.clone()
    };
    s.player_mut().appearance = chosen.clone();
    s.h.tick();
    assert_eq!(
        snapshots(&mut s),
        [],
        "vacuum guard: no periodic save is due"
    );
    ask_race(&mut s, Race::OrcWarriorFemale);
    s.answer(Ok(()));
    s.h.tick();
    let saved = snapshots(&mut s);
    let p = s.player();
    assert_eq!(p.race, Race::OrcWarriorFemale, "vacuum guard: committed");
    assert_ne!(p.appearance, chosen, "vacuum guard: the look was reset");
    assert_eq!(saved, std::slice::from_ref(&p.appearance));
}

/// The look stays with a refused gender change and with any other service.
#[tokio::test]
async fn only_a_gender_change_resets_the_look() {
    let mut s = with(RACE_SCROLL).await;
    let chosen = ro_db::Appearance {
        hair_index: 4,
        mask_scalar: 40,
        ..s.player().appearance.clone()
    };
    s.player_mut().appearance = chosen.clone();
    ask_race(&mut s, Race::HumanWarriorBarbar);
    s.no_job();
    assert_eq!(s.player().appearance, chosen, "the other nation is refused");
    s.rest();
    press_job(&mut s, 3);
    s.answer(Ok(()));
    assert_eq!(s.player().class, PlayerClass::Archmage, "vacuum guard");
    assert_eq!(s.player().appearance, chosen, "a job change");
}

#[tokio::test]
async fn a_race_is_refused_with_the_clients_codes() {
    type Change = fn(&mut Services);
    let none: Change = |_| {};
    let female = Race::OrcWarriorFemale;
    let cases: [(&str, Race, Change, i32); 6] = [
        ("its own", Race::OrcWarriorMale, none, 3),
        ("the other nation", Race::HumanWarriorBarbar, none, 5),
        ("another job", Race::OrcMageMale, none, 6),
        ("no scroll", female, |s| s.set_items(&[]), 2),
        ("gear", female, wear, 1),
        ("fishing", female, busy, 7),
    ];
    for (what, race, change, code) in cases {
        let mut s = with(RACE_SCROLL).await;
        change(&mut s);
        let before = (state(s.player()), s.items());
        let mark = s.mark();
        ask_race(&mut s, race);
        assert_eq!(
            races(&s, mark),
            [(code, Some(Race::OrcWarriorMale), -1)],
            "{what}"
        );
        s.no_job();
        assert_eq!((state(s.player()), s.items()), before, "{what}");
    }
}

/// The T27 race (review C1) for the services: the commit's answer is lost, so the player is
/// disconnected and its final save, built from memory's old state, runs after the transaction. Where
/// the transaction committed, the new name, nation, race, class and points stay.
#[tokio::test]
async fn no_save_undoes_a_service_whose_outcome_is_unknown() {
    type Ask = fn(&mut Services);
    let asks: [(&str, ItemId, Ask); 4] = [
        ("name", NAME_SCROLL, |s| ask_name(s, NAME)),
        ("nation", NATION_SCROLL, |s| ask_nation(s, Nation::Elmorad)),
        ("race", RACE_SCROLL, |s| ask_race(s, Race::OrcWarriorFemale)),
        ("job", NAME_SCROLL, |s| press_job(s, 3)),
    ];
    for (what, item, ask) in asks {
        let mut s = with(item).await;
        s.player_mut().stats.strength = 200;
        ask(&mut s);
        let job = s.next_item_job();
        job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
        s.h.tick();
        let final_save = std::iter::from_fn(|| s.jobs.try_recv().ok())
            .find_map(|job| match job {
                PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
                _ => None,
            })
            .expect("the disconnect's final save");
        let repo = std::sync::Arc::clone(&s.h.characters);
        let id = s.h.character;
        let before = repo.load(id).await.unwrap().unwrap();
        // The service part of the transaction: the test's items are not in the repository.
        let record = ItemTxnRecord {
            ops: Vec::new(),
            log: Vec::new(),
            ..job.record
        };
        repo.apply_txn(&record).await.unwrap();
        let committed = repo.load(id).await.unwrap().unwrap();
        assert_ne!(committed, before, "{what}: vacuum guard");
        repo.save_snapshot(&final_save).await.unwrap();
        let after = repo.load(id).await.unwrap().unwrap();
        assert_eq!(
            (&after.name, after.nation, after.race, after.class),
            (
                &committed.name,
                committed.nation,
                committed.race,
                committed.class
            ),
            "{what}"
        );
        assert_eq!(after.level, LEVEL, "{what}: vacuum guard, the save writes");
        let points = |r: &ro_db::CharacterRow| (r.strength, r.stat_points, r.skill_points);
        if what == "job" {
            assert_eq!(points(&after), points(&committed), "the reset stays");
        } else if after.class == before.class {
            assert_eq!(after.strength, 200, "{what}: vacuum guard, the save writes");
        }
    }
}
