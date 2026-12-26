use serde_json::json;

use super::*;

fn entry() -> DrawEntry {
    DrawEntry::active(
        DrawFacts {
            id: 479,
            lucky_id: 71,
            title: "Lucky Draw (Lv34)".to_owned(),
            requirements: vec![
                Requirement {
                    kind: RequirementKind::Gold,
                    item_id: 900_000_000,
                    quantity: 500_000,
                },
                Requirement {
                    kind: RequirementKind::Item,
                    item_id: 508_210_007,
                    quantity: 50,
                },
            ],
            rewards: vec![Prize {
                reward: vec![PrizeItem::new(385_166_000, 1, 0)],
            }],
            players: 127,
            minimum_players: 1,
            maximum_players: 10_000,
            maximum_tickets: 10,
        },
        1_800_013_966,
        1_800_000_000,
    )
}

fn participant(character_id: i64, total: u32) -> Participant {
    Participant {
        name: format!("Player{character_id}"),
        character_id,
        total,
    }
}

/// The recorded draw 479 without the keys the module leaves out.
fn entry_json() -> Value {
    json!({
        "id": 479,
        "lucky_id": 71,
        "title": "Lucky Draw (Lv34)",
        "requirements": [
            { "type": "GOLD", "item_id": 900_000_000, "quantity": 500_000 },
            { "type": "ITEM", "item_id": 508_210_007, "quantity": 50 }
        ],
        "rewards": [{ "reward": [{
            "ITEM_ID": "385166000", "COUNT": "1", "DURATION": "0", "EXP": "0", "FLAG": "0", "RENTAL": "0"
        }] }],
        "current_joiner": 127,
        "min_joiner": 1,
        "max_joiner": 10_000,
        "max_unique_user": 10,
        "expiration": 1_800_013_966,
        "remaining_time": 13_966,
        "status": "active",
        "is_complete": 0
    })
}

#[test]
fn recorded_requests_are_read() {
    for (payload, expected) in [
        (
            json!({ "action": "list", "status": "active" }),
            LuckyRequest::List,
        ),
        (
            json!({ "action": "detail", "id": "479" }),
            LuckyRequest::Detail { id: 479 },
        ),
        (
            json!({ "action": "participants", "id": "479" }),
            LuckyRequest::Participants { id: 479 },
        ),
        (json!({ "action": "joined" }), LuckyRequest::Joined),
        (
            json!({ "action": "winners", "id": "479" }),
            LuckyRequest::Winners { id: 479 },
        ),
    ] {
        assert_eq!(LuckyRequest::read(&payload), Ok(expected));
    }
}

#[test]
fn join_ignores_the_items_of_the_client() {
    let payload = json!({
        "action": "join",
        "id": "479",
        "items": [{ "item_id": 900_000_000, "quantity": 1 }]
    });
    assert_eq!(
        LuckyRequest::read(&payload),
        Ok(LuckyRequest::Join { id: 479 })
    );
}

#[test]
fn malformed_requests_are_refused() {
    for payload in [json!(null), json!([]), json!({}), json!({ "action": 5 })] {
        assert_eq!(
            LuckyRequest::read(&payload),
            Err(LuckyRequestError::NoAction)
        );
    }
    for payload in [
        json!({ "action": "list" }),
        json!({ "action": "list", "status": "past" }),
        json!({ "action": "draw" }),
    ] {
        assert_eq!(
            LuckyRequest::read(&payload),
            Err(LuckyRequestError::UnknownAction)
        );
    }
    for id in [
        json!(null),
        json!(""),
        json!("0"),
        json!("-4"),
        json!("+4"),
        json!("4x"),
        json!("9223372036854775808"),
        json!("00000000000000000479"),
        json!(4.5),
        json!(-4),
        json!({ "id": 4 }),
    ] {
        let payload = json!({ "action": "join", "id": id });
        assert_eq!(
            LuckyRequest::read(&payload),
            Err(LuckyRequestError::NoDraw),
            "{payload}"
        );
    }
}

#[test]
fn list_and_detail_match_the_record() {
    let list = LuckyReply::List {
        results: vec![entry()],
        event: REQUEST_EVENT,
    };
    assert_eq!(
        serde_json::to_value(list).unwrap(),
        json!({ "action": "list", "event": "lucky", "results": [entry_json()] })
    );
    let detail = LuckyReply::Detail {
        results: Box::new(entry()),
        total_ticket: 410,
        event: REQUEST_EVENT,
    };
    assert_eq!(
        serde_json::to_value(detail).unwrap(),
        json!({
            "action": "detail", "event": "lucky", "results": entry_json(), "total_ticket": 410
        })
    );
}

/// The names are made up; the keys are the recorded ones and nothing else, so no account data.
#[test]
fn participants_match_the_record_and_hold_no_account_data() {
    let players = vec![participant(7, 1), participant(9, 5), participant(8, 5)];
    let results = json!([
        { "name": "Player8", "character_id": 8, "total": 5 },
        { "name": "Player9", "character_id": 9, "total": 5 },
        { "name": "Player7", "character_id": 7, "total": 1 }
    ]);
    let reply = LuckyReply::Participants {
        results: listed(players.clone()),
        event: REQUEST_EVENT,
    };
    assert_eq!(
        serde_json::to_value(reply).unwrap(),
        json!({ "action": "participants", "event": "lucky", "results": results })
    );
    let push = LuckyReply::LuckyJoined {
        max_joiner: 10_000,
        active_lucky_id: 479,
        current_joiner: 3,
        results: listed(players),
        event: REQUEST_EVENT,
    };
    assert_eq!(
        serde_json::to_value(push).unwrap(),
        json!({
            "action": "lucky_joined", "event": "lucky", "max_joiner": 10_000,
            "active_lucky_id": 479, "current_joiner": 3, "results": results
        })
    );
}

#[test]
fn at_most_fifty_players_are_listed() {
    let players = (1..=60).map(|id| participant(id, 1)).collect();
    let shown = listed(players);
    assert_eq!(shown.len(), LISTED_PLAYERS);
    assert_eq!(shown[49].character_id, 50);
}

#[test]
fn a_draw_past_its_end_has_no_time_left() {
    let facts = DrawFacts {
        id: 1,
        lucky_id: 1,
        title: String::new(),
        requirements: Vec::new(),
        rewards: Vec::new(),
        players: 0,
        minimum_players: 1,
        maximum_players: 1,
        maximum_tickets: 1,
    };
    assert_eq!(DrawEntry::active(facts, 100, 160).remaining_time, 0);
}
