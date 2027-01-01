//! The lines of the chat task (P9-411: moved from `chat/mod.rs`): the whisper block notes, a client's line
//! checked and routed, and its delivery as the s2c `chatMessage` built from the sender's identity.

use super::*;

impl ChatTask {
    /// `pmBlock`: the client keeps its whisper block list itself and hides blocked names' whispers
    /// (peer static RE, official session S3.8); the c2s event only notifies. The server keeps the
    /// character's last one and enforces nothing. The client sends it at login before its
    /// `ClientRegistration`: an unbound socket keeps it until it is bound.
    pub(super) fn pm_block(&mut self, sid: Sid, block: &PmBlock) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        let note = PmBlockNote::of(block);
        let Some(character) = entry.identity.as_ref().map(|i| i.character) else {
            tracing::debug!(service = SERVICE, %sid, "pmBlock kept until the socket is bound");
            entry.pending_pm_block = Some(note);
            return;
        };
        self.keep_pm_block(sid, character, note);
    }

    pub(super) fn keep_pm_block(&mut self, sid: Sid, character: i64, note: PmBlockNote) {
        tracing::debug!(
            service = SERVICE,
            %sid,
            character_id = character,
            with_action = note != PmBlockNote::Empty,
            "pmBlock kept"
        );
        self.pm_blocks.insert(character, note);
    }

    pub(super) fn message(&mut self, sid: Sid, message: ChatMessage, at: Instant) {
        let limits = self.settings.limits;
        let reports = &self.settings.reports;
        let Some(entry) = self.sockets.get_mut(&sid) else {
            tracing::debug!(service = SERVICE, %sid, "chat line dropped: the socket is gone");
            return;
        };
        let Some(identity) = entry.identity.clone() else {
            SocialViolation::Unbound.record(SERVICE, &sid, "chat line of an unbound socket");
            return;
        };
        let limiter = self
            .limiters
            .entry(identity.character)
            .or_insert_with(|| Limiter::new(&limits, at));
        if !limiter.take(&limits, at) {
            let warn = entry
                .flood_warned
                .is_none_or(|last| at.saturating_duration_since(last) >= FLOOD_WARN_INTERVAL);
            if warn {
                entry.flood_warned = Some(at);
                tracing::warn!(service = SERVICE, %sid, character_id = identity.character, "chat flood: lines over the rate refused");
            }
            SocialViolation::Flood.record_of(
                SERVICE,
                &sid,
                "over the rate",
                identity.character,
                reports,
            );
            return;
        }
        if let Err(problem) = check_text(&message.message, &limits) {
            SocialViolation::Malformed.record_of(
                SERVICE,
                &sid,
                problem.as_str(),
                identity.character,
                reports,
            );
            return;
        }
        if hearers::must_ask(message.message_type.get()) {
            self.queue_line(sid, message);
            return;
        }
        self.deliver_line(sid, &identity, &message, None);
    }

    pub(super) fn deliver_line(
        &mut self,
        sid: Sid,
        identity: &ChatIdentity,
        message: &ChatMessage,
        hearers: Option<&[i64]>,
    ) {
        let message_type = message.message_type.get();
        if self.is_muted(identity.character, message_type, Instant::now()) {
            tracing::debug!(
                service = SERVICE,
                %sid,
                character_id = identity.character,
                message_type,
                "chat line of a muted player dropped"
            );
            let is_whisper = message_type == ChatMessage::MESSAGE_TYPE_WHISPER;
            self.settings
                .directory
                .tell_muted(identity.character, is_whisper);
            return;
        }
        let online = self.online();
        let Some(sender) = online.iter().find(|o| o.character == identity.character) else {
            tracing::debug!(
                service = SERVICE,
                %sid,
                character_id = identity.character,
                message_type,
                "chat line not delivered: the sender is not online"
            );
            return;
        };
        match route(sender, message, &online, hearers) {
            Route::Deliver(targets) => {
                // P11-100: in the castle war's room the lines of the place go without a name.
                let nameless = hides_the_name(message_type)
                    && self.settings.directory.is_nameless(sender.instance);
                let out = outgoing(identity, message_type, &message.message, nameless);
                // Say, Whisper and Party keep their recipient ids in the log; the others reach many
                // sockets and log counts only (rate-safe), and nothing is collected unless debug
                // logging is on. A Say line's ids are bounded by the players in range of the
                // sender, which in a crowd (a town square, an event) makes a long debug line.
                let debug = tracing::enabled!(tracing::Level::DEBUG);
                let counts_only = matches!(
                    message_type,
                    ChatMessage::MESSAGE_TYPE_YELL
                        | ChatMessage::MESSAGE_TYPE_GLOBAL
                        | ChatMessage::MESSAGE_TYPE_GUILD
                        | ChatMessage::MESSAGE_TYPE_ALLIANCE
                );
                let mut sockets = 0_usize;
                let mut sent = Vec::new();
                for target in &targets {
                    if let Some((target_sid, entry)) = self
                        .by_character
                        .get(target)
                        .and_then(|sid| self.sockets.get(sid).map(|entry| (sid, entry)))
                    {
                        sio::emit(
                            &entry.tap,
                            &entry.socket,
                            SERVICE,
                            ChatMessageOut::EVENT,
                            &out,
                        );
                        sockets = sockets.saturating_add(1);
                        if debug && !counts_only {
                            sent.push(target_sid.to_string());
                        }
                    }
                }
                if counts_only {
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        character_id = identity.character,
                        message_type,
                        recipients = targets.len(),
                        sockets,
                        "chat line delivered"
                    );
                } else {
                    // The resolved recipients (character ids, the sender's own echo included) and
                    // the sockets that got the line (E2E round 3: the whisper target).
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        character_id = identity.character,
                        message_type,
                        recipients = ?targets,
                        sockets = ?sent,
                        "chat line delivered"
                    );
                }
            }
            Route::Undelivered(reason) => {
                tracing::debug!(service = SERVICE, %sid, message_type, reason, "chat line not delivered");
            }
            Route::NotOnline => {
                // The client shows its own whisper itself, so without a word the sender would think
                // that it arrived (official: `Player is not online`).
                tracing::debug!(service = SERVICE, %sid, message_type, reason = "unknown or offline player id", "chat line not delivered");
                self.settings.directory.tell_not_online(identity.character);
            }
            Route::Malformed(reason) => SocialViolation::Malformed.record_of(
                SERVICE,
                &sid,
                reason,
                identity.character,
                &self.settings.reports,
            ),
            Route::Unexpected => SocialViolation::UnexpectedType.record_of(
                SERVICE,
                &sid,
                "message type not taken",
                identity.character,
                &self.settings.reports,
            ),
        }
    }

    /// Every bound socket as the router sees it.
    pub(super) fn online(&self) -> Vec<Online> {
        self.by_character
            .iter()
            .filter_map(|(character, sid)| {
                let entry = self.sockets.get(sid)?;
                let identity = entry.identity.as_ref()?;
                Some(Online {
                    character: *character,
                    instance: identity.instance,
                })
            })
            .collect()
    }
}

