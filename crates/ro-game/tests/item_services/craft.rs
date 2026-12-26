//! The craft (Phase 4 Task 32): start and cancel, the craft with every refusal of the official body in its
//! order, the experience and the cooldown, the GM's change.

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use ro_content::{BonusKind, ChannelRule};
use ro_game::craft::exchange;
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_protocol::enums::{
    AuthorityTypes, CraftSytemType, ItemFlag, MerchantState, PlayerResHpType,
};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::Gold;

use crate::profession_rows::{
    ALCHEMY, BAG, BAG_RECIPE, BLADE, BROKEN, COAL, COOKING, CRAFT_CODES, DUST, FULL, HARD, HIDDEN,
    ORE, PLAIN, PRICE, UNLISTED,
};
use crate::{PURSE, Services, asset, held, inv, rows, services, services_on, services_with};
use ro_game::server_number::ServerNumber;

/// Five ore, one coal; the craft was started 40 seconds ago.
pub async fn ready() -> Services {
    ready_on(ServerNumber::DEVELOPMENT).await
}

/// [`ready`] on the game server numbered `server`.
async fn ready_on(server: ServerNumber) -> Services {
    let mut s = services_on(server).await;
    s.set_items(&materials(5, 1));
    s.social_rpc(&social::ServerCraftingStartParams::default());
    s.h.clock.advance(Duration::from_secs(40));
    s.h.tick();
    s
}

pub fn materials(ore: u32, coal: u32) -> Vec<(ro_game::item::SlotRef, ItemInstance)> {
    vec![(inv(0), held(1, ORE, ore)), (inv(3), held(2, COAL, coal))]
}

pub fn craft(path: &str) -> social::ServerRunCraftingExchangeParams {
    social::ServerRunCraftingExchangeParams {
        crafting_exchange_info: Some(asset(path)),
    }
}

/// The codes and the item numbers of every craft result since `mark`.
pub fn results(s: &Services, mark: usize) -> Vec<(i32, Vec<i32>)> {
    s.controller_calls::<social::ClientCraftExchangeResultParams>(mark)
        .into_iter()
        .map(|call| {
            let items = call.reward_item_array.unwrap_or_default();
            // The engine does not send a zero parameter.
            (
                call.i_result_code.unwrap_or(0),
                items.iter().map(|row| row.num).collect(),
            )
        })
        .collect()
}

/// Every experience record since `mark`: profession, change, total.
fn experience(s: &Services, mark: usize) -> Vec<(CraftSytemType, i64, i64)> {
    s.controller_calls::<social::ClientCraftSytemXpParams>(mark)
        .into_iter()
        .map(|call| {
            (
                call.craft_type.unwrap_or(CraftSytemType::None),
                call.new_xp.unwrap_or(0),
                call.current_xp.unwrap_or(0),
            )
        })
        .collect()
}

fn held_experience(s: &Services, kind: CraftSytemType) -> i64 {
    s.player().professions.get(kind).unwrap().experience
}

fn ticks(at: Timestamp) -> i64 {
    at.as_millisecond() * facts::UDP_DATE_TIME_TICKS_PER_MS + facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS
}

// covers: rpc:SocialSystemComponent_C.Server_CraftingStart rpc:SocialSystemComponent_C.Server_CraftingCancel
// covers: rpc:SocialSystemComponent_C.Client_CraftingProcessStatusChange
#[tokio::test]
async fn a_start_and_a_cancel_are_told_and_a_cancelled_craft_gives_nothing() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&social::ServerCraftingStartParams::default());
    s.social_rpc(&social::ServerCraftingCancelParams {});
    let told: Vec<bool> = s
        .controller_calls::<social::ClientCraftingProcessStatusChangeParams>(mark)
        .iter()
        .map(|call| call.b_status)
        .collect();
    assert_eq!(told, [true, false]);
    s.social_rpc(&craft(PLAIN));
    assert_eq!(results(&s, mark), [(12, vec![])], "not started");
    s.no_item_job();
    assert_eq!(s.items(), materials(5, 1));
}

