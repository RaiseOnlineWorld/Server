use ro_protocol::socketio::LuckyJoinedList;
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

/// RE E8: the `items` of a join hold the one entry option the player chose, `{type, item_id, quantity}` as text; a
/// number is taken as well. Without `items` the join names no option.
#[test]
fn join_reads_the_one_chosen_entry_option() {
    let payload = json!({
        "action": "join",
        "id": "479",
        "items": [{ "type": "ITEM", "item_id": "508210007", "quantity": "50" }]
    });
    let coins = JoinChoice {
        kind: RequirementKind::Item,
        item_id: 508_210_007,
        quantity: 50,
    };
    assert_eq!(
        LuckyRequest::read(&payload),
        Ok(LuckyRequest::Join {
            id: 479,
            choice: Some(coins)
        })
    );
    let gold = json!({
        "action": "join",
        "id": 479,
        "items": [{ "type": "GOLD", "item_id": 900_000_000, "quantity": 500_000 }]
    });
    assert_eq!(
        LuckyRequest::read(&gold),
        Ok(LuckyRequest::Join {
            id: 479,
            choice: Some(JoinChoice {
                kind: RequirementKind::Gold,
                item_id: 900_000_000,
                quantity: 500_000,
            })
        })
    );
    assert_eq!(
        LuckyRequest::read(&json!({ "action": "join", "id": "479" })),
        Ok(LuckyRequest::Join {
            id: 479,
            choice: None
        })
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

// covers: socketio:clan.s2c.lucky_list socketio:clan.s2c.lucky_detail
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
// covers: socketio:clan.s2c.lucky_participants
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

/// P9-495: every answer is its catalog record; the joined list holds the draws of the player.
// covers: socketio:clan.s2c.lucky_joined_list
#[test]
fn the_answers_are_their_catalog_records() {
    let joined = LuckyReply::Joined {
        results: vec![entry()],
        event: REQUEST_EVENT,
    };
    assert_eq!(
        joined.to_payload(),
        LuckyPayload::Joined(LuckyJoinedList::new(vec![entry_json()]))
    );
    assert_eq!(
        serde_json::to_value(&joined).unwrap(),
        json!({ "action": "joined", "event": "lucky", "results": [entry_json()] })
    );
    let winners = LuckyReply::Winners {
        winners: vec![WinnerEntry {
            name: "Player7".to_owned(),
            deposit: 3,
            rewards: vec![PrizeItem::new(385_166_000, 1, 0)],
        }],
        event: REQUEST_EVENT,
    };
    assert!(matches!(winners.to_payload(), LuckyPayload::Winners(_)));
    assert_eq!(
        serde_json::to_value(&winners).unwrap()["winnersData"][0]["deposit"],
        json!(3)
    );
    assert_eq!(
        serde_json::to_value(LuckyPayload::line(false, "Over.")).unwrap(),
        json!({ "type": "error", "message": "Over." })
    );
    assert_eq!(
        serde_json::to_value(LuckyPayload::line(true, "Done.")).unwrap(),
        json!({ "type": "success", "message": "Done." })
    );
}

/// P9-495: a key of the wrong type refuses the request. RE E8: the `items` of a `join` are one entry option or absent
/// (`null` counts as absent); any other form refuses the join (R-PROTO-7).
#[test]
fn keys_of_the_wrong_type_are_refused() {
    for (payload, refused) in [
        (
            json!({ "action": "list", "status": 7 }),
            LuckyRequestError::UnknownAction,
        ),
        (
            json!({ "action": "joined", "id": [4] }),
            LuckyRequestError::UnknownAction,
        ),
        (
            json!({ "action": "detail", "id": true }),
            LuckyRequestError::NoDraw,
        ),
    ] {
        assert_eq!(LuckyRequest::read(&payload), Err(refused), "{payload}");
    }
    let absent = json!({ "action": "join", "id": 479, "items": null });
    assert_eq!(
        LuckyRequest::read(&absent),
        Ok(LuckyRequest::Join {
            id: 479,
            choice: None
        })
    );
    let option = |kind: &str, item: &str, quantity: &str| json!({ "type": kind, "item_id": item, "quantity": quantity });
    let mut refused = 0;
    for items in [
        json!("x"),
        json!(5),
        json!({ "a": 1 }),
        json!([]),
        json!([option("ITEM", "1", "1"), option("ITEM", "2", "1")]),
        json!([option("COIN", "900000000", "1")]),
        json!([option("ITEM", "-5", "1")]),
        json!([option("ITEM", "5", "0")]),
        json!([option("ITEM", "99999999999", "1")]),
        json!([{ "type": "ITEM", "item_id": "5" }]),
    ] {
        let payload = json!({ "action": "join", "id": 479, "items": items });
        assert_eq!(
            LuckyRequest::read(&payload),
            Err(LuckyRequestError::BadChoice),
            "{payload}"
        );
        refused += 1;
    }
    assert_eq!(refused, 10, "vacuum guard");
}
