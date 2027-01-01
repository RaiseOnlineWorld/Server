//! The clan on the clan socket (Phase 6 Task 11) end to end on loopback: what the client's windows send,
//! what the service is asked, and exactly the keys that go out. The test is the service.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use ro_social::{
    ApplicationView, Asked, BankHeader, BankLog, BankLogRow, BankMove, BuildingBonus,
    BuildingEffect, BuildingView, CapePay, CapeShelf, CapeView, ClanAct, ClanAmounts, ClanForm,
    ClanGood, ClanMemberView, ClanMoney, ClanRole, ClanSearch, ClanService, ClanTerms, ClanView,
    ClanYard, Construction, Need,
};
use serde_json::{Value, json};
use support::{KNOWN_CHARACTER, KNOWN_SESSION, Running, SioClient, end_session, start};

const CLAN: &str = "clan.riseonlineworld.com";
/// The most requests a socket may send at once.
const BURST: usize = 12;

fn member(character: i64, name: &str, role: ClanRole) -> ClanMemberView {
    ClanMemberView {
        character,
        name: name.to_owned(),
        class: 101,
        level: 60,
        awake_level: 2,
        role,
        is_online: role != ClanRole::Leader,
        joined_at: "2026-12-22T10:00:00Z".to_owned(),
        last_login: None,
        donated: ClanAmounts {
            gold: 9_000_000_000,
            battle_points: 7,
            ..ClanAmounts::default()
        },
    }
}

fn wolves() -> ClanView {
    ClanView {
        id: 12,
        name: "Wolves".to_owned(),
        nation: 1,
        flag: 0,
        symbol: 3,
        description: "we".to_owned(),
        created_at: "2026-12-01T10:00:00Z".to_owned(),
        parent: None,
        grade: 1,
        cape: None,
        application_type: 1,
        minimum_level: 10,
        minimum_points: 5,
        base_member_limit: 30,
        member_limit: 31,
        balances: ClanAmounts {
            gold: 18_000_000_000,
            battle_points: 14,
            cash: 0,
            action_points: 1,
        },
        members: vec![
            member(17, "Bea", ClanRole::Leader),
            member(KNOWN_CHARACTER, "Tester", ClanRole::Member),
        ],
    }
}

/// A Main Hall under construction and an Altar of Courage whose bonus runs.
fn yard() -> ClanYard {
    let need = |what, name: &str, amount| Need {
        what,
        name: name.to_owned(),
        amount,
    };
    let hall = BuildingView {
        id: 1,
        name: "Main Hall".to_owned(),
        level: 1,
        maximum_level: 2,
        is_upgradable: true,
        needs_repair: false,
        speed_up_percent: 50,
        construction: Some(Construction {
            remaining_s: 30,
            total_s: 60,
            sped_percent: 20,
        }),
        next_s: 60,
        needs: vec![
            need(Asked::Gold, "Gold", 40_000),
            need(Asked::BattlePoints, "Battle Points", 20_000),
            need(Asked::Item(650_001_120), "Plank", 12),
        ],
        repair: Vec::new(),
        levels: vec![
            vec![BuildingEffect::Hall {
                members: 1,
                grade: 1,
            }],
            vec![BuildingEffect::Hall {
                members: 2,
                grade: 1,
            }],
        ],
        bonus: None,
    };
    let courage = BuildingView {
        id: 10,
        name: "Altar of Courage".to_owned(),
        level: 1,
        maximum_level: 1,
        is_upgradable: false,
        needs_repair: true,
        speed_up_percent: 50,
        construction: None,
        next_s: 0,
        needs: Vec::new(),
        repair: vec![need(Asked::Item(650_001_120), "Plank", 3)],
        levels: vec![vec![BuildingEffect::Bonus {
            kind: 2,
            amount: 1,
            is_percent: false,
        }]],
        bonus: Some(BuildingBonus {
            lasts_s: 10_800,
            wait_s: 86_400,
            maximum_uses: 3,
            uses: 3,
            is_running: true,
        }),
    };
    ClanYard {
        nation: 1,
        buildings: vec![hall, courage],
        material_places: 4,
        speed_ups: vec![(607_020_000, 2)],
        materials: vec![(650_001_120, 9)],
        blueprints: 2,
        balances: ClanAmounts {
            gold: 18_000_000_000,
            battle_points: 14,
            cash: 5,
            action_points: 1,
        },
        goods: vec![ClanGood {
            id: 13,
            name: "Clan Premium".to_owned(),
            price: 10_000,
        }],
    }
}

/// A clan for the known character; keeps what was asked, and refuses what [`Self::refuses`] says.
#[derive(Default)]
struct Owner {
    asked: Mutex<Vec<(i64, ClanAct)>>,
    banked: Mutex<Vec<(i64, Option<BankMove>)>>,
    /// Who asked for the Clan Bank log window's header.
    headers: Mutex<Vec<i64>>,
    searched: Mutex<Vec<(i64, ClanSearch)>>,
    refuses: bool,
}

