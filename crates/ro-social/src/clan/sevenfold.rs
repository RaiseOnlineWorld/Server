//! The Sevenfold gate window on the clan socket (BATCH18-G; RE 15cb255dc,
//! `docs/phase-11/re-p11-batch18e-sevenfold-gate-travel.md`): `event-action` with `event_name` `sevenfold` and
//! `action` `get_info` (the window opened) or `travel_request` (its travel button).
//!
//! **The travel** names no gate and no slot: the server picks the way in, the arrival of the player's nation in the
//! Sevenfold zone, and takes the player there by a gate-style zone change while the director lets it in. The window
//! reads no answer to it; a refusal is a line of the system channel in the game ([`SevenfoldDesk`]).
//!
//! **The window's information** (`get_info`) is answered on the same `event-action` event with `event_name`
//! `sevenfold` (RE 9ec40555f, catalog `sevenfold_gate_info`): the holder's clan and nation, the nation's colour tag and
//! the three doors, all texts the window shows as they are ([`GateInfo`]).

use futures::future::BoxFuture;
use ro_protocol::socketio::{EventAction, SevenfoldGateInfo};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use super::seat::ClanSeat;
use super::{DIRECTORY_TIMEOUT, SERVICE};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The event of the window.
pub const EVENT: &str = EventAction::EVENT;
/// `event_name` of the Sevenfold gate, the only one any asset sends.
const SEVENFOLD: &str = "sevenfold";
/// `action` of the window's first question (SevenFoldGateRequest).
const GET_INFO: &str = "get_info";
/// `action` of the travel button (SevenFoldTravelRequest).
const TRAVEL_REQUEST: &str = "travel_request";

/// What the gate window shows: texts, shown as they are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateInfo {
    /// The name of the clan that holds the zone; empty for none.
    pub clan_name: String,
    /// The name of the nation that holds the zone; empty for none.
    pub faction_name: String,
    /// The rich-text colour tag of the nation's name; empty for none.
    pub faction_color_tag: String,
    /// The three doors after the fall: the holder's clan, its nation, everybody.
    pub intervals: [String; 3],
}

impl GateInfo {
    /// The answer on the wire.
    fn reply(self) -> SevenfoldGateInfo {
        let [first, second, third] = self.intervals;
        SevenfoldGateInfo::new(
            self.clan_name,
            self.faction_name,
            self.faction_color_tag,
            first,
            second,
            third,
        )
    }
}

/// Who takes a player into the Sevenfold zone and knows the gate's state: the server. Everything is asked for the
/// character of a verified socket.
pub trait SevenfoldDesk: Send + Sync + 'static {
    /// What the gate window of `by` shows; `None` = nothing to show (no Sevenfold event, or `by` is not in the game).
    fn info(&self, by: i64) -> BoxFuture<'static, Option<GateInfo>>;

    /// `by` asks to be taken into the Sevenfold zone; what became of it is told in the game.
    fn travel(&self, by: i64) -> BoxFuture<'static, ()>;
}

/// What the window asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateAsk {
    Info,
    Travel,
}

/// The ask of a request; `None` = malformed.
fn ask_of(request: &EventAction) -> Option<GateAsk> {
    if request.event_name != SEVENFOLD {
        return None;
    }
    match request.action.as_str() {
        GET_INFO => Some(GateAsk::Info),
        TRAVEL_REQUEST => Some(GateAsk::Travel),
        _ => None,
    }
}

/// Carries out one event of the window.
pub(super) async fn on_event(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, payload: Value) {
    let ask = sio::decode::<EventAction>(tap, SERVICE, EventAction::EVENT, payload)
        .as_ref()
        .and_then(ask_of);
    let Some(ask) = ask else {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "event action");
        return;
    };
    match ask {
        GateAsk::Info => {
            let (Some(desk), Some(by)) = (seat.sevenfold(), seat.character()) else {
                return;
            };
            let info = tokio::time::timeout(DIRECTORY_TIMEOUT, desk.info(by)).await;
            if let Ok(Some(info)) = info {
                let reply = info.reply();
                sio::emit(tap, socket, SERVICE, SevenfoldGateInfo::EVENT, &reply);
            }
        }
        GateAsk::Travel => {
            let Some(desk) = seat.sevenfold() else {
                return;
            };
            if let Some(by) = seat.playing(socket).await {
                desk.travel(by).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    fn request(event_name: &str, action: &str) -> EventAction {
        EventAction {
            event_name: event_name.to_owned(),
            action: action.to_owned(),
        }
    }

    /// RE 9ec40555f: the answer carries `event_name` `sevenfold` and the six texts under the window's keys.
    #[test]
    fn the_answer_writes_the_windows_keys() {
        let info = GateInfo {
            clan_name: "Lions".to_owned(),
            faction_name: "Lunaskar".to_owned(),
            faction_color_tag: "<Red>".to_owned(),
            intervals: ["0-5 min", "5-10 min", "10-120 min"].map(str::to_owned),
        };
        let json = serde_json::to_value(info.reply()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "event_name": "sevenfold",
                "clanname": "Lions",
                "factionname": "Lunaskar",
                "factioncolortag": "<Red>",
                "firstinterval": "0-5 min",
                "secondinterval": "5-10 min",
                "thirdinterval": "10-120 min",
            })
        );
        assert_eq!(SevenfoldGateInfo::EVENT, EVENT, "the event it was asked on");
    }

    /// Only the two actions of the Sevenfold gate are read; any other name or action is malformed.
    #[test]
    fn only_the_gates_two_actions_are_read() {
        assert_eq!(
            ask_of(&request("sevenfold", "travel_request")),
            Some(GateAsk::Travel)
        );
        assert_eq!(
            ask_of(&request("sevenfold", "get_info")),
            Some(GateAsk::Info)
        );
        assert_eq!(ask_of(&request("sevenfold", "teleport")), None);
        assert_eq!(ask_of(&request("castle", "travel_request")), None);
    }
}
