//! The lines whose hearers only the game knows (Phase 6 Task 5): a Say (who sees the speaker) and the
//! party, clan and alliance lines (the members, wherever they play). The chat task asks for each line and
//! keeps no copy of any group: what a copy missed, a removed member would still hear.
//!
//! **A line and a kick in the same moment.** World or the clans' owner answers from its state. Whoever was
//! removed before the answer is not in it, as a hearer or as the speaker; a line answered before the
//! removal was spoken before it. No third case exists.
//!
//! **Order.** One ask of a socket runs at a time and the others wait behind it, so a player's Say and group
//! lines keep their order. A Yell, Global or whisper asks nothing and may pass them.
//!
//! **When the speaker leaves the zone meanwhile** its binding has ended by the time the answer comes, and
//! the line goes nowhere: a player who was thrown out says no last word. For the same reason a line never
//! reaches the chat under the name of the next character of the socket.

use std::time::Duration;

use futures::future::BoxFuture;
use ro_protocol::socketio::ChatMessage;
use socketioxide::socket::Sid;

use super::binding::{ChatDirectory, ChatIdentity, ChatScope};
use super::route::irp_too_long;
use super::{ChatTask, SERVICE};
use crate::violation::SocialViolation;

/// Lines of one socket that may wait to ask for their hearers. Ours; the chat limits already bound how
/// fast they come.
const MAX_PENDING_LINES: usize = 8;

/// The answer to a line's ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hearers {
    /// The characters that may hear it; `None` when that is not known or the speaker is in no such group.
    pub characters: Option<Vec<i64>>,
    /// The speaker's clan, for a clan line.
    pub clan: Option<i64>,
}

/// The group a line of `message_type` goes to.
fn scope(message_type: i32) -> Option<ChatScope> {
    match message_type {
        ChatMessage::MESSAGE_TYPE_PARTY => Some(ChatScope::Party),
        ChatMessage::MESSAGE_TYPE_GUILD => Some(ChatScope::Clan),
        ChatMessage::MESSAGE_TYPE_ALLIANCE => Some(ChatScope::Alliance),
        _ => None,
    }
}

/// Whether a line of `message_type` must ask who hears it.
pub(super) fn must_ask(message_type: i32) -> bool {
    message_type == ChatMessage::MESSAGE_TYPE_SAY || scope(message_type).is_some()
}

/// Asks who hears `line` of `speaker`; an ask that takes longer than `timeout` is not known.
pub(super) fn ask(
    directory: &dyn ChatDirectory,
    speaker: i64,
    line: &ChatMessage,
    timeout: Duration,
) -> BoxFuture<'static, Hearers> {
    let Some(scope) = scope(line.message_type.get()) else {
        let ask = directory.in_range(speaker);
        return Box::pin(async move {
            Hearers {
                characters: tokio::time::timeout(timeout, ask).await.ok().flatten(),
                clan: None,
            }
        });
    };
    let ask = directory.group(speaker, scope);
    Box::pin(async move {
        let group = tokio::time::timeout(timeout, ask).await.ok().flatten();
        Hearers {
            clan: group
                .as_ref()
                .filter(|_| scope == ChatScope::Clan)
                .map(|group| group.id),
            characters: group.map(|group| group.members),
        }
    })
}