impl ClanService for Owner {
    fn clan(&self, character: i64) -> BoxFuture<'static, Option<ClanView>> {
        let clan = (character == KNOWN_CHARACTER).then(wolves);
        Box::pin(std::future::ready(clan))
    }

    fn yard(&self, character: i64) -> BoxFuture<'static, Option<ClanYard>> {
        let yard = (character == KNOWN_CHARACTER).then(yard);
        Box::pin(std::future::ready(yard))
    }

    fn look(&self, clan: i64) -> BoxFuture<'static, Option<ClanView>> {
        Box::pin(std::future::ready((clan == 12).then(wolves)))
    }

    fn list(&self, character: i64, search: ClanSearch) -> BoxFuture<'static, Vec<ClanView>> {
        self.searched.lock().unwrap().push((character, search));
        Box::pin(std::future::ready(vec![wolves()]))
    }

    fn asked(&self, _character: i64) -> BoxFuture<'static, Vec<(i64, String)>> {
        Box::pin(std::future::ready(vec![(12, "Wolves".to_owned())]))
    }

    fn applications(&self, _character: i64) -> BoxFuture<'static, Vec<ApplicationView>> {
        Box::pin(std::future::ready(vec![ApplicationView {
            character: 18,
            name: "Cem".to_owned(),
            class: 102,
            level: 40,
            battle_points: 9_000_000_000,
            battle_points_monthly: 8,
            is_online: true,
            at: "2026-12-22T10:00:00Z".to_owned(),
        }]))
    }

    fn capes(&self, _character: i64) -> BoxFuture<'static, Option<CapeShelf>> {
        let capes = [
            (101, 60, CapePay::Gold),
            (102, 70, CapePay::BattlePoints),
            (103, 80, CapePay::Cash),
        ];
        Box::pin(std::future::ready(Some(CapeShelf {
            grade: 1,
            capes: capes
                .map(|(id, price, pay)| CapeView { id, price, pay })
                .to_vec(),
        })))
    }

    fn diary(&self, _character: i64) -> BoxFuture<'static, Vec<(String, String)>> {
        let row = ("Bea joined".to_owned(), "2026-12-22T10:00:00Z".to_owned());
        Box::pin(std::future::ready(vec![row]))
    }

    fn bank_log(
        &self,
        character: i64,
        filter: Option<BankMove>,
    ) -> BoxFuture<'static, Option<BankLog>> {
        self.banked.lock().unwrap().push((character, filter));
        let row = BankLogRow {
            kind: BankMove::Put,
            character_name: "Bea".to_owned(),
            item_name: "Plank".to_owned(),
            pieces: 4,
            coins: 0,
            at: "2026-12-22T10:00:00Z".to_owned(),
        };
        let log = (character == KNOWN_CHARACTER).then(|| BankLog { rows: vec![row] });
        Box::pin(std::future::ready(log))
    }

    fn bank_header(&self, character: i64) -> BoxFuture<'static, Option<BankHeader>> {
        self.headers.lock().unwrap().push(character);
        let header = (character == KNOWN_CHARACTER).then_some(BankHeader {
            coins: 9_000_000_000,
            is_premium: false,
        });
        Box::pin(std::future::ready(header))
    }

    fn act(&self, character: i64, act: ClanAct) -> BoxFuture<'static, bool> {
        self.asked.lock().unwrap().push((character, act));
        Box::pin(std::future::ready(!self.refuses))
    }
}

async fn connect(server: &Running, key: &str) -> (SioClient, Value) {
    let query = format!("&character_id={KNOWN_CHARACTER}&session_key={key}");
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (event.as_str(), &data["sub_type"]),
        ("message", &json!("handshake_login"))
    );
    (client, data)
}

fn clan_json() -> Value {
    json!({
        "id": 12, "name": "Wolves", "nation": 1, "flag": 0, "symbol": "3", "description": "we",
        "created_at": "2026-12-01T10:00:00Z", "leader": 17, "leader_name": "Bea", "parent_id": 0,
        "grade": 1, "cape_skin_id": 0, "application_type": 1, "min_level": 10, "min_point": 5,
        "max_member": 30, "imax_member": 31, "total_member": 2, "total_bp": "14",
        "total_cash": "0", "total_price": "18000000000", "total_action_point": "1",
    })
}

