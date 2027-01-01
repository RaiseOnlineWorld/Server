//! The session of a login that waits for its 2FA code (K414 (4), r2-gm-auth-1): World draws its key but holds it.
//! Until the login API releases it after `/security` took the code, the key names no account and no character at
//! any door, and the account's live session stays, so a password alone neither acts as the owner nor ends the
//! owner's session.

use super::*;

const HOME: IpAddr = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7));

async fn held(f: &Fixture, account: &AccountRow) -> SessionKey {
    f.world
        .hold_session_from(SessionAccount::from(account), HOME)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_session_held_for_its_2fa_code_opens_nothing_until_released() {
    let f = fixture(10);
    let _dorion = f.instance(1).await;
    let (ali, ali_char) = f.account_with_character("Ali", DORION).await;
    let live = f.session(&ali).await;
    let _player = f.enter(&ali, &live, ali_char).await;
    let playing = Some(SessionCharacter {
        account: ali.id,
        character: ali_char,
    });
    assert_eq!(
        f.world.session_character(&live).await.unwrap(),
        playing,
        "vacuum guard: the owner's key names the playing character"
    );

    let waiting = held(&f, &ali).await;
    assert_ne!(waiting, live);
    rejected(
        f.world.session_account(&waiting).await,
        CredentialKind::SessionKey,
    );
    assert_eq!(
        f.world.session_character(&waiting).await.unwrap(),
        None,
        "no door takes it for the playing character"
    );
    assert_eq!(
        f.world.session_account(&live).await.unwrap().id,
        ali.id,
        "the owner's session stays"
    );
    assert_eq!(f.world.session_character(&live).await.unwrap(), playing);

    f.world.release_session(&waiting, Some(HOME)).await.unwrap();
    assert_eq!(f.world.session_account(&waiting).await.unwrap().id, ali.id);
    rejected(
        f.world.session_account(&live).await,
        CredentialKind::SessionKey,
    );
    rejected(
        f.world.release_session(&waiting, Some(HOME)).await,
        CredentialKind::SessionKey,
    );
}

#[tokio::test]
async fn a_held_session_ends_at_logout_after_its_lifetime_and_with_its_account() {
    let f = fixture(1);
    let (ali, _) = f.account_with_character("Ali", DORION).await;

    let logged_out = held(&f, &ali).await;
    f.world.logout(&logged_out).await.unwrap();
    rejected(
        f.world.release_session(&logged_out, Some(HOME)).await,
        CredentialKind::SessionKey,
    );

    let expired = held(&f, &ali).await;
    f.advance_ms(SESSION_TTL_S * 1000);
    rejected(
        f.world.release_session(&expired, Some(HOME)).await,
        CredentialKind::SessionKey,
    );

    let ended = held(&f, &ali).await;
    f.world.end_account(ali.id).await.unwrap();
    rejected(
        f.world.release_session(&ended, Some(HOME)).await,
        CredentialKind::SessionKey,
    );

    let kept = held(&f, &ali).await;
    f.world.release_session(&kept, Some(HOME)).await.unwrap();
    assert_eq!(
        f.world.session_account(&kept).await.unwrap().id,
        ali.id,
        "vacuum guard: a held session nothing ended is released"
    );
}
