//! The player helper's time (Phase 4 Task 33, K211, `game.character_helper`): the same steps on Postgres
//! (`item_repo.rs`) and on the memory repository (`repo_memory.rs`).

use jiff::Timestamp;
use ro_db::{
    CharacterHelper, CharacterHelperSave, CharacterRepo, CharacterSnapshot, HelperCharge, ItemRepo,
    ItemTxnRecord,
};

/// The bought time has one writer, the item transaction; the used time another, the save. `save` is any
/// save of the character, `txn` any item transaction of it that applies more than once.
pub async fn steps(
    characters: &impl CharacterRepo,
    items: &impl ItemRepo,
    save: CharacterSnapshot,
    txn: ItemTxnRecord,
) {
    let stored = || async {
        characters
            .load_entry(save.id)
            .await
            .unwrap()
            .unwrap()
            .helper
    };
    let spent = |puppet, power| CharacterHelperSave {
        period_started_at: Some(Timestamp::from_second(1_718_218_800).unwrap()),
        magic_puppet_used_s: puppet,
        power_up_used_s: power,
        free_left_s: 6_995,
        magic_puppet_day_left_s: 5,
        power_up_day_left_s: 6,
        used_today_s: 205,
    };
    let with = |spent| CharacterSnapshot {
        helper: Some(spent),
        ..save.clone()
    };
    let charge = |magic_puppet_s, power_up_s| ItemTxnRecord {
        helper: Some(HelperCharge {
            magic_puppet_s,
            power_up_s,
        }),
        ..txn.clone()
    };
    assert_eq!(stored().await, CharacterHelper::default(), "vacuum guard");
    items.apply_txn(&charge(25_200, 0)).await.unwrap();
    items.apply_txn(&charge(0, 10_800)).await.unwrap();
    let bought = CharacterHelper {
        magic_puppet_bought_s: 25_200,
        power_up_bought_s: 10_800,
        spent: CharacterHelperSave::default(),
    };
    assert_eq!(stored().await, bought);
    // A save writes what was used, a second one the same again; what was bought stays.
    for _ in 0..2 {
        characters
            .save_snapshot(&with(spent(100, 200)))
            .await
            .unwrap();
        let used = CharacterHelper {
            spent: spent(100, 200),
            ..bought
        };
        assert_eq!(stored().await, used);
    }
    // A save built before a purchase runs after it: the time bought stays, once.
    let stale = with(spent(150, 200));
    items.apply_txn(&charge(25_200, 0)).await.unwrap();
    characters.save_snapshot(&stale).await.unwrap();
    let now = CharacterHelper {
        magic_puppet_bought_s: 50_400,
        spent: spent(150, 200),
        ..bought
    };
    assert_eq!(stored().await, now);
    // A save without the helper leaves the row.
    characters.save_snapshot(&save).await.unwrap();
    assert_eq!(stored().await, now);
    // More used than bought, or a negative value: clamped, and the rest of the save is written.
    let mut beyond = with(spent(60_000, -1));
    beyond.experience = save.experience + 5;
    characters.save_snapshot(&beyond).await.unwrap();
    assert_eq!(
        stored().await,
        CharacterHelper {
            spent: spent(50_400, 0),
            ..now
        }
    );
    let row = characters.load(save.id).await.unwrap().unwrap();
    assert_eq!(row.experience, save.experience + 5);
}
