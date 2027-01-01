//! The awake level (Phase 4 Task 27, G-P4-70): the window's question, the upgrade's checks, its one
//! Exchange with the awakening, and what follows the commit.

use std::collections::BTreeMap;

use ro_content::test_support::ContentBuilder;
use ro_content::{AwakeBonus, AwakeBonusList, AwakeRequirement, AwakeRow};
use ro_db::AwakeChange;
use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_protocol::enums::{ERuinType, ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Exp, Gold, ItemId};

use crate::{PURSE, Services, flagged, held, inv, rows_and_points, services};

/// Test item: the skill book the levels ask for.
pub const SKILL_BOOK: ItemId = ItemId(389_044_000);
const COIN: ItemId = ItemId(900_000_000);
const ACTION_POINT: ItemId = ItemId(900_004_000);
const LEVEL_UP: ItemId = ItemId(900_010_000);
/// The character level of every awake row.
const MAIN_LEVEL: i32 = 85;
/// The experience that fills level 85 and awake level 1.
const LEVEL_MAXIMUM: i64 = 1_000;
const AWAKE_1_MAXIMUM: i64 = 2_000;
/// What awake level 1 costs.
const GOLD_COST: i64 = 400_000;
const POINTS_COST: i32 = 250;
const BOOKS: i64 = 3;
/// `DeleteOperationAwakeningLevelChange` 15, `EGoldLossType::AwakeningLevelChange` 30.
const REMOVAL: i16 = 15;
const FEE: i16 = 30;

fn row(is_active: bool, required: &[(ItemId, i64)]) -> AwakeRow {
    AwakeRow {
        main_character_level: MAIN_LEVEL,
        is_active,
        required: required
            .iter()
            .map(|&(item, amount)| AwakeRequirement { item, amount })
            .collect(),
        bonuses: BTreeMap::from([(
            AwakeBonusList::Every,
            vec![AwakeBonus {
                kind: ERuinType::Acbonus,
                value: 5,
            }],
        )]),
    }
}

/// Levels 1 and 2 active, 3 not.
pub fn awake_rows(builder: ContentBuilder) -> ContentBuilder {
    builder
        .level(MAIN_LEVEL - 1, Exp(LEVEL_MAXIMUM))
        .level(MAIN_LEVEL, Exp(LEVEL_MAXIMUM))
        .awake_level(1, MAIN_LEVEL, Exp(AWAKE_1_MAXIMUM))
        .awake_level(2, MAIN_LEVEL, Exp(3_000))
        .awake_row(
            1,
            row(
                true,
                &[
                    (COIN, GOLD_COST),
                    (ACTION_POINT, i64::from(POINTS_COST)),
                    (SKILL_BOOK, BOOKS),
                    (LEVEL_UP, 1),
                ],
            ),
        )
        .awake_row(2, row(true, &[(COIN, 1), (SKILL_BOOK, 1), (LEVEL_UP, 1)]))
        .awake_row(3, row(false, &[(COIN, 1)]))
}

/// A level-85 character with a full bar and 7 more, 300 action points and two stacks of two books.
async fn ready() -> Services {
    let mut s = services().await;
    s.set_items(&[(inv(0), books(1, 2)), (inv(1), books(2, 2))]);
    let player = s.player_mut();
    player.level = MAIN_LEVEL;
    player.exp = Exp(LEVEL_MAXIMUM + 7);
    player.action_points = 300;
    player.awake_level = 0;
    s
}

fn books(serial: i64, amount: u32) -> ItemInstance {
    held(serial, SKILL_BOOK, amount)
}

// covers: rpc:MMOPlayerController_C.Server_CanAwakeLevelChange rpc:MMOPlayerController_C.Client_CanAwakeLevelcHange
#[tokio::test]
async fn the_window_is_told_the_highest_active_awake_level() {
    let mut s = ready().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerCanAwakeLevelChangeParams {});
    let answers = s.controller_calls::<pc::ClientCanAwakeLevelcHangeParams>(mark);
    assert_eq!(answers.len(), 1, "one answer");
    assert_eq!(answers[0].max_awake_level, Some(2), "level 3 is not active");
    s.no_job();
}