// covers: rpc:SocialSystemComponent_C.Server_RunCraftingExchange rpc:SocialSystemComponent_C.Client_CraftExchangeResult
// covers: rpc:SocialSystemComponent_C.Client_CraftSytemXp rpc:SocialSystemComponent_C.Client_CraftTimeDurationChange
#[tokio::test]
async fn a_craft_turns_the_materials_into_the_reward_in_one_exchange() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    assert_eq!(results(&s, mark), [], "nothing before the commit");
    assert_eq!(held_experience(&s, ALCHEMY), 0);
    let ends_at = s.now() + SignedDuration::from_mins(60);
    let record = s.answer(Ok(()));
    let (give, remove, gold) = CRAFT_CODES;
    assert_eq!(
        rows(&record),
        (
            vec![
                (ORE.0, -2, remove),
                (COAL.0, -1, remove),
                (BLADE.0, 1, give)
            ],
            vec![(-PRICE, gold)]
        )
    );
    let blade = s
        .items()
        .into_iter()
        .find(|(_, item)| item.item == BLADE)
        .unwrap()
        .1;
    assert_eq!((blade.amount, blade.duration), (1, 9));
    assert_eq!(s.item(inv(0)).unwrap().amount, 3, "three ore are left");
    assert_eq!(s.player().gold, Gold(PURSE.0 - PRICE));
    // The experience: 12, or 24 on the one roll in 10,001 that doubles it.
    let gained = held_experience(&s, ALCHEMY);
    assert!(gained == 12 || gained == 24, "{gained}");
    assert_eq!(experience(&s, mark), [(ALCHEMY, gained, gained)]);
    let cooldowns = s.controller_calls::<social::ClientCraftTimeDurationChangeParams>(mark);
    assert_eq!(cooldowns.len(), 1);
    assert_eq!(cooldowns[0].craft_type, Some(ALCHEMY));
    assert_eq!(cooldowns[0].time_duration, Some(ticks(ends_at)));
    assert_eq!(results(&s, mark), [(0, vec![BLADE.0])]);
    let saved = s.player().snapshot().professions.unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].crafting_type, saved[0].experience), (8, gained));
    assert_eq!(saved[0].cooldown_ends_at, Some(ends_at));
    // What the client is told at its next entry (the answer of GetServerQuest).
    let info = s
        .player()
        .quest_state(&Default::default())
        .2
        .new_craft_info
        .unwrap();
    assert_eq!(info.len(), 19);
    assert_eq!(
        (info[8].c_xp, info[8].time_duration),
        (gained, ticks(ends_at))
    );

    // Anti-dupe: the start is used up.
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    assert_eq!(
        results(&s, mark),
        [(14, vec![])],
        "the cooldown comes first"
    );
    s.no_item_job();
}

#[tokio::test]
async fn a_craft_asked_for_twice_before_its_commit_is_carried_out_once() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&craft(FULL));
    s.social_rpc(&craft(FULL));
    assert_eq!(results(&s, mark), [(1, vec![])], "an Exchange waits");
    s.answer(Ok(()));
    s.no_item_job();
    s.social_rpc(&craft(FULL));
    let codes: Vec<i32> = results(&s, mark).iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [1, 0, 12], "a new craft needs a new start");
    s.no_item_job();
}

#[tokio::test]
async fn a_recipe_that_gives_all_gives_every_reward_and_one_of_the_extra_list() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&craft(FULL));
    s.answer(Ok(()));
    let mut counts: BTreeMap<i32, u32> = BTreeMap::new();
    for (_, item) in s.items() {
        *counts.entry(item.item.0).or_default() += item.amount;
    }
    assert_eq!(
        counts,
        BTreeMap::from([(ORE.0, 3), (BLADE.0, 1), (DUST.0, 4)])
    );
    assert_eq!(results(&s, mark), [(0, vec![BLADE.0, DUST.0, DUST.0])]);
    let cooldown = s
        .player()
        .professions
        .get(ALCHEMY)
        .unwrap()
        .cooldown_ends_at;
    assert_eq!(cooldown, None, "no TimeMinutes, no cooldown");
}

#[tokio::test]
async fn a_refused_exchange_takes_nothing_and_gives_the_cooldown_back() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    let cooldown = |s: &Services| {
        s.player()
            .professions
            .get(ALCHEMY)
            .unwrap()
            .cooldown_ends_at
    };
    assert!(
        cooldown(&s).is_some(),
        "a save while the Exchange waits carries the cooldown"
    );
    s.answer(Err(ItemTxnFailure::Stale));
    assert_eq!(cooldown(&s), None);
    assert_eq!(s.items(), materials(5, 1));
    assert_eq!(s.player().gold, PURSE);
    assert_eq!(held_experience(&s, ALCHEMY), 0);
    assert_eq!(results(&s, mark), [(7, vec![])]);
}