/// `no_message_leaves_with_an_unresolved_field`: the whole objects, so another key would be seen.
// covers: socketio:clan.s2c.handshake_login socketio:clan.c2s.get_members socketio:clan.s2c.members_reply
#[tokio::test]
async fn a_member_sees_its_clan_and_the_members() {
    let server = start().await;
    server.clans.open(Arc::new(Owner::default()));
    let (mut client, login) = connect(&server, KNOWN_SESSION).await;
    assert_eq!(login["clan"], clan_json());
    assert_eq!(login["character"]["nclan_id"], 12);
    client.emit("get-members", json!({})).await;
    let row = |character: i64, name: &str, role: i32, is_online: i32| {
        json!({
            "character_id": character, "name": name, "class": 101, "level": 60, "awakelevel": 2,
            "nation": 1, "nclan_id": 12, "role": role, "is_online": is_online,
            "created_at": "2026-12-22T10:00:00Z", "last_login": null, "donated_bp": "7",
            "donated_gold": "9000000000", "donated_cash": "0", "donated_action_point": "0",
        })
    };
    let reply = json!({
        "type": "success", "event": "get-members", "params": "{}", "self": "",
        "members": [row(17, "Bea", 50, 0), row(KNOWN_CHARACTER, "Tester", 0, 1)],
    });
    assert_eq!(client.next_event().await, ("message".to_owned(), reply));
}

// covers: socketio:clan.c2s.create_clan socketio:clan.c2s.join_clan socketio:clan.c2s.quit_clan socketio:clan.c2s.update_member socketio:clan.s2c.update_member_reply
#[tokio::test]
async fn every_request_is_one_of_the_sockets_character() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let form = json!({
        "name": "Bears", "symbol": "4", "description": "", "application_type": 0,
        "min_point": "0", "min_level": 1,
    });
    client.emit("create-clan", form).await;
    client.emit("join-clan", json!({"id": "12"})).await;
    client.emit("quit-clan", json!({})).await;
    client
        .emit("quit-clan", json!({"type": "kick", "character_id": "17"}))
        .await;
    // None of these has a recorded answer; the last one does.
    let change = json!({"character_id": "17", "role": 5});
    client.emit("update-member", change.clone()).await;
    let reply = json!({
        "type": "success", "event": "update-member", "message": "Done.", "params": change,
    });
    assert_eq!(client.next_event().await, ("message".to_owned(), reply));
    let mut asked = owner.asked.lock().unwrap().clone();
    // Each event is served by a task of its own: the order between them is not fixed.
    asked.sort_by_key(|(_, act)| format!("{act:?}"));
    let mut expected = vec![
        ClanAct::Create(ClanForm {
            name: "Bears".to_owned(),
            symbol: 4,
            description: String::new(),
            application_type: 0,
            minimum_level: 1,
            minimum_points: 0,
        }),
        ClanAct::Join(12),
        ClanAct::Leave,
        ClanAct::Kick(17),
        ClanAct::SetRole {
            character: 17,
            role: ClanRole::Assistant,
        },
    ];
    expected.sort_by_key(|act| format!("{act:?}"));
    let expected: Vec<_> = expected.into_iter().map(|a| (KNOWN_CHARACTER, a)).collect();
    assert_eq!(asked, expected);
}