impl ChatTask {
    /// Puts a line that must ask behind the socket's earlier ones.
    pub(super) fn queue_line(&mut self, sid: Sid, line: ChatMessage) {
        let reports = &self.settings.reports;
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        // A violation of a bound socket goes to the server too (P9-288).
        let record = |violation: SocialViolation, detail: &'static str| match &entry.identity {
            Some(identity) => {
                violation.record_of(SERVICE, &sid, detail, identity.character, reports);
            }
            None => violation.record(SERVICE, &sid, detail),
        };
        if irp_too_long(&line) {
            record(SocialViolation::Malformed, "too many IRP entries");
            return;
        }
        if entry.pending_lines.len() >= MAX_PENDING_LINES {
            record(SocialViolation::Flood, "lines waiting for their hearers");
            return;
        }
        entry.pending_lines.push_back(line);
        self.pump(sid);
    }

    /// The answer of a line's ask. The socket still speaks for who wrote the line, or for nobody: a
    /// binding is only made by a lookup, which waits for this answer.
    pub(super) fn line_ready(&mut self, sid: Sid, line: &ChatMessage, hearers: Hearers) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        entry.asking = false;
        if let Some(identity) = entry.identity.as_mut() {
            if let Some(clan) = hearers.clan {
                identity.clan_id = clan;
            }
            let identity = identity.clone();
            if hearers.characters.is_none() && scope(line.message_type.get()).is_none() {
                tracing::debug!(service = SERVICE, %sid, "in-range set unknown, the Say line reaches the sender only");
            }
            self.deliver_line(sid, &identity, line, hearers.characters.as_deref());
        } else {
            tracing::debug!(service = SERVICE, %sid, "chat line dropped: its speaker left meanwhile");
        }
        self.pump(sid);
    }

    /// Asks what the directory says now of `character`, whose bound socket was announced again: its name,
    /// nation or authority may have changed.
    pub(super) fn refresh(&self, character: i64) {
        let Some(tx) = self.tx.upgrade() else {
            return;
        };
        let ask = self.settings.directory.character_identity(character);
        tokio::spawn(async move {
            if let Ok(Some(identity)) = tokio::time::timeout(super::DIRECTORY_TIMEOUT, ask).await {
                super::deliver(&tx, super::Command::Refreshed(identity)).await;
            }
        });
    }

    /// The bound socket of the character speaks with the new name from now on. Where it plays comes from
    /// World's presence updates alone, which this answer may be older than.
    pub(super) fn refreshed(&mut self, now: ChatIdentity) {
        let bound = self
            .by_character
            .get(&now.character)
            .and_then(|sid| self.sockets.get_mut(sid))
            .and_then(|entry| entry.identity.as_mut());
        if let Some(identity) = bound {
            *identity = ChatIdentity {
                zone_number: identity.zone_number,
                instance: identity.instance,
                transfer_to: identity.transfer_to,
                ..now
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use ro_protocol::sio::IntegralNumber;

    use super::super::binding::{ChatGroup, ChatHandshake};
    use super::super::identity::IdentityKey;
    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// Answers every ask with `[1, 2]`, or never.
    struct Answers {
        never: bool,
    }

    impl Answers {
        fn give<T: Send + 'static>(&self, answer: T) -> BoxFuture<'static, T> {
            if self.never {
                Box::pin(std::future::pending())
            } else {
                Box::pin(std::future::ready(answer))
            }
        }
    }

    impl ChatDirectory for Answers {
        fn candidates(
            &self,
            _handshake: &ChatHandshake,
        ) -> BoxFuture<'static, Option<Vec<ChatIdentity>>> {
            self.give(Some(Vec::new()))
        }

        fn character_identity(&self, _character: i64) -> BoxFuture<'static, Option<ChatIdentity>> {
            self.give(None)
        }

        fn in_range(&self, _character: i64) -> BoxFuture<'static, Option<Vec<i64>>> {
            self.give(Some(vec![1, 2]))
        }

        fn group(
            &self,
            _character: i64,
            _scope: ChatScope,
        ) -> BoxFuture<'static, Option<ChatGroup>> {
            self.give(Some(ChatGroup {
                id: 9,
                members: vec![1, 2],
            }))
        }

        fn tell_not_online(&self, _character: i64) {}

        fn tell_muted(&self, _character: i64, _is_whisper: bool) {}

        fn identity_key(&self) -> Option<&IdentityKey> {
            None
        }
    }

    fn line(message_type: i32) -> ChatMessage {
        ChatMessage {
            irp: Vec::new(),
            message: "hi".to_owned(),
            message_type: IntegralNumber(message_type),
            rmp: None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_ask_answers_within_its_time_or_knows_nobody() {
        for (message_type, clan) in [(1, None), (4, None), (5, Some(9)), (12, None)] {
            assert!(must_ask(message_type), "{message_type}");
            let asked = line(message_type);
            let answered = ask(&Answers { never: false }, 1, &asked, TIMEOUT).await;
            let expected = Hearers {
                characters: Some(vec![1, 2]),
                clan,
            };
            assert_eq!(answered, expected, "{message_type}");
            let nobody = Hearers {
                characters: None,
                clan: None,
            };
            let lost = ask(&Answers { never: true }, 1, &asked, TIMEOUT).await;
            assert_eq!(lost, nobody, "{message_type}");
        }
        for message_type in [0, 2, 3, 6, 7, 8] {
            assert!(!must_ask(message_type), "{message_type}");
        }
    }
}
