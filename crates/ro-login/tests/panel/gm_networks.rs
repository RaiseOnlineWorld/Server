//! The rule about the networks of the GMs holds for the panel too (Phase 8 Task 21, K234 (4)).

use super::*;
use ro_db::AccountAuthority;
use ro_util::source_limit::AllowedNetworks;

fn browser(peer: &str) -> Browser {
    Browser {
        peer: peer.parse().unwrap(),
        ..Browser::new()
    }
}

#[tokio::test]
async fn a_stolen_gm_password_opens_no_panel_elsewhere() {
    let f = fixture_with(AllowedNetworks::only("192.0.2.0/24").unwrap()).await;
    let elsewhere = browser("203.0.113.5:50000");
    let player = f.try_login(&elsewhere, "ali", PASSWORD).await;
    assert_eq!(player.location(), "/panel/overview", "a player is let in");

    f.accounts.set_authority("Ali", 0).await.unwrap();
    let right = f.try_login(&elsewhere, "ali", PASSWORD).await;
    let wrong = f.try_login(&elsewhere, "ali", "not the password").await;
    assert_eq!(right.status, StatusCode::FORBIDDEN);
    assert_eq!((right.status, &right.body), (wrong.status, &wrong.body));
    assert_eq!(right.cookie(), wrong.cookie());

    let inside = f
        .try_login(&browser("192.0.2.10:50000"), "ali", PASSWORD)
        .await;
    assert_eq!(inside.location(), "/panel/overview");
}