/// A single item is given once, whatever `Amount` says (`guessed`): 720 is the bag's duration.
#[tokio::test]
async fn a_single_item_with_an_amount_is_given_as_one_piece() {
    let mut s = ready().await;
    let mark = s.mark();
    s.social_rpc(&craft(BAG_RECIPE));
    let record = s.answer(Ok(()));
    assert!(rows(&record).0.contains(&(BAG.0, 1, CRAFT_CODES.0)));
    let items = s.items();
    let bag = items.iter().find(|(_, item)| item.item == BAG).unwrap().1;
    assert_eq!((bag.amount, bag.duration), (1, 720));
    assert_eq!(results(&s, mark), [(0, vec![BAG.0])]);
}

/// A channel whose rule row switches crafting off answers nothing, as the body's own switch does.
#[tokio::test]
async fn a_channel_without_crafting_crafts_nothing() {
    for (is_row_enable, is_off) in [(true, true), (false, false)] {
        let mut s = services_with(ChannelRule {
            is_row_enable,
            is_crafting_disabled: true,
            ..ChannelRule::default()
        })
        .await;
        s.set_items(&materials(5, 1));
        s.social_rpc(&social::ServerCraftingStartParams::default());
        s.h.clock.advance(Duration::from_secs(40));
        let mark = s.mark();
        s.social_rpc(&craft(PLAIN));
        assert_eq!(s.player().has_pending_txn(), !is_off);
        assert_eq!(results(&s, mark), []);
    }
}

/// Every refusal, by the first check that fails; nothing is taken. Only a recipe that does not exist is
/// a request no client sends.

#[tokio::test]
async fn a_craft_is_refused_with_the_code_of_the_first_check_that_fails() {
    type Change = fn(&mut Services);
    let cases: [(&str, &str, Change, i32); 20] = [
        ("no such recipe", "/Game/No.No", |_| {}, 1),
        (
            "dead",
            PLAIN,
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead,
            1,
        ),
        (
            "at a stall",
            PLAIN,
            |s| s.player_mut().activity.merchant = MerchantState::MerchantStateSelling,
            1,
        ),
        (
            "cooling down",
            PLAIN,
            |s| {
                let ends_at = s.now() + SignedDuration::from_secs(5);
                s.player_mut()
                    .professions
                    .set_cooldown(ALCHEMY, Some(ends_at));
            },
            14,
        ),
        (
            "on a mount",
            PLAIN,
            |s| s.player_mut().activity.mount_item = 700_010_000,
            11,
        ),
        (
            "cancelled",
            PLAIN,
            |s| s.player_mut().professions.set_started_at(None),
            12,
        ),
        // 40 s × 0.75 = 30 s: 29 are too few.
        (
            "too early",
            PLAIN,
            |s| {
                let started_at = s.now().as_second() - 29;
                s.player_mut().professions.set_started_at(Some(started_at));
            },
            13,
        ),
        ("character level", HARD, |s| s.player_mut().level = 9, 15),
        (
            "profession level",
            HARD,
            |s| {
                s.player_mut().professions.set_experience(ALCHEMY, 99);
            },
            8,
        ),
        (
            "other profession",
            HARD,
            |s| {
                s.player_mut().professions.set_experience(COOKING, 499);
            },
            8,
        ),
        ("weight", PLAIN, |s| s.player_mut().weight.carried = 98, 2),
        ("gold", PLAIN, |s| s.player_mut().gold = Gold(PRICE - 1), 3),
        (
            "full",
            PLAIN,
            |s| {
                let mut items = materials(5, 1);
                // 32 slots; one reward asks for two free ones.
                items.extend((4..32).map(|i| (inv(i), held(i64::from(i) + 10, COAL, 1))));
                items.push((inv(1), held(99, COAL, 1)));
                s.set_items(&items);
            },
            9,
        ),
        ("too few", PLAIN, |s| s.set_items(&materials(1, 1)), 5),
        (
            "missing",
            PLAIN,
            |s| s.set_items(&[(inv(0), held(1, ORE, 5))]),
            6,
        ),
        (
            "test shop material",
            PLAIN,
            |s| {
                let mut items = materials(5, 1);
                items[0].1.is_test_shop_item = true;
                s.set_items(&items);
            },
            7,
        ),
        (
            "protected material",
            PLAIN,
            |s| {
                let mut items = materials(5, 1);
                items[0].1.flag = ItemFlag::ItemFlagSealedNone;
                s.set_items(&items);
            },
            7,
        ),
        ("rates", BROKEN, |_| {}, 7),
        ("a recipe of another server's list", UNLISTED, |_| {}, 1),
        ("a recipe that is switched off", HIDDEN, |_| {}, 1),
    ];
    for (what, path, change, code) in cases {
        let mut s = ready().await;
        let player = s.player_mut();
        player.level = 50;
        player.professions.set_experience(ALCHEMY, 100);
        player.professions.set_experience(COOKING, 500);
        change(&mut s);
        let (items, gold) = (s.items(), s.player().gold);
        let mark = s.mark();
        s.social_rpc(&craft(path));
        assert_eq!(results(&s, mark), [(code, vec![])], "{what}");
        s.no_item_job();
        let is_malformed = [UNLISTED, HIDDEN].contains(&path) || what == "no such recipe";
        assert_eq!(
            (
                s.violations("malformed_packet"),
                s.violations("unexpected_message")
            ),
            (f64::from(u8::from(is_malformed)), 0.0),
            "{what}"
        );
        assert_eq!((s.items(), s.player().gold), (items, gold), "{what}");
    }
}