/// Whether a line of `message_type` from a nameless place goes out without the sender's name (P11-100): the lines of
/// the place, Say and Yell (`guessed`: RE 195fdbf56 says the server blanks the name in the castle war, not of which
/// channels; a party, clan, alliance or global line and a whisper keep it).
pub(super) fn hides_the_name(message_type: i32) -> bool {
    matches!(
        message_type,
        ChatMessage::MESSAGE_TYPE_SAY | ChatMessage::MESSAGE_TYPE_YELL
    )
}

/// The s2c `chatMessage` of a line of `sender` (identity from World, R-08; `address` 127.0.0.1,
/// K121 U-3). A `nameless` line carries an empty `PlayerName`, which the client shows as it is (P11-100, RE 195fdbf56:
/// the chat widget has no name suppression of its own); its id and everything else stay (`guessed`).
pub(super) fn outgoing(
    sender: &ChatIdentity,
    message_type: i32,
    text: &str,
    nameless: bool,
) -> ChatMessageOut {
    let channel_id = if message_type == ChatMessage::MESSAGE_TYPE_GUILD {
        sender.clan_id.to_string()
    } else {
        NO_CHANNEL.to_owned()
    };
    let is_gm = if sender.is_gm {
        ChatMessageOut::IS_GM_GAME_MASTER
    } else {
        ChatMessageOut::IS_GM_PLAYER
    };
    let name = if nameless {
        String::new()
    } else {
        sender.name.clone()
    };
    ChatMessageOut::new(
        sender.character.to_string(),
        name,
        sender.nation,
        channel_id,
        is_gm,
        message_type,
        text.to_owned(),
    )
}

/// `channelId` of every line but Guild chat (R-08).
const NO_CHANNEL: &str = "0";
