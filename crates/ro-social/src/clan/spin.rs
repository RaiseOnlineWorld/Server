//! The payloads of the spin board on the clan socket (Phase 7 Task 28): the client's `spin` and the server's
//! `spin-message`, as the client's window reads them (`docs/phase-7/re-events.md`, 7-22 and "The windows' own
//! code"). No official socket shows them.
//!
//! **The wheels have fixed numbers in the window:** 1 free, 2 bronze, 3 silver, 4 gold key, 5 coins. The number
//! chooses the picture beside the price and the field of `balance` under it: `free`, `bronze`, `gold`, `platinum`
//! and `coin`. So a wheel that costs coins has to be number 5, or the player reads a key count.
//!
//! **The catalog's records** (P9-495, `catalog/socketio/events.toml`): the request is read through the generated
//! `Spin`, and every answer goes out as its own generated record ([`SpinPayload`]).

use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{Spin, SpinBalance, SpinGames, SpinHistory, SpinLine, SpinWon};
use serde::{Serialize, Serializer};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::SERVICE;
use crate::sio::{self, SioTap};

/// The event the client emits.
pub const REQUEST_EVENT: &str = "spin";
/// The event the server emits.
pub const REPLY_EVENT: &str = "spin-message";
/// The number of the wheel the window pays with coins.
pub const COIN_WHEEL: i16 = 5;

/// What the client asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinAsk {
    /// `games`: the wheels.
    Games,
    /// `balance`: what the player can pay with.
    Balance,
    /// `play`: one spin.
    Play {
        /// The wheel.
        wheel: i16,
    },
    /// `history`: the player's own results.
    History {
        /// The wheel.
        wheel: i16,
    },
}

impl SpinAsk {
    /// Reads the payload of a `spin` event; `None` = it is none the client sends.
    pub fn read(payload: &Value) -> Option<Self> {
        let request = serde_json::from_value::<Spin>(payload.clone()).ok()?;
        // The client writes every number as text.
        let wheel = |key: Option<&StringOrNumber>| match key? {
            StringOrNumber::String(text) if text.bytes().all(|b| b.is_ascii_digit()) => {
                text.parse().ok()
            }
            StringOrNumber::Number(number) => i16::try_from(*number).ok().filter(|n| *n >= 0),
            StringOrNumber::String(_) => None,
        };
        match request.action.as_str() {
            "games" => Some(Self::Games),
            "balance" => Some(Self::Balance),
            "play" => wheel(request.id.as_ref()).map(|wheel| Self::Play { wheel }),
            "history" => wheel(request.game_id.as_ref()).map(|wheel| Self::History { wheel }),
            _ => None,
        }
    }

    /// The `action` of the request.
    pub const fn action(self) -> &'static str {
        match self {
            Self::Games => "games",
            Self::Balance => "balance",
            Self::Play { .. } => "play",
            Self::History { .. } => "history",
        }
    }
}

/// An item of a wheel, or a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpinReward {
    /// The item.
    pub item: i32,
    /// Its pieces.
    pub count: u32,
    /// `DURATION`.
    pub duration: i32,
    /// `EXP`: the expiry.
    pub expires: i32,
    /// `RENTAL`.
    pub rental: i32,
    /// `FLAG`: `ItemFlag`.
    pub flag: u8,
}

impl SpinReward {
    /// As the wheel and the result popup read it. `icon_id` is the item's number: the window looks the item up by
    /// it.
    fn shown(&self) -> Value {
        json!({
            "icon_id": self.item.to_string(),
            "reward_qty": self.count.to_string(),
            "DURATION": self.duration.to_string(),
            "EXP": self.expires.to_string(),
            "RENTAL": self.rental.to_string(),
            "FLAG": self.flag.to_string(),
        })
    }

    /// As the list of past results reads it: another name for the item, and its pieces as a number.
    fn past(&self) -> Value {
        json!({
            "item_id": self.item.to_string(),
            "reward_qty": self.count,
            "DURATION": self.duration.to_string(),
            "EXP": self.expires.to_string(),
            "RENTAL": self.rental.to_string(),
            "FLAG": self.flag.to_string(),
        })
    }
}

/// What a request comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpinAnswer {
    /// The wheels with what lies on them, in the order of their places.
    Games(Vec<(i16, Vec<SpinReward>)>),
    /// The coins of the player.
    Balance(i64),
    /// The result of a spin, which is in the bag.
    Won(SpinReward),
    /// The last results, the newest first.
    History(Vec<SpinReward>),
    /// Why there is no spin; nothing was taken.
    Refused(String),
}

/// One answer on [`REPLY_EVENT`] as the catalog's record of its kind (P9-495).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpinPayload {
    /// `spin_games`.
    Games(SpinGames),
    /// `spin_balance`.
    Balance(SpinBalance),
    /// `spin_won`.
    Won(SpinWon),
    /// `spin_history`.
    History(SpinHistory),
    /// `spin_line`.
    Line(SpinLine),
}

