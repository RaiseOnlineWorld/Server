//! The dismantling (Phase 4 Task 32) with every refusal of the official body in its order.

use std::time::Duration;

use jiff::Timestamp;
use ro_content::MagicId;
use ro_db::EconomyLogEntry;
use ro_game::magic::OpenCast;
use ro_protocol::enums::{ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Clock, Gold, ItemId};

use crate::profession_rows::{
    BLADE, DISMANTLE_CODES, EARRING, POWDER, PRICE, RARE, RARE_7, RULE, RULE_OFF,
};
use crate::{PURSE, Services, asset, flagged, held, inv, rows, services};

fn dismantle(path: &str, slot: i32, item: ItemId) -> social::ServerRunDismantleParams {
    social::ServerRunDismantleParams {
        dismantle_asset: Some(asset(path)),
        slot_index: Some(slot),
        item_id: Some(item.0),
    }
}

/// The dismantle results since `mark`: code, reward item, pieces.
fn dismantled(s: &Services, mark: usize) -> Vec<(i32, i32, i32)> {
    s.controller_calls::<social::ClientDismantleResultParams>(mark)
        .into_iter()
        .map(|call| {
            let reward = call.reward_item;
            (
                call.i_result_code.unwrap_or(0),
                reward.as_ref().map_or(0, |r| r.item_num),
                reward.as_ref().map_or(0, |r| r.amount),
            )
        })
        .collect()
}

// covers: rpc:SocialSystemComponent_C.Server_RunDismantle rpc:SocialSystemComponent_C.Client_DismantleResult
#[tokio::test]
async fn a_dismantled_item_becomes_the_rules_reward_in_one_exchange() {
    let mut s = services().await;
    s.set_items(&[(inv(4), held(1, RARE, 1))]);
    let mark = s.mark();
    s.social_rpc(&dismantle(RULE, 4, RARE));
    s.social_rpc(&dismantle(RULE, 4, RARE));
    assert_eq!(dismantled(&s, mark), [(13, 0, 0)], "the first one waits");
    let record = s.answer(Ok(()));
    let (give, remove, gold) = DISMANTLE_CODES;
    assert_eq!(
        rows(&record),
        (
            vec![(RARE.0, -1, remove), (POWDER.0, 2, give)],
            vec![(-PRICE, gold)]
        )
    );
    assert_eq!(dismantled(&s, mark)[1..], [(0, POWDER.0, 2)]);
    let items = s.items();
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].1.item, items[0].1.amount), (POWDER, 2));
    assert_eq!(s.player().gold, Gold(PURSE.0 - PRICE));
    s.social_rpc(&dismantle(RULE, 4, RARE));
    assert_eq!(dismantled(&s, mark)[2..], [(5, 0, 0)], "it is gone");
    s.no_item_job();
    assert!(
        record
            .log
            .iter()
            .any(|entry| matches!(entry, EconomyLogEntry::Gold { .. })),
        "vacuum guard: the log has its gold row"
    );
}

#[tokio::test]
async fn a_dismantling_is_refused_with_the_code_of_the_first_check_that_fails() {
    let rare = held(1, RARE, 1);
    let mut timed = rare;
    timed.expires_at = Some(Timestamp::MAX);
    let mut marked = rare;
    marked.is_test_shop_item = true;
    let good = || dismantle(RULE, 4, RARE);
    let same: fn(&mut Services) = |_| {};
    for (what, item, asked, change, code) in [
        (
            "no such rule",
            rare,
            dismantle("/Game/No.No", 4, RARE),
            same,
            1,
        ),
        ("slot -1", rare, dismantle(RULE, -1, RARE), same, 1),
        ("no item", rare, dismantle(RULE, 4, ItemId(0)), same, 1),
        (
            "casting",
            rare,
            good(),
            |s| {
                let now = s.h.clock.now();
                let unit = &mut s.player_mut().unit;
                let end = now + Duration::from_secs(5);
                unit.combat.open_cast = Some(OpenCast::of(unit, MagicId(1), now, end, 1.0));
            },
            13,
        ),
        ("rule off", rare, dismantle(RULE_OFF, 4, RARE), same, 2),
        ("other slot", rare, dismantle(RULE, 5, RARE), same, 5),
        ("no slot", rare, dismantle(RULE, 32, RARE), same, 5),
        (
            "sealed",
            flagged(rare, ItemFlag::ItemFlagSealed),
            good(),
            same,
            5,
        ),
        (
            "protected",
            flagged(rare, ItemFlag::ItemFlagSealedBound),
            good(),
            same,
            5,
        ),
        ("timed", timed, good(), same, 5),
        ("test shop", marked, good(), same, 5),
        (
            "+7",
            held(1, RARE_7, 1),
            dismantle(RULE, 4, RARE_7),
            same,
            5,
        ),
        (
            "accessory +1",
            held(1, EARRING, 1),
            dismantle(RULE, 4, EARRING),
            same,
            5,
        ),
        (
            "other quality",
            held(1, BLADE, 1),
            dismantle(RULE, 4, BLADE),
            same,
            6,
        ),
        (
            "gold",
            rare,
            good(),
            |s| s.player_mut().gold = Gold(PRICE - 1),
            7,
        ),
        (
            "weight",
            rare,
            good(),
            |s| s.player_mut().weight.carried = 96,
            8,
        ),
        (
            "dead",
            rare,
            good(),
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead,
            13,
        ),
    ] {
        let mut s = services().await;
        s.set_items(&[(inv(4), item)]);
        change(&mut s);
        let mark = s.mark();
        s.social_rpc(&asked);
        assert_eq!(dismantled(&s, mark), [(code, 0, 0)], "{what}");
        s.no_item_job();
        assert_eq!(s.items(), [(inv(4), item)], "{what}");
        let expected = match what {
            "no such rule" | "slot -1" | "no item" | "no slot" => (1.0, 0.0),
            "sealed" | "protected" | "timed" => (0.0, 1.0),
            _ => (0.0, 0.0),
        };
        assert_eq!(
            (
                s.violations("malformed_packet"),
                s.violations("unexpected_message")
            ),
            expected,
            "{what}"
        );
    }
}
