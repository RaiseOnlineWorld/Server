//! Server notices on the clan socket (Phase 2, chat E2E fixes): the clan-socket s2c event
//! `notice-message {type, message, event, position}` is the official top-of-screen banner
//! (official session 3 S3.2; the peer's read of the official captures, 2026-12-11: a broadcast to
//! every connected clan socket, no relevancy). A GM notice reaches the verified clan sockets of
//! the players it addresses: those of the GM's instance (`Server_GmNotice`) or every one
//! (`Server_GmNoticeGlobal`, the admin API's notice). The chat task keeps the verified clan
//! sockets (their `handshake_login` named the character), so it sends them; the server wiring
//! hands the notices in through the [`NoticeSink`].

use ro_protocol::socketio::{NoticeMessage, ShoutItem};
use tokio::sync::mpsc;

use super::{ChatTask, Command, SERVICE, deliver};
use crate::sio;

/// The clan service's name in the log lines of a notice emit.
const CLAN: &str = "clan";

/// `position` of the top banner (observed: the official server's notices).
pub const POSITION_TOP: i32 = 1;
/// `position` of a notice without `ShowTopNotice`: the other placement, seen once (guessed,
/// `docs/phase-2/guessed-values.md`).
pub const POSITION_OTHER: i32 = 0;

/// A server notice and who gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerNotice {
    /// The players whose clan sockets get it.
    pub to: NoticeScope,
    /// The text (never logged, R-SEC-1).
    pub text: String,
    /// The top banner (`ShowTopNotice`); otherwise the other placement.
    pub top: bool,
    /// The `shout-iteminfo` card sent instead of the banner, for a rare item (K384 (6)).
    pub shout: Option<ItemShout>,
}

/// A rare item for the clan socket's `shout-iteminfo` card (catalog `shout_item`; RE K384.1): the server wiring
/// fills it from the game's announcement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemShout {
    /// The name of the player.
    pub player_name: String,
    /// The item.
    pub item: i32,
    /// How it got it: a value of `EShoutItemInfoType`.
    pub kind: i32,
    /// The station (`BlackSmith`, `Exchange`, `Crafting`) or the game's text for a drop.
    pub target_name: String,
    /// The zone.
    pub zone: i32,
    /// The wire number of the zone's channel.
    pub zone_number: i32,
    /// The channel's display name ("Dorion 7").
    pub zone_name: String,
}

/// Whose clan sockets get a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeScope {
    /// The players with these character ids.
    Characters(Vec<i64>),
    /// Every verified clan socket.
    Everyone,
}

/// Where the server wiring hands the GM notices to the chat task; waits for room in its queue
/// (a lifecycle command, never dropped) and does nothing after the task ended.
#[derive(Debug, Clone)]
pub struct NoticeSink {
    pub(super) tx: mpsc::WeakSender<Command>,
}

impl NoticeSink {
    /// Hands `notice` to the chat task.
    pub async fn send(&self, notice: ServerNotice) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::Notice(notice)).await;
        }
    }
}

impl ChatTask {
    /// Emits `notice-message` to the verified clan sockets `notice` addresses.
    pub(super) fn notice(&mut self, notice: &ServerNotice) {
        if let Some(shout) = &notice.shout {
            self.shout(&notice.to, shout);
            return;
        }
        let position = if notice.top {
            POSITION_TOP
        } else {
            POSITION_OTHER
        };
        let message = NoticeMessage::new(notice.text.clone(), position);
        let mut sockets = 0_usize;
        for clan in self.clan_sockets.values() {
            let addressed = match &notice.to {
                NoticeScope::Everyone => true,
                NoticeScope::Characters(characters) => characters.contains(&clan.character),
            };
            if addressed && clan.socket.connected() {
                sio::emit(
                    &clan.tap,
                    &clan.socket,
                    CLAN,
                    NoticeMessage::EVENT,
                    &message,
                );
                sockets += 1;
            }
        }
        tracing::debug!(
            service = SERVICE,
            everyone = matches!(notice.to, NoticeScope::Everyone),
            position,
            sockets,
            "server notice sent to the clan sockets"
        );
    }

    /// Emits the `shout-iteminfo` card of `shout` to the verified clan sockets `to` addresses (K384 (6)).
    fn shout(&mut self, to: &NoticeScope, shout: &ItemShout) {
        let card = ShoutItem::new(
            shout.player_name.clone(),
            shout.target_name.clone(),
            shout.item.to_string(),
            shout.kind.to_string(),
            shout.zone.to_string(),
            shout.zone_number.to_string(),
            shout.zone_name.clone(),
        );
        let mut sockets = 0_usize;
        for clan in self.clan_sockets.values() {
            let addressed = match to {
                NoticeScope::Everyone => true,
                NoticeScope::Characters(characters) => characters.contains(&clan.character),
            };
            if addressed && clan.socket.connected() {
                sio::emit(&clan.tap, &clan.socket, CLAN, ShoutItem::EVENT, &card);
                sockets += 1;
            }
        }
        tracing::debug!(
            service = SERVICE,
            item_id = shout.item,
            kind = shout.kind,
            sockets,
            "item shout sent to the clan sockets"
        );
    }
}
