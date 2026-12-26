//! The end of an attempt: the database's answers, the premium discount, the anvil's effect.

use ro_content::PremiumKind;
use ro_db::AccountPremium;
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_game::player::stats::ClanBonuses;
use ro_game::premium::Premiums;
use ro_game::upgrade::UpgradeRpc;
use ro_protocol::enums::EGameUpgradeErrorCodes as Code;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::{Clock, Gold, ItemSerial};

use super::fixture::*;

fn bracers() -> [(u16, ItemInstance); 2] {
    [(0, held(1, BRACERS_6, 1)), (1, held(2, COMMON_SCROLL, 1))]
}

/// The database refuses the attempt: nothing changed, the window hears that the smith is not ready, and
/// the player can try again. The rolled outcome is in no record.
#[tokio::test]
async fn a_refused_commit_changes_nothing_and_tells_no_outcome() {
    for roll in [0, 10_000] {
        let mut s = smith().await;
        s.set_items(&bracers());
        let before = s.state();
        let mark = s.mark();
        let job = s.attempt(&anvil(1, 0, &[1]), roll);
        s.answer(job, Err(ItemTxnFailure::Conflict));
        assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
        assert_eq!(
            s.names(mark),
            ["Client_UpgradeResultCallback", "ClinetUprageError"],
            "the same for both outcomes ({roll})"
        );
        let callback: pawn::ClientUpgradeResultCallbackParams = s.one(mark);
        assert_eq!(callback.result_code, Some(Code::UpgradeSteady));
        s.rest();
        let _job = s.attempt(&anvil(1, 0, &[1]), 0);
    }
}