/// `another_clans_id_in_the_event_is_refused`: who asks is never read from the event, a socket without a
/// verified character asks nothing, and neither does one whose login is over.
#[tokio::test]
async fn a_socket_that_is_nobody_or_nobody_any_more_changes_nothing() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    // It claims the character of another session.
    let query = format!("&character_id=17&session_key={KNOWN_SESSION}");
    let mut thief = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    thief.emit("quit-clan", json!({"character_id": 17})).await;
    thief.emit("get-members", json!({})).await;
    let (_, reply) = thief.next_event().await;
    assert_eq!(reply["members"], json!([]));

    let key = format!("{KNOWN_SESSION}-over");
    let (mut client, _) = connect(&server, &key).await;
    end_session(&key);
    client.emit("quit-clan", json!({})).await;
    client.expect_quiet().await;
    assert!(owner.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_is_malformed_refused_or_too_fast_gets_no_answer() {
    let server = start().await;
    let owner = Arc::new(Owner {
        refuses: true,
        ..Owner::default()
    });
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    client
        .emit("update-member", json!({"character_id": 17, "role": 7}))
        .await;
    client.emit("quit-clan", json!({"type": "kick"})).await;
    client.emit("join-clan", json!({"id": "all"})).await;
    client.emit("create-clan", json!(["Bears"])).await;
    client.expect_quiet().await;
    assert!(owner.asked.lock().unwrap().is_empty());
    client
        .emit("update-member", json!({"character_id": 17, "role": 5}))
        .await;
    client.expect_quiet().await;
    assert_eq!(owner.asked.lock().unwrap().len(), 1, "asked and refused");
    for _ in 0..3 * BURST {
        client.emit("quit-clan", json!({})).await;
    }
    client.expect_quiet().await;
    let asked = owner.asked.lock().unwrap().len();
    assert!((2..2 * BURST).contains(&asked), "{asked} of a flood");
}

/// The shapes of the recorded pushes.
// covers: socketio:clan.s2c.kicked_from_clan socketio:clan.s2c.role_changed
#[tokio::test]
async fn a_removed_member_and_a_new_rank_are_told_to_their_sockets() {
    let server = start().await;
    let (mut client, login) = connect(&server, KNOWN_SESSION).await;
    assert_eq!(login["clan"], Value::Null, "no clan service yet");
    server.clans.rank_changed(KNOWN_CHARACTER, ClanRole::Leader);
    server.clans.rank_changed(17, ClanRole::Leader);
    let changed = json!({"type": "role_change", "message": "You lead the clan now."});
    assert_eq!(client.next_event().await, ("message".to_owned(), changed));
    server.clans.kicked(KNOWN_CHARACTER, &wolves());
    let kicked = json!({
        "type": "kick_clan", "event": "quit-clan", "clan": clan_json(),
        "text": "You are no longer in the clan Wolves.",
    });
    assert_eq!(client.next_event().await, ("message".to_owned(), kicked));
    client.expect_quiet().await;
}

async fn answer(client: &mut SioClient, event: &str, payload: Value) -> Value {
    client.emit(event, payload).await;
    let (name, data) = client.next_event().await;
    assert_eq!(name, "message");
    data
}

/// The whole entry, key by key, as the client's window reads it: a key more or less would be seen.
// covers: socketio:clan.c2s.building socketio:clan.s2c.building_reply socketio:clan.c2s.get_building_levels socketio:clan.s2c.building_levels_reply
#[tokio::test]
async fn the_window_of_the_buildings_gets_the_keys_it_reads() {
    let server = start().await;
    server.clans.open(Arc::new(Owner::default()));
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let reply = answer(&mut client, "building", json!({})).await;
    let plank =
        |n: i32| json!({"type": "ITEM", "item_id": "650001120", "name": "Plank", "requirement": n});
    let hall = json!({
        "id": 1, "name": "Main Hall", "clan_nation": 1, "current_level": 1, "next_level": 2,
        "max_level": 2, "is_upgradable": true, "repair_required": false, "remaining_time": 30,
        "total_time": 60, "upgrade_time": 60, "next_upgrade_time": 60, "max_speed_up": 50,
        "current_speed_up": 20, "repair_items": [], "current_buffs": [], "next_buffs": [],
        "requirements": [
            {"type": "GOLD", "item_id": "0", "name": "Gold", "requirement": 40_000},
            {"type": "BP", "item_id": "0", "name": "Battle Points", "requirement": 20_000},
            plank(12),
        ],
        "current_passives": {"member": 1, "grade": 1}, "next_passives": {"member": 2, "grade": 1},
    });
    let courage = json!({
        "id": 10, "name": "Altar of Courage", "clan_nation": 1, "current_level": 1, "next_level": 1,
        "max_level": 1, "is_upgradable": false, "repair_required": true, "remaining_time": 0,
        "total_time": 0, "upgrade_time": 0, "next_upgrade_time": 0, "max_speed_up": 50,
        "current_speed_up": 0, "repair_items": [plank(3)], "requirements": [],
        "current_buffs": [{"type": 2, "value": 1}], "next_buffs": [],
        "current_passives": null, "next_passives": null,
    });
    assert_eq!(
        reply,
        json!({"event": "building", "results": [hall, courage]})
    );
    let levels = answer(&mut client, "get-building-levels", json!({"id": "1"})).await;
    let level = |n: i32| json!({"level": n, "buffs": [], "passives": {"member": n, "grade": 1}});
    assert_eq!(
        levels,
        json!({
            "event": "get-building-levels", "name": "Main Hall", "building_id": 1,
            "current_level": 1, "results": [level(1), level(2)],
        })
    );
}

// covers: socketio:clan.c2s.building_upgrade socketio:clan.s2c.building_upgrade_reply socketio:clan.c2s.buffs socketio:clan.s2c.buffs_reply
#[tokio::test]
async fn an_upgrade_and_a_bonus_are_asked_for_and_shown() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let begun = answer(&mut client, "building-upgrade", json!({"id": "1"})).await;
    let expected = json!({
        "event": "building-upgrade", "action_type": "upgrade", "building_id": 1,
        "remaining_time": 30, "total_time": 60,
    });
    assert_eq!(begun, expected);
    let repair = json!({"id": "10", "type": "repair"});
    let repaired = answer(&mut client, "building-upgrade", repair).await;
    assert_eq!(repaired["event"], "building", "the window is filled anew");
    let results = json!({
        "buffs": [{
            "building_id": 10, "level": 1, "type": 2, "value": 1, "time": 10_800,
            "couldown": 86_400, "max_buff_use": 3, "used_buff_count": 3, "repair_required": true,
        }],
        "passives": [{"building_id": 1, "building_level": 1, "level": 1, "member": 1, "grade": 1}],
        "active_buffs": [{"type": 2}],
    });
    let list = answer(&mut client, "buffs", Value::Null).await;
    let expected = json!({"event": "buffs", "results": results, "params": null, "self": ""});
    assert_eq!(list, expected);
    let active = json!({"action": "active", "buff": "2", "self": "buffactive"});
    let activated = answer(&mut client, "buffs", active).await;
    assert_eq!(
        (&activated["self"], &activated["results"]),
        (&json!("buffactive"), &results)
    );
    client
        .emit("building-upgrade", json!({"id": "1", "type": "cancel"}))
        .await;
    client.expect_quiet().await;
    let asked: Vec<_> = owner.asked.lock().unwrap().iter().cloned().collect();
    let expected = [
        ClanAct::Upgrade(1),
        ClanAct::Repair(10),
        ClanAct::Activate(2),
        ClanAct::NotYet,
    ];
    assert_eq!(asked, expected.map(|act| (KNOWN_CHARACTER, act)));
}

