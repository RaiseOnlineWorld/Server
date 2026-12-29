//! A punishment given while a zone admission of the account is loading (Phase 6 Task 19).

use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_protocol::enums::EPunishmentTypes as Kind;

use super::*;

/// The load has read no ban when the GM gives one. Its answer is dropped and the rows are read again, so the
/// player does not slip in.
#[tokio::test]
async fn a_ban_during_the_load_refuses_the_entry() {
    let f = fixture(10);
    let (_dorion, _lunaskar) = two_zones(&f).await;
    let (account, character) = f.account_with_character("Ali").await;
    let id = account.id;
    let key = f.session(&account).await;
    f.world.select(id, &key, character).await.unwrap();
    f.loads.answer.send_replace(false);
    let world = f.world.clone();
    let login = tokio::spawn(async move {
        world
            .resolve_tcp_login(DORION_ENDPOINT, key.as_str(), character)
            .await
    });
    at_least(&f.loads.reads, 1).await;
    f.characters.punish(PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Account(id),
        kind: i16::from(u8::from(Kind::LoginPunishment)),
        starts_at: jiff::Timestamp::UNIX_EPOCH,
        ends_at: None,
    });
    f.world.punishments_changed(id).await.unwrap();
    f.loads.answer.send_replace(true);
    let refused = login.await.unwrap();
    assert!(
        matches!(refused, Err(WorldError::Punished)),
        "the first answer knew no ban: {refused:?}"
    );
    assert_eq!(*f.loads.reads.borrow(), 2, "read again once");
}