/// G-P8-63, data review N-4: the recipe list a server offers follows its own number (`server_id`), as its
/// clients' crafting windows do, not one setting all servers of a database share. Server 1 offers the
/// AArvad list, server 4 the Galantis list; the non-career list is offered by both.
#[tokio::test]
async fn two_servers_offer_their_own_recipe_lists() {
    /// `ECraftExchangeResultCode` of a recipe the window does not show.
    const NOT_OFFERED: i32 = 1;
    let galantis = ServerNumber::new(4).unwrap();
    for (server, path, offered) in [
        (ServerNumber::DEVELOPMENT, UNLISTED, false),
        (ServerNumber::DEVELOPMENT, FULL, true),
        (galantis, UNLISTED, true),
        (galantis, FULL, false),
        // Vacuum guard: the list every server has.
        (ServerNumber::DEVELOPMENT, PLAIN, true),
        (galantis, PLAIN, true),
    ] {
        let what = format!("{path} on server {server}");
        let mut s = ready_on(server).await;
        let mark = s.mark();
        s.social_rpc(&craft(path));
        if offered {
            s.answer(Ok(()));
            let (code, given) = results(&s, mark).pop().unwrap();
            assert_eq!(code, 0, "{what}");
            assert!(given.contains(&BLADE.0), "{what}: {given:?}");
        } else {
            assert_eq!(results(&s, mark), [(NOT_OFFERED, vec![])], "{what}");
            s.no_item_job();
            assert_eq!(s.items(), materials(5, 1), "{what}");
        }
    }
}

/// K374 (4), P8-N4-1: a server whose `game.game_server.crafting_recipe_list` is set offers the list of that
/// number, not its own; with NULL it offers its own number's list (the test above). Server 4 (Galantis)
/// set to 1 offers the AArvad list; server 1 set to 4 the Galantis list.
#[tokio::test]
async fn a_server_offers_the_recipe_list_its_row_names() {
    /// `ECraftExchangeResultCode` of a recipe the window does not show.
    const NOT_OFFERED: i32 = 1;
    /// `Set_DBInfo` 1 AArvad, 4 Galantis.
    const AARVAD: i16 = 1;
    const GALANTIS: i16 = 4;
    let galantis_as_aarvad = ServerNumber::new(4).unwrap().with_recipe_list(Some(AARVAD));
    let aarvad_as_galantis = ServerNumber::DEVELOPMENT.with_recipe_list(Some(GALANTIS));
    for (server, path, offered) in [
        (galantis_as_aarvad, FULL, true),
        (galantis_as_aarvad, UNLISTED, false),
        (aarvad_as_galantis, UNLISTED, true),
        (aarvad_as_galantis, FULL, false),
        // Vacuum guard: the list every server has.
        (galantis_as_aarvad, PLAIN, true),
        (aarvad_as_galantis, PLAIN, true),
    ] {
        let what = format!("{path} on {server:?}");
        let mut s = ready_on(server).await;
        let mark = s.mark();
        s.social_rpc(&craft(path));
        if offered {
            s.answer(Ok(()));
            let (code, given) = results(&s, mark).pop().unwrap();
            assert_eq!(code, 0, "{what}");
            assert!(given.contains(&BLADE.0), "{what}: {given:?}");
        } else {
            assert_eq!(results(&s, mark), [(NOT_OFFERED, vec![])], "{what}");
            s.no_item_job();
            assert_eq!(s.items(), materials(5, 1), "{what}");
        }
    }
}

