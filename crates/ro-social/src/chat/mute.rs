//! Muted players (plan Phase 6 Task 19). The server wiring hands the chat task the mutes of a player with
//! their times ([`MuteSink`]): **before** World's presence update of each login, and after every change
//! of its punishments. The set replaces the one before; an empty one lifts them.
//!
//! The chat task asks at the one place every line passes before it is routed
//! (`ChatTask::deliver_line`), with the time of the delivery: say, yell, global, whisper, party, clan and
//! alliance alike, a Say that waited for its range included. A muted line reaches nobody, the sender
//! neither. The mutes are kept by character, not by socket: a new connection does not lift them.
//!
//! The sender reads the client's own line about the punishment, in the game and not in the chat
//! ([`super::binding::ChatDirectory::tell_muted`]).

use std::time::Instant;

use ro_protocol::socketio::ChatMessage;
use tokio::sync::mpsc;

use super::{ChatTask, Command, SERVICE, deliver};

/// The lines a mute stops (`EPunishmentTypes` 2, 3 and 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutedLines {
    /// Every line.
    All,
    /// Whispers only.
    Whispers,
    /// Every line but whispers.
    AllButWhispers,
}

impl MutedLines {
    /// Whether a line of `message_type` is stopped. A type the service does not know is a line too.
    fn covers(self, message_type: i32) -> bool {
        let whisper = message_type == ChatMessage::MESSAGE_TYPE_WHISPER;
        match self {
            Self::All => true,
            Self::Whispers => whisper,
            Self::AllButWhispers => !whisper,
        }
    }
}

/// One mute of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mute {
    /// What it stops.
    pub lines: MutedLines,
    /// When it starts; `None`: it has.
    pub from: Option<Instant>,
    /// When it ends; `None`: never.
    pub until: Option<Instant>,
}

impl Mute {
    /// Whether a line of `message_type` is stopped at `now`: from the start on, at the end no more.
    fn stops(&self, message_type: i32, now: Instant) -> bool {
        self.lines.covers(message_type)
            && self.from.is_none_or(|from| from <= now)
            && self.until.is_none_or(|until| now < until)
    }
}

/// Where the server wiring hands the mutes of the players to the chat task; waits for room in its queue
/// (a lifecycle command, never dropped) and does nothing after the task ended.
#[derive(Debug, Clone)]
pub struct MuteSink {
    pub(super) tx: mpsc::WeakSender<Command>,
}

impl MuteSink {
    /// `mutes` are all mutes of `character` from now on.
    pub async fn set(&self, character: i64, mutes: Vec<Mute>) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::Mutes { character, mutes }).await;
        }
    }
}

impl ChatTask {
    /// Replaces the mutes of `character`.
    pub(super) fn set_mutes(&mut self, character: i64, mutes: Vec<Mute>) {
        tracing::debug!(
            service = SERVICE,
            character_id = character,
            mutes = mutes.len(),
            "chat mutes set"
        );
        if mutes.is_empty() {
            self.mutes.remove(&character);
        } else {
            self.mutes.insert(character, mutes);
        }
    }

    /// Whether a line of `message_type` that `character` wrote is stopped at `now`.
    pub(super) fn is_muted(&self, character: i64, message_type: i32, now: Instant) -> bool {
        self.mutes
            .get(&character)
            .is_some_and(|mutes| mutes.iter().any(|mute| mute.stops(message_type, now)))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Every kind of line a player can write.
    const LINES: [i32; 7] = [
        ChatMessage::MESSAGE_TYPE_SAY,
        ChatMessage::MESSAGE_TYPE_YELL,
        ChatMessage::MESSAGE_TYPE_PARTY,
        ChatMessage::MESSAGE_TYPE_GUILD,
        ChatMessage::MESSAGE_TYPE_GLOBAL,
        ChatMessage::MESSAGE_TYPE_ALLIANCE,
        ChatMessage::MESSAGE_TYPE_WHISPER,
    ];

    #[test]
    fn a_mute_covers_every_channel_it_names() {
        assert_eq!(LINES, [1, 2, 4, 5, 8, 12, 6]);
        for line in LINES {
            let whisper = line == 6;
            assert!(MutedLines::All.covers(line), "{line}");
            assert_eq!(MutedLines::Whispers.covers(line), whisper, "{line}");
            assert_eq!(MutedLines::AllButWhispers.covers(line), !whisper, "{line}");
        }
    }

    #[test]
    fn a_mute_starts_and_ends_on_time() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mute = Mute {
            lines: MutedLines::All,
            from: Some(after(10)),
            until: Some(after(20)),
        };
        for (second, stops) in [(9, false), (10, true), (19, true), (20, false)] {
            assert_eq!(mute.stops(8, after(second)), stops, "{second}");
        }
        let forever = Mute {
            from: None,
            until: None,
            ..mute
        };
        assert!(forever.stops(8, start) && forever.stops(8, after(1_000_000)));
    }
}