// covers: socketio:clan.c2s.get_clan_balances socketio:clan.s2c.clan_balances_reply socketio:clan.c2s.get_warehouse socketio:clan.s2c.warehouse_reply socketio:clan.c2s.deposit socketio:clan.s2c.deposit_reply socketio:clan.c2s.store socketio:clan.s2c.store_shop_reply
// covers: socketio:clan.s2c.store_speed_reply
#[tokio::test]
async fn balances_materials_and_donations() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let planks = json!({
        "type": "item", "id": 650_001_120, "resource_id": 650_001_120, "resource_quantity": "9",
    });
    let held = answer(&mut client, "get-clan-balances", json!({"type": "all"})).await;
    let expected = json!({
        "event": "get-clan-balances", "type": "all", "total_cash": "5",
        "total_price": "18000000000", "total_bp": "14", "total_action_point": "1",
        "total_blueprint": "2", "results": [planks],
    });
    assert_eq!(held, expected);
    let list = answer(&mut client, "get-warehouse", json!({})).await;
    let expected = json!({
        "event": "get-warehouse", "action": "list", "warehouse_slot": 4, "results": [planks],
    });
    assert_eq!(list, expected);
    let speed = answer(&mut client, "get-warehouse", json!({"action": "speed"})).await;
    assert_eq!(
        (&speed["action"], &speed["results"]),
        (
            &json!("speed"),
            &json!([{
                "type": "speed", "id": 607_020_000, "resource_id": 607_020_000,
                "resource_quantity": "2",
            }])
        )
    );
    // WP-2.9 (official, F 17974): `delete` destroys the entry, named by its id (the item); the list follows.
    let destroy = json!({"action": "delete", "id": "650001120"});
    let after = answer(&mut client, "get-warehouse", destroy).await;
    assert_eq!(after["action"], "list");
    let last = owner.asked.lock().unwrap().pop();
    assert_eq!(
        last,
        Some((KNOWN_CHARACTER, ClanAct::DestroyMaterial(650_001_120)))
    );
    // Without an id it asks for nothing.
    client
        .emit("get-warehouse", json!({"action": "delete"}))
        .await;
    client.expect_quiet().await;
    assert_eq!(owner.asked.lock().unwrap().len(), 0);
    let hurry = json!({
        "name": "UseSpeed", "action": "use", "resource_id": "607020000", "building_id": "1",
    });
    let sped = answer(&mut client, "store", hurry).await;
    let expected = json!({"event": "store", "name": "UseSpeed", "building_id": 1, "new_time": 30});
    assert_eq!(sped, expected);
    let last = owner.asked.lock().unwrap().pop();
    let act = ClanAct::SpeedUp {
        building: 1,
        item: 607_020_000,
    };
    assert_eq!(last, Some((KNOWN_CHARACTER, act)));
    let shop = answer(&mut client, "store", json!({"type": "shop"})).await;
    let premium = json!({"id": 13, "name": "Clan Premium", "price": 10_000, "status": 1});
    let expected = json!({"event": "store", "SubType": "shop", "results": [premium]});
    assert_eq!(shop, expected);
    // The window has no answer to a purchase.
    let buy = json!({"name": "ITEM", "action": "buy", "id": "13", "quantity": "1"});
    client.emit("store", buy).await;
    client.expect_quiet().await;
    let last = owner.asked.lock().unwrap().pop();
    let act = ClanAct::Buy { good: 13, count: 1 };
    assert_eq!(last, Some((KNOWN_CHARACTER, act)));
    for (kind, money) in [
        ("GOLD", ClanMoney::Gold),
        ("BP", ClanMoney::BattlePoints),
        ("CASH", ClanMoney::Cash),
        ("ACP", ClanMoney::ActionPoints),
    ] {
        let gift = json!({"type": kind, "quantity": "300"});
        let reply = answer(&mut client, "deposit", gift).await;
        assert_eq!(reply, json!({"event": "deposit", "action_type": "balance"}));
        let last = owner.asked.lock().unwrap().pop();
        let act = ClanAct::Donate { money, amount: 300 };
        assert_eq!(last, Some((KNOWN_CHARACTER, act)));
    }
    let gift = json!({"type": "ITEM", "value": "650001120", "quantity": "3"});
    let reply = answer(&mut client, "deposit", gift).await;
    assert_eq!(reply["action_type"], "item");
    let last = owner.asked.lock().unwrap().pop();
    let act = ClanAct::DonateMaterial {
        item: 650_001_120,
        count: 3,
    };
    assert_eq!(last, Some((KNOWN_CHARACTER, act)));
    // A kind or a number that is none asks for nothing.
    for gift in [
        json!({"type": "NOAH", "quantity": "3"}),
        json!({"type": "GOLD", "quantity": "many"}),
        json!({"type": "ITEM", "quantity": "3"}),
    ] {
        client.emit("deposit", gift).await;
    }
    client.expect_quiet().await;
    assert_eq!(owner.asked.lock().unwrap().len(), 0);
}

