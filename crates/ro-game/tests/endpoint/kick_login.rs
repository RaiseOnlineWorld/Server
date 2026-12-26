//! The duplicate-kick zone login (`LoginType=3`, K368 (1), `docs/phase-8/one-character.md`) at the zone TCP
//! endpoint: its exact option list (type 1's options without `MyAccountName`) and its admission. The kick of a
//! stay in the game is World's (`tests/world/one_character.rs`).

use super::*;

/// A c2s 0x01 with `LoginType=3`, the options of format string 0x14A098790 in their order, the option `without`
/// left out and `extra` appended.
fn kick_login(
    user_id: i64,
    character: CharacterId,
    key: &str,
    without: &str,
    extra: &str,
) -> TcpMessage {
    let login_type = facts::TCP_LOGIN_DUPLICATE_KICK_LOGIN_TYPE.to_string();
    let user_id = user_id.to_string();
    let character = character.0.to_string();
    let options = [
        (facts::TCP_LOGIN_LOGIN_TYPE_OPTION, login_type.as_str()),
        (facts::TCP_LOGIN_USER_ID_OPTION, user_id.as_str()),
        (
            facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
            character.as_str(),
        ),
        (facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION, key),
        (facts::TCP_LOGIN_HASH_OPTION, ""),
        (facts::TCP_LOGIN_SECONDARY_HASH_OPTION, ""),
        (facts::TCP_LOGIN_CLAN_ID_OPTION, "0"),
    ];
    let mut kv: String = options
        .iter()
        .filter(|(name, _)| *name != without)
        .map(|(name, value)| format!("?{name}={value}"))
        .collect();
    kv.push_str(extra);
    TcpMessage::LoginRequest(LoginRequest {
        login_request_kv: kv.into_bytes(),
        cipher_trailer: [0; 4],
        login_tail: Vec::new(),
    })
}

fn malformed_packets(handle: &PrometheusHandle) -> f64 {
    sample_opt(
        handle,
        "ro_violations_total",
        &["kind=\"malformed_packet\""],
    )
    .unwrap_or(0.0)
}

#[tokio::test]
async fn a_duplicate_kick_login_with_its_options_joins_the_instance() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&kick_login(account.id.0, character, key.as_str(), "", ""))
        .await;
    let join = expect_join(f.next_input().await);
    assert_eq!(join.admission.character, character);
    assert_eq!(join.admission.account, account.id);
    assert_eq!(malformed_packets(&metrics), 0.0);
}

/// Type 1's account name is not an option of type 3, nor may one of type 3's own options be missing: both are
/// malformed logins, refused before World sees the credential, which stays usable.
#[tokio::test]
async fn a_duplicate_kick_login_with_an_account_name_or_without_its_secondary_hash_is_refused() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, metrics) = start_tcp(&f);

    let account_name = format!(
        "?{}={}",
        facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
        account.login_name
    );
    let refused = [
        ("", account_name.as_str()),
        (facts::TCP_LOGIN_SECONDARY_HASH_OPTION, ""),
    ];
    for (without, extra) in refused {
        let mut client = TcpClient::connect(addr).await;
        client
            .send(&kick_login(
                account.id.0,
                character,
                key.as_str(),
                without,
                extra,
            ))
            .await;
        assert_refused_and_closed(&mut client).await;
    }
    assert_eq!(malformed_packets(&metrics), 2.0);
    f.assert_no_input();

    // Vacuum guard: the same selection with the exact options enters.
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&kick_login(account.id.0, character, key.as_str(), "", ""))
        .await;
    let join = expect_join(f.next_input().await);
    assert_eq!(join.admission.character, character);
}

#[tokio::test]
async fn a_duplicate_kick_login_with_an_unknown_session_key_is_refused_and_closed() {
    let mut f = fixture().await;
    let (account, character, _key) = f.selected("Ali").await;
    let (addr, _metrics) = start_tcp(&f);

    let mut client = TcpClient::connect(addr).await;
    client
        .send(&kick_login(
            account.id.0,
            character,
            "00112233445566778899aabbccddeeff",
            "",
            "",
        ))
        .await;
    assert_refused_and_closed(&mut client).await;
    f.assert_no_input();
}