// covers: rpc:MMOPlayerController_C.Server_UpgradeAwakeLevel
#[tokio::test]
async fn an_awakening_pays_its_row_in_one_exchange_and_raises_the_level() {
    let mut s = ready().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    let record = s.answer(Ok(()));
    assert_eq!(
        record.awake,
        Some(AwakeChange {
            from: 0,
            to: 1,
            experience: 7,
            action_points: POINTS_COST,
        })
    );
    let (rows, points) = rows_and_points(&record);
    assert_eq!(
        rows,
        (
            vec![(SKILL_BOOK.0, -2, REMOVAL), (SKILL_BOOK.0, -1, REMOVAL)],
            vec![(-GOLD_COST, FEE)]
        ),
        "the first stacks in slot order"
    );
    // Phase 6 Task 18 (audit A-1): the action points it takes are an economy log row of kind 4, with the
    // fee's reason.
    assert_eq!(points, [(-i64::from(POINTS_COST), FEE)]);
    let player = s.player();
    assert_eq!(player.awake_level, 1);
    assert_eq!(
        player.exp,
        Exp(7),
        "the full bar is used up, the rest stays"
    );
    assert_eq!(player.action_points, 300 - POINTS_COST);
    assert_eq!(player.gold, Gold(PURSE.0 - GOLD_COST));
    assert_eq!(s.items(), [(inv(1), books(2, 1))]);
    let levels = s.pawn_calls::<pawn::ChangePlayerLvlClinetParams>(mark);
    assert_eq!(levels.len(), 1, "the level record");
    assert_eq!(
        (levels[0].level, levels[0].awake_level, levels[0].exp),
        (Some(85), Some(1), Some(7))
    );
    assert_eq!(s.told(mark).1, 1, "the gold record");
    assert!(matches!(&s.lines().await[..], [(_, true)]));
}

/// G-P4-96 (P4-C14): a committed awakening that took action points tells the client its new number after
/// the level records (`guessed` order); a refused one, and one whose row asks no points, tell nothing.
#[tokio::test]
async fn a_paid_awakening_tells_the_new_action_points() {
    let mut s = ready().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Ok(()));
    assert_eq!(
        s.pawn_calls::<pawn::SendClientActionPointsChangeParams>(mark),
        [pawn::SendClientActionPointsChangeParams {
            newi_action_points: Some(300 - POINTS_COST),
        }]
    );
    // A refused exchange: the points stay and nothing is told.
    let mut s = ready().await;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.player().action_points, 300);
    assert!(
        s.pawn_calls::<pawn::SendClientActionPointsChangeParams>(mark)
            .is_empty()
    );
    // A refused check (the points one short): no exchange, nothing told.
    let mut s = ready().await;
    s.player_mut().action_points = POINTS_COST - 1;
    let mark = s.mark();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.no_job();
    assert!(
        s.pawn_calls::<pawn::SendClientActionPointsChangeParams>(mark)
            .is_empty()
    );
    // Awake level 2 asks no points: the awakening is served and tells none.
    let mut s = ready().await;
    s.player_mut().awake_level = 1;
    s.player_mut().exp = Exp(AWAKE_1_MAXIMUM);
    let mark = s.mark();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Ok(()));
    assert_eq!(s.player().awake_level, 2, "vacuum guard: it was served");
    assert!(
        s.pawn_calls::<pawn::SendClientActionPointsChangeParams>(mark)
            .is_empty()
    );
}

#[tokio::test]
async fn an_awakening_takes_the_experience_from_the_counter_of_its_commit() {
    let mut s = ready().await;
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    // A kill while the exchange waits.
    s.player_mut().exp = Exp(LEVEL_MAXIMUM + 50);
    s.answer(Ok(()));
    assert_eq!(s.player().exp, Exp(50));
}

#[tokio::test]
async fn every_check_refuses_with_a_line_and_changes_nothing() {
    type Change = fn(&mut Services);
    let cases: [(&str, Change); 8] = [
        ("at the highest level", |s| s.player_mut().awake_level = 2),
        ("another character level", |s| {
            s.player_mut().level = MAIN_LEVEL - 1;
        }),
        ("the bar one short", |s| {
            s.player_mut().exp = Exp(LEVEL_MAXIMUM - 1);
        }),
        ("the gold one short", |s| {
            s.player_mut().gold = Gold(GOLD_COST - 1);
        }),
        ("the points one short", |s| {
            s.player_mut().action_points = POINTS_COST - 1;
        }),
        ("a book short", |s| {
            s.set_items(&[(inv(0), books(1, 2))]);
        }),
        ("a protected stack", |s| {
            let sealed = flagged(books(2, 2), ItemFlag::ItemFlagSealedSoulbound);
            s.set_items(&[(inv(0), books(1, 2)), (inv(1), sealed)]);
        }),
        ("dead", |s| {
            s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
        }),
    ];
    for (what, change) in cases {
        let mut s = ready().await;
        change(&mut s);
        let before = (
            s.player().awake_level,
            s.player().exp,
            s.player().gold,
            s.items(),
        );
        s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
        s.no_job();
        let after = (
            s.player().awake_level,
            s.player().exp,
            s.player().gold,
            s.items(),
        );
        assert_eq!(after, before, "{what}");
        assert!(matches!(&s.lines().await[..], [(_, false)]), "{what}");
    }
    // Vacuum guard: the same character is served.
    let mut s = ready().await;
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Ok(()));
    assert_eq!(s.player().awake_level, 1);
}