// covers: socketio:clan.c2s.get_clans socketio:clan.s2c.clan_list_reply socketio:clan.c2s.get_clan socketio:clan.s2c.clan_reply
#[tokio::test]
async fn the_windows_of_other_clans_get_the_keys_they_read() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let listed = json!({
        "id": 12, "name": "Wolves", "flag": 0, "grade": 1, "ranking": 1, "min_level": 10,
        "min_point": 5, "application_type": 1, "total_member": 2, "max_member": 31,
        "total_bp": "14",
    });
    let ally = json!({
        "id": 12, "name": "Wolves", "leadername": "Bea", "grade": 1, "total_bp": "14",
    });
    let open = ClanSearch::Open {
        grade: 1,
        level: 60,
        points: 7,
    };
    for (payload, kind, row, search) in [
        (
            json!({"search": "wol"}),
            "",
            &listed,
            ClanSearch::Named("wol".to_owned()),
        ),
        (
            json!({"min_grade": "1", "min_level": "60", "min_point": "7"}),
            "",
            &listed,
            open,
        ),
        // P9-342: the clan browser's own list, the open clans in a random order (one clan here).
        (
            json!({"order": "rand"}),
            "",
            &listed,
            ClanSearch::Open {
                grade: 0,
                level: 0,
                points: 0,
            },
        ),
        (
            json!({"type": "ranking"}),
            "ranking",
            &listed,
            ClanSearch::Ranking,
        ),
        (
            json!({"type": "alliance_child"}),
            "alliance_child",
            &ally,
            ClanSearch::Ally,
        ),
        (
            json!({"type": "alliance_parent"}),
            "alliance_parent",
            &ally,
            ClanSearch::Ally,
        ),
    ] {
        let reply = answer(&mut client, "get-clans", payload).await;
        let expected = json!({"event": "get-clans", "SubType": kind, "results": [row]});
        assert_eq!(reply, expected);
        let last = owner.searched.lock().unwrap().pop();
        assert_eq!(last, Some((KNOWN_CHARACTER, search)));
    }
    let row = |character: i64, name: &str, role: i32, is_online: i32| {
        json!({
            "character_id": character, "name": name, "class": 101, "level": 60, "awakelevel": 2,
            "role": role, "is_online": is_online,
        })
    };
    let reply = answer(&mut client, "get-clan", json!({"id": "12", "hash": "x"})).await;
    let expected = json!({
        "event": "get-clan",
        "clan": {
            "id": 12, "nation": 1, "leader": 17, "leader_name": "Bea", "grade": 1,
            "application_type": 1, "min_level": 10, "min_point": 5, "total_member": 2,
            "max_member": 31,
        },
        "members": [row(17, "Bea", 50, 0), row(KNOWN_CHARACTER, "Tester", 0, 1)],
    });
    assert_eq!(reply, expected);
    client
        .emit("get-clan", json!({"id": "13", "hash": "x"}))
        .await;
    client.expect_quiet().await;
}

// covers: socketio:clan.c2s.get_requests socketio:clan.s2c.own_applications_reply socketio:clan.s2c.applications_reply socketio:clan.c2s.clan_capes socketio:clan.s2c.capes_reply socketio:clan.c2s.clan_logs socketio:clan.s2c.clan_logs_reply
#[tokio::test]
async fn applications_capes_and_the_diary_are_shown() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let own = json!({
        "event": "get-requests", "self": "self",
        "result": [{"id": 12, "clan_name": "Wolves", "status": 0}],
    });
    let mine = json!({"sender": "me", "self": "self"});
    assert_eq!(answer(&mut client, "get-requests", mine).await, own);
    let cancel = json!({"action": "cancel", "id": "12"});
    assert_eq!(answer(&mut client, "get-requests", cancel).await, own);
    let last = owner.asked.lock().unwrap().pop();
    assert_eq!(
        last,
        Some((KNOWN_CHARACTER, ClanAct::CancelApplication(12)))
    );
    let waiting = answer(
        &mut client,
        "get-requests",
        json!({"page": "", "limit": ""}),
    )
    .await;
    let expected = json!({
        "event": "get-requests",
        "result": [{
            "id": 18, "name": "Cem", "class": 102, "level": 40, "is_online": 1,
            "loyalty": "9000000000", "loyaltymonthly": 8, "updated_at": "2026-12-22T10:00:00Z",
            "status": 0,
        }],
    });
    assert_eq!(waiting, expected);

    let shelf = json!({
        "event": "capes", "clan": {"grade": 1},
        "results": [
            {"cape_id": 101, "type": "gold", "price": "60", "status": 1},
            {"cape_id": 102, "type": "bp", "price": "70", "status": 1},
            {"cape_id": 103, "type": "cash", "price": "80", "status": 1},
        ],
    });
    let list = json!({"action": "list"});
    assert_eq!(answer(&mut client, "clan-capes", list).await, shelf);
    let buy = json!({"action": "buy", "id": "101", "sub_type": "buy"});
    assert_eq!(answer(&mut client, "clan-capes", buy).await, shelf);
    let last = owner.asked.lock().unwrap().pop();
    assert_eq!(last, Some((KNOWN_CHARACTER, ClanAct::BuyCape(101))));

    let diary = answer(&mut client, "clan-logs", json!({})).await;
    let row = json!({"text": "Bea joined", "created_at": "2026-12-22T10:00:00Z"});
    assert_eq!(diary, json!({"event": "clan-logs", "results": [row]}));
}

