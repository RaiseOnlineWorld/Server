//! `Server_RecoverItem`: a bound item becomes its free version for gold, for a full GM.

use ro_game::item::ItemInstance;
use ro_protocol::enums::{AuthorityTypes, ItemFlag};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{Gold, ItemId};

use crate::{
    CLOAKS, FREE_SWORD, PURSE, RECOVERY, RECOVERY_PRICE, SWORD, asset, flagged, held, inv, rows,
    services,
};

fn request(slot: i32, item: ItemId, list: &str) -> pc::ServerRecoverItemParams {
    pc::ServerRecoverItemParams {
        itemslot: Some(slot),
        item_id: Some(item.0),
        recover_item_asset: Some(asset(list)),
    }
}

fn bound() -> ItemInstance {
    flagged(held(1, SWORD, 1), ItemFlag::ItemFlagSoulbound)
}

// covers: rpc:MMOPlayerController_C.Server_RecoverItem
#[tokio::test]
async fn a_full_gm_turns_the_bound_item_into_its_free_version() {
    let mut s = services().await;
    s.player_mut().authority = AuthorityTypes::AuthorityGameMaster;
    let end = s.now() + jiff::SignedDuration::from_hours(1);
    let timed = ItemInstance {
        expires_at: Some(end),
        ..bound()
    };
    // 60 of 100 weight units are carried and the new sword weighs 61: the old one counts no more.
    s.set_items(&[(inv(0), timed)]);
    let mark = s.mark();
    s.controller_rpc(&request(0, SWORD, RECOVERY));
    let record = s.answer(Ok(()));
    let after = s.item(inv(0)).unwrap();
    assert_eq!(
        after,
        ItemInstance {
            serial: after.serial,
            item: FREE_SWORD,
            flag: ItemFlag::ItemFlagNone,
            ..timed
        },
        "the flag goes, the time stays"
    );
    assert_eq!(s.player().gold, Gold(PURSE.0 - RECOVERY_PRICE));
    // EGiveItemType::ItemRecoveryModuleRecover 29, EGoldLossType::ItemRecoveryModule 24.
    assert_eq!(
        rows(&record),
        (
            vec![(SWORD.0, -1, 13), (FREE_SWORD.0, 1, 29)],
            vec![(-RECOVERY_PRICE, 24)]
        )
    );
    assert_eq!(s.told(mark).0, [(0, FREE_SWORD.0, 0)]);
    assert!(matches!(&s.lines().await[..], [(_, true)]));
}

/// No player recovery window sends `Server_RecoverItem` (the player's reclaim is the clan socket's
/// `item-recovery` buy, `docs/phase-9/re-k319-item-recovery-reclamation.md`): from anyone but a full GM it
/// is an unauthorized GM call, and nothing changes.
#[tokio::test]
async fn a_players_request_is_refused_and_changes_nothing() {
    let mut s = services().await;
    s.set_items(&[(inv(0), bound())]);
    s.controller_rpc(&request(0, SWORD, RECOVERY));
    s.no_job();
    assert_eq!(s.item(inv(0)), Some(bound()));
    assert_eq!(s.player().gold, PURSE);
    assert_eq!(s.violations("unauthorized_gm"), 1.0);
    assert!(s.lines().await.is_empty());
}

/// The authority is the account's of now, at every call (K240 (5)): a GM whose authority is taken refuses
/// on the next request.
#[tokio::test]
async fn the_authority_is_read_at_every_call() {
    let mut s = services().await;
    s.player_mut().authority = AuthorityTypes::AuthorityGameMaster;
    s.set_items(&[(inv(0), bound())]);
    s.controller_rpc(&request(0, SWORD, RECOVERY));
    s.answer(Ok(()));
    assert_eq!(
        s.item(inv(0)).map(|item| item.item),
        Some(FREE_SWORD),
        "vacuum guard: served"
    );
    assert_eq!(s.player().gold, Gold(PURSE.0 - RECOVERY_PRICE));
    let _ = s.lines().await;

    s.player_mut().authority = AuthorityTypes::AuthorityPlayer;
    // A bound sword again; `set_items` fills the purse, so the player keeps what the conversion left.
    let left = s.player().gold;
    s.set_items(&[(inv(0), bound())]);
    s.player_mut().gold = left;
    s.controller_rpc(&request(0, SWORD, RECOVERY));
    s.no_item_job();
    assert_eq!(s.item(inv(0)), Some(bound()));
    assert_eq!(s.player().gold, Gold(PURSE.0 - RECOVERY_PRICE));
    assert_eq!(s.violations("unauthorized_gm"), 1.0);
    assert!(s.lines().await.is_empty());
}

#[tokio::test]
async fn the_list_names_the_item_its_flag_and_its_price() {
    let mut s = services().await;
    s.player_mut().authority = AuthorityTypes::AuthorityGameMaster;
    let locked = flagged(held(1, SWORD, 1), ItemFlag::ItemFlagSealedSoulbound);
    let free = flagged(held(1, FREE_SWORD, 1), ItemFlag::ItemFlagSoulbound);
    let good = || request(0, SWORD, RECOVERY);
    for (what, item, asked, gold) in [
        ("no flag", held(1, SWORD, 1), good(), PURSE),
        ("protected", locked, good(), PURSE),
        (
            "not on the list",
            free,
            request(0, FREE_SWORD, RECOVERY),
            PURSE,
        ),
        ("another list", bound(), request(0, SWORD, CLOAKS), PURSE),
        ("another slot", bound(), request(1, SWORD, RECOVERY), PURSE),
        ("no gold", bound(), good(), Gold(RECOVERY_PRICE - 1)),
    ] {
        s.set_items(&[(inv(0), item)]);
        s.player_mut().gold = gold;
        s.controller_rpc(&asked);
        s.no_job();
        assert_eq!(s.item(inv(0)), Some(item), "{what}");
        assert!(matches!(&s.lines().await[..], [(_, false)]), "{what}");
    }
}