/// The premium lowers the fee: 10 % of 8,000.
#[tokio::test]
async fn the_premium_lowers_the_fee() {
    let mut s = smith_with(content_with(|builder| builder.with_premiums())).await;
    s.set_items(&bracers());
    let now = jiff::Timestamp::from_millisecond(s.h.clock.unix_millis()).unwrap();
    let craft = AccountPremium {
        premium_type: 6,
        active_server: 0,
        expires_at: now + jiff::SignedDuration::from_hours(1),
        is_active: true,
    };
    let premiums = Premiums::from_stored(
        &[craft],
        now.as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert_eq!(premiums.active().unwrap().kind, PremiumKind(6));
    s.player_mut().premiums = premiums;
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    assert_eq!(job.record.gold.unwrap().delta.get(), -7_200);
}

/// Phase 6 Tasks 10 and 12 (audit A-4, P9-317): the clan's discount (`MarketDiscountBonusPercent`) is added
/// to the premium's percent (`0x1457BA9D0`): 5 % of 8,000 alone, 15 % beside the premium's 10 %.
#[tokio::test]
async fn the_clan_discount_lowers_the_fee_beside_the_premium() {
    let mut cases = 0;
    for (premium, fee) in [(false, 7_600), (true, 6_800)] {
        let mut s = smith_with(content_with(|builder| builder.with_premiums())).await;
        s.set_items(&bracers());
        if premium {
            let now = jiff::Timestamp::from_millisecond(s.h.clock.unix_millis()).unwrap();
            let craft = AccountPremium {
                premium_type: 6,
                active_server: 0,
                expires_at: now + jiff::SignedDuration::from_hours(1),
                is_active: true,
            };
            s.player_mut().premiums = Premiums::from_stored(
                &[craft],
                now.as_second(),
                ro_game::server_number::ServerNumber::DEVELOPMENT,
            );
        }
        s.player_mut().clan_bonuses = ClanBonuses {
            discount_percent: 5,
            ..ClanBonuses::default()
        };
        let job = s.attempt(&anvil(1, 0, &[1]), 0);
        assert_eq!(
            job.record.gold.unwrap().delta.get(),
            -fee,
            "premium {premium}"
        );
        cases += 1;
    }
    assert_eq!(cases, 2, "vacuum guard");
}

/// The effect goes to the owner after the commit and names the level's anvil; a request that names
/// none plays none.
// covers: rpc:ModularPlayerCharacter_C.ShowAnvilFx
#[tokio::test]
async fn the_anvil_plays_its_effect_for_the_owner() {
    let mut s = smith().await;
    for (roll, effect) in [(0, 1), (10_000, 0)] {
        s.set_items(&bracers());
        s.rest();
        let mark = s.mark();
        let mut request = anvil(1, 0, &[1]);
        request.anvil_actor = Some(level_actor("DorionAnvil_2"));
        let job = s.attempt(&request, roll);
        s.h.ack();
        assert!(s.names(mark).is_empty());
        s.answer(job, Ok(()));
        let shown: pawn::ShowAnvilFxParams = s.one(mark);
        assert_eq!(shown.succes.unwrap_or(0), effect);
        assert_eq!(s.names(mark).last(), Some(&"ShowAnvilFx"));
        assert!(shown.anvil.is_some_and(|anvil| anvil.net_guid != 0));
    }
    s.set_items(&bracers());
    s.rest();
    let mark = s.mark();
    let mut request = anvil(1, 0, &[1]);
    // A request that names no anvil: the nearest one is in reach, and no effect is played.
    request.anvil_actor = Some(ObjectRef::new(0));
    let job = s.attempt(&request, 0);
    s.answer(job, Ok(()));
    assert!(s.calls::<pawn::ShowAnvilFxParams>(mark).is_empty());
    let result: pawn::ClinetUprageItemSonucParams = s.one(mark);
    assert!(result.succes);
}

/// K297: the effect of an anvil the table stores in a World Partition cell names it under the cell's
/// persistent level, where client 17.0.0 has it: the NetGUID it carries is exported with the cell's
/// path (wire form guessed until a recording).
// covers: rpc:ModularPlayerCharacter_C.ShowAnvilFx
#[tokio::test]
async fn the_effect_of_an_anvil_in_a_cell_names_it_under_its_cell() {
    let cell = super::reach::CELL;
    let mut s = smith_with(content_with_anvil_in_cell(cell)).await;
    s.set_items(&bracers());
    s.rest();
    let mark = s.mark();
    let mut request = anvil(1, 0, &[1]);
    request.anvil_actor = Some(cell_actor(crate::common::DORION_LEVEL, cell, ANVIL));
    let job = s.attempt(&request, 0);
    s.answer(job, Ok(()));
    let shown: pawn::ShowAnvilFxParams = s.one(mark);
    assert_eq!(shown.succes, Some(1));
    let guid = ro_net_ue::NetGuid(shown.anvil.unwrap().net_guid);
    let cache = s.h.instance.zone().unwrap().netguids();
    let mut names = Vec::new();
    let mut at = guid;
    while at.is_valid() {
        let path = cache.lookup(at).unwrap().path.as_ref().unwrap();
        names.push(path.name.to_text().unwrap());
        at = path.outer;
    }
    names.reverse();
    let package = format!("{}/_Generated_/{cell}", crate::common::DORION_LEVEL);
    assert_eq!(
        names,
        [package.as_str(), "L_Dorion", "PersistentLevel", ANVIL]
    );
}

/// Another player's upgrade: the viewer hears the effect on that player's pawn and nothing else.
#[tokio::test]
async fn an_observer_hears_the_effect_of_another_players_upgrade() {
    let mut s = smith().await;
    let at = s.h.viewer_at() + glam::Vec3::new(100.0, 0.0, 0.0);
    let (other, ids) = s.h.subject(at);
    s.h.update();
    s.h.update();
    let channel = s.h.channel_of(ids.pawn);
    let player = s.h.instance.player_mut(other).unwrap();
    for (index, item) in bracers() {
        player
            .inventory
            .place(inv(index), item, index == 1)
            .unwrap();
    }
    player.gold = Gold(GOLD);
    player.weight.maximum = MAX_WEIGHT;
    let mut request = anvil(1, 0, &[1]);
    request.anvil_actor = Some(level_actor("DorionAnvil_2"));
    let mark = s.mark();
    s.dice.set(0);
    s.h.instance
        .upgrade_request(other, &UpgradeRpc::Anvil(Box::new(request)));
    let job = s.next_job();
    s.h.ack();
    assert!(
        s.h.calls_since::<pawn::ShowAnvilFxParams>(mark, channel)
            .is_empty(),
        "nothing before the commit"
    );
    s.answer(job, Ok(()));
    let shown = s.h.calls_since::<pawn::ShowAnvilFxParams>(mark, channel);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].succes, Some(1));
    assert!(s.names(mark).is_empty(), "nothing on the viewer's own pawn");
}

/// A worn item in the anvil: a save queued while the attempt waits is written after it, so it must not
/// carry the old item's duration; after the commit a save carries the new one.
#[tokio::test]
async fn a_save_beside_the_attempt_leaves_the_duration_alone() {
    let mut s = smith().await;
    let mut items = bracers();
    items[0].1.duration = 17;
    s.set_items(&items);
    s.player_mut().duration_changed(ItemSerial(1));
    let saved = |s: &Smith| -> Vec<(i64, i32)> {
        let durations = s.player().snapshot().item_durations;
        durations.iter().map(|d| (d.serial, d.duration)).collect()
    };
    assert_eq!(saved(&s), [(1, 17)], "vacuum guard: the save carries it");
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    assert_eq!(saved(&s), []);
    s.answer(job, Ok(()));
    assert_eq!(saved(&s), [(1, BRACERS_7_DURATION)]);
}

/// An attempt whose outcome the database may or may not hold: the player leaves and loads what is
/// stored; no outcome is told.
#[tokio::test]
async fn an_unknown_outcome_disconnects_and_tells_nothing() {
    let mut s = smith().await;
    s.set_items(&bracers());
    let mark = s.mark();
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none());
    assert!(s.names(mark).is_empty());
}