impl SpinPayload {
    /// Emits it to `socket`; the wire log knows the record by its type.
    pub(crate) fn emit(&self, tap: &SioTap, socket: &SocketRef) {
        match self {
            Self::Games(p) => sio::emit(tap, socket, SERVICE, SpinGames::EVENT, p),
            Self::Balance(p) => sio::emit(tap, socket, SERVICE, SpinBalance::EVENT, p),
            Self::Won(p) => sio::emit(tap, socket, SERVICE, SpinWon::EVENT, p),
            Self::History(p) => sio::emit(tap, socket, SERVICE, SpinHistory::EVENT, p),
            Self::Line(p) => sio::emit(tap, socket, SERVICE, SpinLine::EVENT, p),
        }
    }
}

impl Serialize for SpinPayload {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Games(p) => p.serialize(s),
            Self::Balance(p) => p.serialize(s),
            Self::Won(p) => p.serialize(s),
            Self::History(p) => p.serialize(s),
            Self::Line(p) => p.serialize(s),
        }
    }
}

impl SpinAnswer {
    /// The catalog's record of the answer.
    pub fn to_payload(&self) -> SpinPayload {
        /// Keys are not sold here: their wheels are off.
        const NO_KEYS: i64 = 0;
        match self {
            Self::Games(wheels) => {
                let games: Vec<Value> = wheels
                    .iter()
                    .map(|(id, pool)| {
                        let pool: Vec<Value> = pool.iter().map(SpinReward::shown).collect();
                        json!({ "id": id, "pool": pool })
                    })
                    .collect();
                SpinPayload::Games(SpinGames::new(games))
            }
            Self::Balance(coins) => {
                SpinPayload::Balance(SpinBalance::new(*coins, NO_KEYS, NO_KEYS, NO_KEYS, NO_KEYS))
            }
            Self::Won(reward) => SpinPayload::Won(SpinWon::new(reward.shown())),
            Self::History(past) => SpinPayload::History(SpinHistory::new(
                past.iter().map(SpinReward::past).collect(),
            )),
            Self::Refused(text) => {
                SpinPayload::Line(SpinLine::new("error".to_owned(), text.clone()))
            }
        }
    }

    /// The payload of `spin-message` as JSON.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self.to_payload()).unwrap_or_else(|error| {
            tracing::error!(%error, "spin board payload not written");
            Value::Null
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_writes_its_numbers_as_text() {
        let read = |payload: Value| SpinAsk::read(&payload);
        assert_eq!(read(json!({ "action": "games" })), Some(SpinAsk::Games));
        assert_eq!(read(json!({ "action": "balance" })), Some(SpinAsk::Balance));
        assert_eq!(
            read(json!({ "action": "play", "id": "5" })),
            Some(SpinAsk::Play { wheel: 5 })
        );
        assert_eq!(
            read(json!({ "action": "history", "game_id": "5" })),
            Some(SpinAsk::History { wheel: 5 })
        );
        for wrong in [
            json!(null),
            json!({}),
            json!({ "action": "play" }),
            json!({ "action": "play", "id": "-5" }),
            json!({ "action": "play", "id": "" }),
            json!({ "action": "play", "id": "99999" }),
            json!({ "action": "play", "id": -1 }),
            json!({ "action": "history", "id": "5" }),
            json!({ "action": "win" }),
        ] {
            assert_eq!(read(wrong.clone()), None, "{wrong}");
        }
    }

    #[test]
    fn the_answers_have_the_keys_the_window_reads() {
        let chest = SpinReward {
            item: 385_054_000,
            count: 1,
            duration: 1,
            expires: 0,
            rental: 0,
            flag: 0,
        };
        let shown = json!({
            "icon_id": "385054000", "reward_qty": "1", "DURATION": "1", "EXP": "0", "RENTAL": "0",
            "FLAG": "0",
        });
        assert_eq!(
            SpinAnswer::Games(vec![(COIN_WHEEL, vec![chest])]).to_json(),
            json!({ "action": "games", "games": [{ "id": 5, "pool": [shown] }] })
        );
        assert_eq!(
            SpinAnswer::Won(chest).to_json(),
            json!({ "action": "play", "reward": shown })
        );
        let past = SpinAnswer::History(vec![chest]).to_json();
        assert_eq!(past["results"][0]["item_id"], json!("385054000"));
        assert_eq!(past["results"][0]["reward_qty"], json!(1));
        let balance = SpinAnswer::Balance(7).to_json();
        for (field, amount) in [
            ("coin", 7),
            ("free", 0),
            ("bronze", 0),
            ("gold", 0),
            ("platinum", 0),
        ] {
            assert_eq!(balance[field], json!(amount), "{field}");
        }
    }
}
