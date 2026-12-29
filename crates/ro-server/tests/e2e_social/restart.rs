//! Phase 6 Task 20's restart in the middle (P9-463, K370 (2)): the process is killed while three players are
//! in the game with a clan, a friendship and a buy order in the marketplace, and a new server starts on the
//! same database. Every social store is what it was: the clan names its members in the handshake, its member
//! list and the outsider's clan list show the same rows, both friend lists show the same friend, the buy order
//! is still in the marketplace, and the founder's gold is what the founding left.
//!
//! The kill is the one of `crash_safety.rs`: the first server runs on a runtime of its own, which is shut down
//! without a shutdown path, so nothing is written at the end; what the clans and the friends wrote, they wrote
//! before they answered. The party, the kill of a monster together, the Clan Bank and a sale to an offline
//! owner need the client's UDP connection, which this binary does not drive (module documentation of
//! `e2e_social.rs`); they stay open in P9-463.

use super::*;

/// What the social stores show: the clan of the first two players, the leader's member list, the outsider's
/// clan list, and the friend lists of the two friends.
#[derive(Debug, PartialEq)]
struct Shown {
    clan: i64,
    members: Vec<Value>,
    clans: Vec<Value>,
    friends_of_leader: Vec<Value>,
    friends_of_outsider: Vec<Value>,
}

/// The keys of the rows of `list[field]` the test compares: the ones a restart must not change.
fn rows(list: &Value, field: &str, keys: &[&str]) -> Vec<Value> {
    list[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let pairs = keys
                .iter()
                .map(|key| ((*key).to_owned(), row[*key].clone()));
            Value::Object(pairs.collect())
        })
        .collect()
}

/// Asks the clan socket of `leader` for its clan's members and of `outsider` for the clan list, and both for
/// their friend lists.
async fn shown(leader: &mut Client, outsider: &mut Client, clan: i64) -> Shown {
    leader.clan.emit(GetMembers::EVENT, json!({}));
    let (members, _) = leader
        .clan
        .until("the member list", |event, data| {
            is_message(event, data, GetMembers::EVENT)
        })
        .await;
    outsider.clan.emit(GetClans::EVENT, json!({"search": CLAN}));
    let (clans, _) = outsider
        .clan
        .until("the clan list", |event, data| {
            is_message(event, data, GetClans::EVENT)
        })
        .await;
    let is_list = |event: &str, data: &Value| {
        is_message(event, data, FriendsRequest::EVENT) && data["action"] == json!("list")
    };
    let mut friends = Vec::new();
    for client in [&mut *leader, &mut *outsider] {
        client
            .clan
            .emit(FriendsRequest::EVENT, json!({"action": "list"}));
        let (list, _) = client.clan.until("a friend list", is_list).await;
        friends.push(friends_shown(&list));
    }
    let friends_of_outsider = friends.pop().unwrap();
    let friends_of_leader = friends.pop().unwrap();
    let member_keys = ["character_id", "name", "role", "nclan_id", "is_online"];
    let clan_keys = [
        "id",
        "name",
        "grade",
        "min_level",
        "min_point",
        "application_type",
        "total_member",
        "max_member",
        "total_bp",
    ];
    Shown {
        clan,
        members: rows(&members, "members", &member_keys),
        clans: rows(&clans, "results", &clan_keys),
        friends_of_leader,
        friends_of_outsider,
    }
}

/// Boots a server of the development rows on `db`.
async fn boot(db: &TestDb, logs: &std::path::Path, certs: &common::Certs) -> Running {
    common::boot_retrying(db, || {
        config(db, Mode::Development, CLIENT_BUILD, logs, certs)
    })
    .await
    .unwrap()
}

#[test]
fn the_social_stores_are_the_same_after_a_killed_server_starts_again() {
    let runtime = || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    };
    let rules = ClanRules::default();
    let outside = runtime();
    let (db, aria, bram, cora) = outside.block_on(async {
        let db = TestDb::pooled().await;
        seed(&db).await;
        common::seed_network(&db, Mode::Development).await;
        let aria = account_with_character(&db, "Aria").await;
        let bram = account_with_character(&db, "Bram").await;
        let cora = account_with_character(&db, "Cora").await;
        ready_to_found(&db, aria.1).await;
        seed_buy_order(&db, cora.1).await;
        (db, aria, bram, cora)
    });
    let certs = certs();
    let logs = tempfile::tempdir().unwrap();
    let tls = sio::trusting(&certs.cert_der);

    // The first process: a clan of Aria and Bram, Aria and Cora friends.
    let process = runtime();
    let (running, clients, before) = process.block_on(async {
        let running = boot(&db, logs.path(), &certs).await;
        let mut a = enter(&running, &tls, ARIA_AT, aria.clone()).await;
        let mut b = enter(&running, &tls, BRAM_AT, bram.clone()).await;
        let mut c = enter(&running, &tls, CORA_AT, cora.clone()).await;
        clan(&mut a, &mut b, &mut c).await;
        friends(&mut a, &mut c).await;
        b.clan.emit(GetMembers::EVENT, json!({}));
        let (members, _) = b
            .clan
            .until("the member's member list", |event, data| {
                is_message(event, data, GetMembers::EVENT)
            })
            .await;
        let clan = members["members"][0]["nclan_id"].as_i64().unwrap();
        let before = shown(&mut a, &mut c, clan).await;
        (running, [a, b, c], before)
    });
    // Vacuum guard: there is something to keep.
    assert_eq!(before.members.len(), 2, "{before:?}");
    assert_eq!(before.clans.len(), 1, "{before:?}");
    assert_eq!(before.friends_of_leader.len(), 1, "{before:?}");
    assert_eq!(before.friends_of_outsider.len(), 1, "{before:?}");
    // The kill: every task of the first server ends where it stands.
    process.shutdown_timeout(common::WAIT);
    drop((running, clients));

    // The second process on the same database.
    outside.block_on(async {
        let running = boot(&db, logs.path(), &certs).await;
        let (mut a, login_a) = enter_as(&running, &tls, ARIA_AT, aria).await;
        let (b, login_b) = enter_as(&running, &tls, BRAM_AT, bram).await;
        let (mut c, login_c) = enter_as(&running, &tls, CORA_AT, cora).await;
        assert_eq!(login_a["clan"]["id"], json!(before.clan), "{login_a}");
        assert_eq!(login_b["clan"]["id"], json!(before.clan), "{login_b}");
        assert!(login_c["clan"].is_null(), "{login_c}");
        let after = shown(&mut a, &mut c, before.clan).await;
        assert_eq!(after, before, "the social stores after the restart");
        // Cora's buy order is still in Bram's marketplace window.
        market(&running, &tls, &b, &c).await;

        let founder = a.character;
        drop((a, b, c));
        let report = running.shutdown(StopCause::Requested).await;
        assert_eq!(report.instances, 1);
        let stored = PgCharacterRepo::new(db.pool().clone())
            .load(founder)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.gold,
            FOUNDER_GOLD - rules.create_cost,
            "the founding was paid once"
        );
    });
}
