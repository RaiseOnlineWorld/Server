//! The dungeon window of a clan on the clan socket (Phase 7 Task 11c): `guild-boss`, its START button's
//! `guild-boss-control` (U11, `docs/phase-9/re-u9-u10-u11-u15-ranking-guildboss-recovery.md`), and `get-clan` as that
//! window sends it, with `self` `dungeon` and no clan.
//!
//! The keys are those the window reads (`docs/phase-7/re-dungeons.md`, "The clan boss"): `guild_status` below 0 = the
//! room is being opened, 0 = there is none, above 0 = members may enter; `guild_boss` 0 = the clan has no entry, and
//! the window asks the store for the price. Our clans have their free entry of the day, so it is always 1: nothing is
//! sold (the price is not known). Whether that entry is used is said when the leader opens.

use futures::future::BoxFuture;
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use super::seat::ClanSeat;
use super::{DIRECTORY_TIMEOUT, SERVICE};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The event of the window.
pub const EVENT: &str = "guild-boss";
/// The event of the window's START button.
pub const CONTROL_EVENT: &str = "guild-boss-control";
/// `controltype` of the START button: it opens the room (`guessed`).
const START: &str = "START";
/// The event the window asks its first state with.
const GET_CLAN: &str = "get-clan";
/// `self` of that question.
const WINDOW: &str = "dungeon";
/// The event the client hears everything of the clans on.
pub(super) const MESSAGE: &str = "message";

/// The room of the clan boss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossRoom {
    /// The clan has none, or the player has no clan.
    None,
    /// It is being opened.
    Starting,
    /// Members may enter.
    Open,
}

impl BossRoom {
    /// `guild_status`.
    const fn status(self) -> i32 {
        match self {
            Self::None => 0,
            Self::Starting => -1,
            Self::Open => 1,
        }
    }

    /// The message to a window that is open.
    pub(super) fn message(self) -> Value {
        json!({ "event": EVENT, "guild_status": self.status() })
    }
}

/// What a member does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossAsk {
    /// Open the room: the leader alone.
    Open,
    /// Enter it.
    Join,
}

/// Who runs the clan boss: the server. Everything is asked for the character of a verified socket.
pub trait BossDesk: Send + Sync + 'static {
    /// The room of the clan of `character`.
    fn room(&self, character: i64) -> BoxFuture<'static, BossRoom>;

    /// Opens the room or enters it; what became of it is told in the game.
    fn ask(&self, by: i64, ask: BossAsk) -> BoxFuture<'static, ()>;
}

/// Whether `event` with `payload` is one of this window's.
pub(super) fn takes(event: &str, payload: &Value) -> bool {
    event == EVENT
        || event == CONTROL_EVENT
        || (event == GET_CLAN && payload.get("self").and_then(Value::as_str) == Some(WINDOW))
}

/// Carries out and answers one event of the window.
pub(super) async fn on_event(
    seat: &ClanSeat,
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
) {
    let Some(desk) = seat.bosses() else {
        return;
    };
    if event == GET_CLAN {
        sio::accepted(SERVICE, "get-clan", &json!({ "self": WINDOW }));
        let Some(by) = seat.character() else {
            return;
        };
        let room = desk.room(by);
        if let Ok(room) = tokio::time::timeout(DIRECTORY_TIMEOUT, room).await {
            let clan = json!({ "guild_status": room.status(), "guild_boss": 1 });
            let reply = json!({ "event": GET_CLAN, "self": WINDOW, "clan": clan });
            sio::emit(tap, socket, SERVICE, MESSAGE, &reply);
        }
        return;
    }
    let (ask, name, accepted) = if event == CONTROL_EVENT {
        match payload.get("controltype").and_then(Value::as_str) {
            Some(START) => (
                BossAsk::Open,
                CONTROL_EVENT,
                json!({ "controltype": START }),
            ),
            _ => {
                SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss control");
                return;
            }
        }
    } else {
        match payload.get("action").and_then(Value::as_str) {
            Some("open") => (BossAsk::Open, EVENT, json!({ "action": "open" })),
            Some("join") => (BossAsk::Join, EVENT, json!({ "action": "join" })),
            _ => {
                SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss request");
                return;
            }
        }
    };
    sio::accepted(SERVICE, name, &accepted);
    if let Some(by) = seat.playing(socket).await {
        desk.ask(by, ask).await;
    }
}