/// The Clan Bank log window (P11-034, RE e4d362403): its two pages, the filter handed on, and no answer to a page it
/// does not ask for. The header is asked for on its own, never with the moves (social-desks-2: the moves read the
/// diary, the header only what the clan's state in memory holds).
// covers: socketio:clan.c2s.clan_bank socketio:clan.s2c.clan_bank_log_reply socketio:clan.s2c.clan_bank_info_reply
#[tokio::test]
async fn the_clan_bank_log_window_gets_its_pages() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let logs = answer(
        &mut client,
        "clan-bank",
        json!({"action": "logs", "filter": "put"}),
    )
    .await;
    let row = json!({
        "character_name": "Bea", "item_name": "Plank", "created_at": "2026-12-22T10:00:00Z",
        "amount": 4, "gold": "0", "type": "put",
    });
    let expected = json!({
        "event": "clan-bank", "type": "success", "action": "logs", "message": "", "results": [row],
    });
    assert_eq!(logs, expected);
    let header = answer(&mut client, "clan-bank", json!({"action": "get"})).await;
    let expected = json!({
        "event": "clan-bank", "type": "success", "action": "get", "message": "",
        "gold": "9000000000", "is_premium": 0,
    });
    assert_eq!(header, expected);
    client
        .emit("clan-bank", json!({"action": "logs", "filter": "take"}))
        .await;
    let _ = client.next_event().await;
    client.emit("clan-bank", json!({"action": "logs"})).await;
    let _ = client.next_event().await;
    client.emit("clan-bank", json!({"action": "history"})).await;
    client.expect_quiet().await;
    let banked = owner.banked.lock().unwrap().clone();
    assert_eq!(
        banked,
        [
            (KNOWN_CHARACTER, Some(BankMove::Put)),
            (KNOWN_CHARACTER, Some(BankMove::Take)),
            (KNOWN_CHARACTER, None),
        ],
        "the header asks for no moves"
    );
    assert_eq!(owner.headers.lock().unwrap().clone(), [KNOWN_CHARACTER]);
}

// covers: socketio:clan.c2s.alliance socketio:clan.c2s.update_clan socketio:clan.c2s.clan_invite
#[tokio::test]
async fn an_ally_the_terms_and_an_invitation_are_asked_for() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let answer_to = |action: &str| {
        json!({
            "action": action, "sender": "17", "accept_hash": "12", "parent_id": "12",
            "child_id": "13",
        })
    };
    let reply = |accept| ClanAct::AnswerAlly { parent: 12, accept };
    let terms = ClanTerms {
        description: "we".to_owned(),
        application_type: 1,
        minimum_level: 10,
        minimum_points: 5,
    };
    for (event, payload, act) in [
        (
            "alliance",
            json!({"action": "invite", "character_id": "17"}),
            ClanAct::AskAlly(17),
        ),
        ("alliance", answer_to("accept"), reply(true)),
        ("alliance", answer_to("denied"), reply(false)),
        (
            "alliance",
            json!({"action": "quit"}),
            ClanAct::EndAlly(None),
        ),
        (
            "alliance",
            json!({"action": "remove", "clan_id": "13"}),
            ClanAct::EndAlly(Some(13)),
        ),
        ("invite", json!({"id": "18"}), ClanAct::Invite(18)),
        (
            "update-clan",
            json!({
                "application_type": "1", "min_level": "10", "min_point": "5",
                "requirements": "", "description": "we",
            }),
            ClanAct::Describe(terms),
        ),
    ] {
        client.emit(event, payload).await;
        client.expect_quiet().await;
        let last = owner.asked.lock().unwrap().pop();
        assert_eq!(last, Some((KNOWN_CHARACTER, act)));
    }
    for payload in [
        json!({"action": "invite"}),
        json!({"action": "accept"}),
        json!({"action": "remove"}),
        json!({"action": "marry"}),
    ] {
        client.emit("alliance", payload).await;
    }
    client.expect_quiet().await;
    assert!(owner.asked.lock().unwrap().is_empty());
}