#[tokio::test]
async fn a_protected_stack_is_passed_over() {
    let mut s = ready().await;
    let sealed = flagged(books(1, 2), ItemFlag::ItemFlagSealedSoulbound);
    s.set_items(&[(inv(0), sealed), (inv(1), books(2, 3))]);
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    let record = s.answer(Ok(()));
    assert_eq!(rows_and_points(&record).0.0, [(SKILL_BOOK.0, -3, REMOVAL)]);
    assert_eq!(s.items(), [(inv(0), sealed)]);
    assert_eq!(s.player().awake_level, 1);
}

#[tokio::test]
async fn a_second_upgrade_waits_for_the_first() {
    let mut s = ready().await;
    s.player_mut().exp = Exp(LEVEL_MAXIMUM + AWAKE_1_MAXIMUM);
    // The first takes three books of the first stack; the second stack is free for a second request.
    s.set_items(&[(inv(0), books(1, 9)), (inv(1), books(2, 9))]);
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.rest();
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    let first = s.answer(Ok(()));
    assert_eq!(first.awake.map(|a| (a.from, a.to)), Some((0, 1)));
    s.no_item_job();
    assert_eq!(s.player().awake_level, 1);
    assert!(
        matches!(&s.lines().await[..], [(_, false), (_, true)]),
        "busy, then done"
    );
}

#[tokio::test]
async fn a_refused_exchange_leaves_the_awake_level() {
    let mut s = ready().await;
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Err(ItemTxnFailure::Conflict));
    let player = s.player();
    assert_eq!(
        (player.awake_level, player.exp, player.action_points),
        (0, Exp(LEVEL_MAXIMUM + 7), 300)
    );
    assert_eq!(s.items(), [(inv(0), books(1, 2)), (inv(1), books(2, 2))]);
    assert!(matches!(&s.lines().await[..], [(_, false)]));
}

/// Review C1: the awakening's commit answer is lost (an unknown outcome), so the player is disconnected
/// and its final save carries memory's old awake level and the full bar. That save runs after the
/// transaction: where the transaction committed, the stored level and counter stay the awakening's;
/// where it did not, the save writes its own.
#[tokio::test]
async fn a_final_save_after_an_unknown_outcome_never_undoes_the_awakening() {
    use ro_db::{CharacterRepo, CharacterSnapshot, ItemRepo};
    use ro_game::persist::PersistJob;
    for committed in [true, false] {
        let mut s = ready().await;
        s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
        let job = s.next_job();
        let awakening = job.record.awake.unwrap();
        job.done.send(Err(ItemTxnFailure::OutcomeUnknown)).unwrap();
        s.h.tick();
        let final_save: CharacterSnapshot = std::iter::from_fn(|| s.jobs.try_recv().ok())
            .find_map(|job| match job {
                PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
                _ => None,
            })
            .expect("the disconnect's final save");
        assert_eq!(
            (
                final_save.progress.unwrap().awake_level,
                final_save.experience
            ),
            (0, LEVEL_MAXIMUM + 7),
            "memory never took the awakening"
        );
        // The character's row as the database holds it, before the transaction's character part.
        let repo = std::sync::Arc::clone(&s.h.characters);
        let id = s.h.character;
        repo.save_snapshot(&final_save).await.unwrap();
        if committed {
            let record = ro_db::ItemTxnRecord {
                shop_order: None,
                sign_in: None,
                bingo: None,
                reward: None,
                awake: Some(ro_db::AwakeChange {
                    action_points: 0,
                    ..awakening
                }),
                bank_gold: None,
                seal_password: None,
                service: None,
                animal: None,
                helper: None,
                character: id,
                carried: Vec::new(),
                ops: Vec::new(),
                gold: None,
                log: Vec::new(),
                counterpart: None,
                occurred_at: s.now(),
                skill_unlock: None,
                quest: None,
                recovery: None,
                broken_pool: None,
            };
            repo.apply_txn(&record).await.unwrap();
        }
        // The final save, queued after the transaction, runs after it.
        repo.save_snapshot(&final_save).await.unwrap();
        let row = repo.load(id).await.unwrap().unwrap();
        let expected = if committed {
            (1, 7)
        } else {
            (0, LEVEL_MAXIMUM + 7)
        };
        assert_eq!(
            (row.awake_level, row.experience),
            expected,
            "committed: {committed}"
        );
    }
}

/// A stack of the test shop does not block the payment other stacks can make (final review M-5).
#[tokio::test]
async fn a_test_shop_stack_is_passed_over() {
    let mut s = ready().await;
    let free = ItemInstance {
        is_test_shop_item: true,
        ..books(9, 5)
    };
    s.set_items(&[(inv(0), free), (inv(1), books(1, 3))]);
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.answer(Ok(()));
    assert_eq!(s.player().awake_level, 1);
    assert_eq!(s.items(), [(inv(0), free)]);
    // Alone it pays nothing.
    let mut s = ready().await;
    s.set_items(&[(inv(0), free)]);
    s.controller_rpc(&pc::ServerUpgradeAwakeLevelParams {});
    s.no_job();
    assert_eq!(s.items(), [(inv(0), free)]);
}
