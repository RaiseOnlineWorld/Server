//! The dungeon window of a clan on the clan socket (Phase 7 Task 11c): `guild-boss`, its START button's
//! `guild-boss-control` (U11, `docs/phase-9/re-u9-u10-u11-u15-ranking-guildboss-recovery.md`), and `get-clan` as that
//! window sends it, with `self` `dungeon` and no clan.
//!
//! The keys are those the window reads (`docs/phase-7/re-dungeons.md`, "The clan boss"; catalog `get_clan`,
//! `clan_dungeon_reply`, `guild_boss_state`): `guild_status` below 0 = the room is being opened, 0 = there is none,
//! above 0 = members may enter; `guild_boss` 0 = the clan has no entry, and the window asks the store for the price.
//! Our clans have their free entry of the day, so it is always the fact `socketio.clan.dungeon.guild_boss` (1,
//! `guessed`, P9-502): nothing is sold (the price is not known). Whether that entry is used is said when the leader
//! opens.

use futures::future::BoxFuture;
use ro_protocol::facts;
use ro_protocol::socketio::{
    ClanDungeonReply, ClanDungeonReplyClan, GetClan, GuildBoss, GuildBossControl, GuildBossState,
};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use super::seat::ClanSeat;
use super::{DIRECTORY_TIMEOUT, SERVICE};
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The event of the window.
pub const EVENT: &str = GuildBoss::EVENT;
/// The event of the window's START button.
pub const CONTROL_EVENT: &str = GuildBossControl::EVENT;
/// `controltype` of the START button: it opens the room (`guessed`). The literal of the client's emit (U11).
const START: &str = "START";
/// `action` of the leader's open (Dungeon_C.FuncGuildOpenEmit).
const OPEN: &str = "open";
/// `action` of a member's entry (Dungeon_C.FuncJoin).
const JOIN: &str = "join";
/// `self` of the window's first question (Dungeon_C.FuncDungeonEmit).
const WINDOW: &str = "dungeon";
/// The event the client hears everything of the clans on.
pub(super) const MESSAGE: &str = GuildBossState::EVENT;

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
    /// `guild_status` (catalog `guild_boss_state`; the window reads only its sign, the numbers are `guessed`).
    const fn status(self) -> i32 {
        match self {
            Self::None => GuildBossState::GUILD_STATUS_CLOSED,
            Self::Starting => GuildBossState::GUILD_STATUS_STARTING,
            Self::Open => GuildBossState::GUILD_STATUS_OPEN,
        }
    }

    /// The message to a window that is open.
    pub(super) fn message(self) -> GuildBossState {
        GuildBossState::new(self.status())
    }

    /// The answer to the window's first question: the room and the entry of the clan.
    fn dungeon(self) -> ClanDungeonReply {
        ClanDungeonReply::new(ClanDungeonReplyClan {
            guild_status: self.status(),
            guild_boss: facts::SOCKETIO_CLAN_DUNGEON_GUILD_BOSS,
        })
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
        || (event == GetClan::EVENT && payload.get("self").and_then(Value::as_str) == Some(WINDOW))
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
    if event == GetClan::EVENT {
        let request = sio::decode::<GetClan>(tap, SERVICE, GetClan::EVENT, payload);
        if request.and_then(|request| request.window).as_deref() != Some(WINDOW) {
            return;
        }
        let Some(by) = seat.character() else {
            return;
        };
        let room = desk.room(by);
        if let Ok(room) = tokio::time::timeout(DIRECTORY_TIMEOUT, room).await {
            sio::emit(
                tap,
                socket,
                SERVICE,
                ClanDungeonReply::EVENT,
                &room.dungeon(),
            );
        }
        return;
    }
    let ask = if event == CONTROL_EVENT {
        let Some(control) =
            sio::decode::<GuildBossControl>(tap, SERVICE, GuildBossControl::EVENT, payload)
        else {
            SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss control");
            return;
        };
        if control.control_type != START {
            SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss control");
            return;
        }
        BossAsk::Open
    } else {
        let Some(request) = sio::decode::<GuildBoss>(tap, SERVICE, GuildBoss::EVENT, payload)
        else {
            SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss request");
            return;
        };
        match request.action.as_str() {
            OPEN => BossAsk::Open,
            JOIN => BossAsk::Join,
            _ => {
                SocialViolation::Malformed.record(SERVICE, &socket.id, "clan boss request");
                return;
            }
        }
    };
    if let Some(by) = seat.playing(socket).await {
        desk.ask(by, ask).await;
    }
}