// covers: socketio:clan.s2c.joined_clan socketio:clan.s2c.left_clan socketio:clan.s2c.clan_described socketio:clan.s2c.clan_invitation socketio:clan.s2c.alliance_request
#[tokio::test]
async fn what_changes_for_a_player_is_pushed_to_its_socket() {
    let server = start().await;
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let clans = &server.clans;
    let me = KNOWN_CHARACTER;
    clans.joined(me, &wolves());
    clans.left(me, &wolves());
    clans.described(me, &wolves());
    clans.invited(me, 17, "Bea", "Wolves");
    clans.ally_asked(me, 17, "Wolves", 12, 13);
    for expected in [
        json!({"event": "join-clan", "text": "You are in the clan Wolves now.", "clan": clan_json()}),
        json!({
            "event": "quit-clan", "message": "You are no longer in the clan Wolves.",
            "subType": "information", "clan": clan_json(),
        }),
        json!({
            "type": "update_clan", "application_type": 1, "min_level": 10, "min_point": 5,
            "description": "we",
        }),
        json!({"type": "invite", "clan_name": "Wolves", "invite_name": "Bea", "hash": "17"}),
        json!({
            "event": "alliance_request", "message": "The clan Wolves asks for an alliance.",
            "sender": "17", "accept_hash": "12", "parent_id": "12", "child_id": "13",
        }),
    ] {
        assert_eq!(client.next_event().await, ("message".to_owned(), expected));
    }
}

/// There is no PvP server that several game servers share: the gate keeps its own places, and a choice from
/// the empty list goes nowhere.
// covers: socketio:clan.c2s.teleport_event socketio:clan.s2c.global_server_reply
#[tokio::test]
async fn the_gate_is_offered_no_shared_pvp_server() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    for window in ["gate", "globalmenu"] {
        let ask = json!({"action": "servers", "self": window});
        let reply = answer(&mut client, "teleport-event", ask).await;
        let expected = json!({
            "type": "success", "event": "global-server", "self": window, "results": [],
        });
        assert_eq!(reply, expected);
    }
    let go = json!({"action": "teleport", "port": "9500"});
    client.emit("teleport-event", go).await;
    client.expect_quiet().await;
    assert!(owner.asked.lock().unwrap().is_empty());
}

/// K392: the price question of the name window is answered with the clan's 2,750 Rise Cash (official forum guide);
/// a new name is a rename for that Rise Cash, the scroll's event a rename with the scroll (K384 (5)). A request that
/// is neither is malformed and asks nothing.
// covers: socketio:clan.c2s.clan_name_change socketio:clan.c2s.clan_name_change_item
// covers: socketio:clan.s2c.clan_name_change_price
#[tokio::test]
async fn the_name_window_gets_its_price_and_asks_for_the_new_name() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let ask = json!({"action": "price", "self": "clanname"});
    let price = answer(&mut client, "clan-name-change", ask).await;
    let expected = json!({
        "event": "clan-name-change", "self": "clanname", "price": 2_750, "currency": "cash",
    });
    assert_eq!(price, expected);
    client
        .emit("clan-name-change", json!({"name": "Foxes"}))
        .await;
    client
        .emit("clan-name-change-item", json!({"name": "Bears"}))
        .await;
    for malformed in [json!({}), json!({"action": "pay"}), json!({"name": 7})] {
        client.emit("clan-name-change", malformed).await;
    }
    client.emit("clan-name-change-item", json!({})).await;
    client.expect_quiet().await;
    let asked = owner.asked.lock().unwrap().clone();
    assert_eq!(
        asked,
        [
            (KNOWN_CHARACTER, ClanAct::Rename("Foxes".to_owned())),
            (KNOWN_CHARACTER, ClanAct::RenameWithItem("Bears".to_owned())),
        ]
    );
}

/// K384 (5), built by guess (K384.2): the Clan Faction Change window's price question is answered with the cost
/// (38,000, the official window picture of F 18278, K411) and the clan's Rise Cash; any other action asks the owner for the change of the whole clan (K391 (2)). A
/// request whose action is no text is malformed and asks nothing.
// covers: socketio:clan.c2s.nation_change socketio:clan.s2c.nation_change_price
#[tokio::test]
async fn the_faction_change_window_gets_its_price_and_asks_for_the_change() {
    let server = start().await;
    let owner = Arc::new(Owner::default());
    server.clans.open(owner.clone());
    let (mut client, _) = connect(&server, KNOWN_SESSION).await;
    let price = answer(&mut client, "nation-change", json!({"action": "price"})).await;
    assert_eq!(
        price,
        json!({"event": "nation-change", "price": 38_000, "balance": wolves().balances.cash})
    );
    client
        .emit("nation-change", json!({"action": "confirm"}))
        .await;
    client.emit("nation-change", json!({"action": 1})).await;
    client.expect_quiet().await;
    let asked = owner.asked.lock().unwrap().clone();
    assert_eq!(asked, [(KNOWN_CHARACTER, ClanAct::ChangeNation)]);
}