/// The vacuum guard of the refusals: the same character passes the hard recipe, and gives up experience.
#[tokio::test]
async fn a_craft_that_meets_every_condition_gives_up_the_named_experience() {
    let mut s = ready().await;
    let player = s.player_mut();
    player.level = 10;
    player.professions.set_experience(ALCHEMY, 100);
    player.professions.set_experience(COOKING, 500);
    // Exactly the 30 seconds that are enough.
    let started_at = s.now().as_second() - 30;
    s.player_mut().professions.set_started_at(Some(started_at));
    let mark = s.mark();
    s.social_rpc(&craft(HARD));
    s.answer(Ok(()));
    let told = experience(&s, mark);
    assert_eq!(told.len(), 2);
    assert_eq!(told[0], (COOKING, -5, 495), "given up first");
    assert_eq!((told[1].0, told[1].2), (ALCHEMY, 100 + told[1].1));
    assert_eq!(results(&s, mark), [(0, vec![BLADE.0])]);
}

// covers: rpc:SocialSystemComponent_C.Server_CraftingXPManupulation
#[tokio::test]
async fn only_a_full_gm_changes_its_profession_experience() {
    let ask = |kind, amount, operation| social::ServerCraftingXpManupulationParams {
        c_type: Some(kind),
        xp_amount: Some(amount),
        manupulation_type: Some(operation),
    };
    let mut s = services().await;
    let mark = s.mark();
    s.social_rpc(&ask(ALCHEMY, 500, 1));
    assert_eq!(held_experience(&s, ALCHEMY), 0);
    assert_eq!(experience(&s, mark), []);
    assert_eq!(s.violations("unauthorized_gm"), 1.0);

    s.player_mut().authority = AuthorityTypes::AuthorityGameMaster;
    for request in [
        ask(ALCHEMY, 500, 1),
        ask(ALCHEMY, 25, 2),
        ask(ALCHEMY, -1_000, 2),
        ask(ALCHEMY, 0, 2),
        ask(ALCHEMY, 7, 3),
    ] {
        s.social_rpc(&request);
    }
    assert_eq!(
        experience(&s, mark),
        [(ALCHEMY, 0, 500), (ALCHEMY, 25, 525), (ALCHEMY, -1_000, 0)]
    );
    assert_eq!(s.violations("unauthorized_gm"), 1.0);
}

/// A bonus event for crafting raises the experience of the recipe by its percent (Phase 7 Task 24).
#[tokio::test]
async fn a_bonus_event_raises_the_experience_of_a_craft() {
    let mut s = ready().await;
    s.start_bonus(BonusKind::CraftingExperience, 50);
    s.social_rpc(&craft(PLAIN));
    s.answer(Ok(()));
    let gained = held_experience(&s, ALCHEMY);
    // 12 and 50 %, or twice that on the one roll in 10,001.
    assert!(gained == 18 || gained == 36, "{gained}");
}

/// A refused craft draws no seed of the instance's generator (M-5): the plan asks for one only once every
/// check passed.
#[tokio::test]
async fn a_refused_craft_draws_no_seed() {
    let mut s = ready().await;
    let viewer = s.h.viewer;
    let content = std::sync::Arc::new(crate::content(None, 0));
    let now = s.now();
    let recipe = content.professions.recipe(PLAIN).unwrap();
    let drawn = |s: &Services| {
        let mut seeds = 0;
        let placed = s.h.instance.player(viewer).unwrap();
        let planned = exchange::plan(placed, recipe, &content, now, || {
            seeds += 1;
            7
        });
        (planned.is_ok(), seeds)
    };
    assert_eq!(drawn(&s), (true, 1), "vacuum guard");
    s.set_items(&materials(1, 1));
    assert_eq!(drawn(&s), (false, 0));
}

/// A stunned player crafts nothing (M-4), as it gets no other item service.
#[tokio::test]
async fn a_stunned_player_crafts_nothing() {
    let mut s = ready().await;
    s.stun(Duration::from_secs(5));
    let mark = s.mark();
    s.social_rpc(&craft(PLAIN));
    assert_eq!(results(&s, mark), [(1, vec![])]);
    s.no_job();
    s.h.clock.advance(Duration::from_secs(6));
    s.h.tick();
    s.social_rpc(&craft(PLAIN));
    s.next_job();
}

// covers-skill: buff-206 buff-225
/// The crafting foods (Phase 5, after Task 15b): the speed potion is the process speed of the body, its
/// percent of the 40 s, at most 50 % (the byte's 100 ..= 150); a gathering speed scroll does nothing here.
// covers-skill: buff-225
#[tokio::test]
async fn the_crafting_speed_potion_shortens_a_craft_up_to_half() {
    use ro_game::buff::BuffType;
    let mut s = services().await;
    let seconds = |s: &Services| {
        let content = s.h.instance.content();
        let recipe = content.professions.recipe(PLAIN).unwrap();
        s.player().craft_seconds(recipe, content)
    };
    assert_eq!(seconds(&s), 40.0, "vacuum guard");
    crate::gathering::fed(&mut s, BuffType::GATHERING_SPEED, 100);
    assert_eq!(seconds(&s), 40.0, "not for crafting");
    crate::gathering::fed(&mut s, BuffType::CRAFTING_SPEED, 10);
    assert_eq!(seconds(&s), 36.0);

    let mut s = services().await;
    crate::gathering::fed(&mut s, BuffType::CRAFTING_SPEED, 80);
    assert_eq!(seconds(&s), 20.0, "the byte stops at 150");
}

// covers-skill: buff-209
/// The crafting experience food adds its percent of the recipe's experience: 12 + 50 % = 18, or twice that
/// on the one roll in 10,001.
// covers-skill: buff-209
#[tokio::test]
async fn the_crafting_experience_food_raises_what_a_craft_teaches() {
    use ro_game::buff::BuffType;
    let mut s = ready().await;
    crate::gathering::fed(&mut s, BuffType::CRAFTING_EXPERIENCE, 50);
    s.social_rpc(&craft(PLAIN));
    s.answer(Ok(()));
    let gained = held_experience(&s, ALCHEMY);
    assert!(gained == 18 || gained == 36, "{gained}");
}

// covers: rpc:ModularPlayerCharacter_C.Client_CraftingProcessSpeedChange
/// The client's process speed byte follows the crafting speed potion (K269 RE): 100 + its percent when it
/// starts, at most 150, and 100 when it ends; another food sends nothing.
#[tokio::test]
async fn the_client_is_told_the_process_speed_of_a_potion() {
    use ro_game::buff::{BuffEnd, BuffType};
    use ro_game::effect::Effect;
    use ro_game::unit::UnitRef;
    use ro_protocol::rpcs::modular_player_character_c as pawn;
    let told = |s: &Services, mark| -> Vec<Option<u8>> {
        s.pawn_calls::<pawn::ClientCraftingProcessSpeedChangeParams>(mark)
            .into_iter()
            .map(|call| call.speed_value)
            .collect()
    };
    let mut s = services().await;
    let mark = s.mark();
    crate::gathering::fed(&mut s, BuffType::CRAFTING_EXPERIENCE, 15);
    s.h.tick();
    assert_eq!(told(&s, mark), [], "vacuum guard: not for another food");
    crate::gathering::fed(&mut s, BuffType::CRAFTING_SPEED, 10);
    s.h.tick();
    assert_eq!(told(&s, mark), [Some(110)]);
    let unit = UnitRef::Player(s.h.viewer);
    let magic = s
        .player()
        .unit
        .buffs
        .get(BuffType::CRAFTING_SPEED)
        .unwrap()
        .magic;
    s.h.instance.apply(&mut vec![Effect::RemoveBuff {
        unit,
        kind: BuffType::CRAFTING_SPEED,
        magic,
        reason: BuffEnd::Cancelled,
    }]);
    s.h.tick();
    assert_eq!(told(&s, mark), [Some(110), Some(100)]);
    crate::gathering::fed(&mut s, BuffType::CRAFTING_SPEED, 80);
    s.h.tick();
    assert_eq!(told(&s, mark), [Some(110), Some(100), Some(150)]);
}
