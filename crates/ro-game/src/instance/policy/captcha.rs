//! The captcha in the running instance (Phase 8 Task 20, [`crate::captcha`]): started by a GM, or by the
//! server itself every so many upgrades (K324, [`crate::upgrade::tally`]), answered by the client, ended by
//! its time.

use super::super::{Instance, LeaveReason};
use crate::captcha::{Answer, OpenCaptcha, judge};
use crate::gm::{GmRefusal, GmReply};
use crate::play_event::{PlayEvent, PlayEventKind};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::enums::ECaptchaType;
use ro_util::{AccountId, CharacterId};
use std::time::Instant;

/// A captcha of a player of this instance. The names stay with it for a player who leaves before the answer.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked {
    open: OpenCaptcha,
    account: AccountId,
    character: CharacterId,
}

impl Instance {
    /// A GM asks the player `id` for a captcha.
    pub(in crate::instance) fn gm_start_captcha(
        &mut self,
        id: PlayerId,
        kind: ECaptchaType,
    ) -> GmReply {
        let now = self.tick_at;
        if self.open_captcha(id).is_some() {
            return GmReply::Refused(GmRefusal::CaptchaOpen);
        }
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        // Its player may be away from the machine, which the assistant is for.
        if placed.helper_run.is_some() {
            return GmReply::Refused(GmRefusal::AssistantRuns);
        }
        self.ask_captcha(id, kind, now)
    }

    /// The upgrade captcha the player `id` owes after its upgrades (K324, [`crate::upgrade::tally`]): the
    /// server opens it itself, for a player whose own request is at hand. Whether it is open now: `false`
    /// while a captcha of another kind waits or for a player not joined.
    pub(in crate::instance) fn open_upgrade_captcha(&mut self, id: PlayerId) -> bool {
        let kind = ECaptchaType::UpgradeCount;
        if let Some(open) = self.open_captcha(id) {
            return open == kind;
        }
        let now = self.tick_at;
        let count = self
            .players
            .get(id)
            .map(|placed| placed.upgrade_tally.count());
        let opened = matches!(self.ask_captcha(id, kind, now), GmReply::Done);
        tracing::info!(?id, ?count, opened, "upgrade captcha after the upgrades");
        opened
    }

    /// Tells the client of the player `id` to open the captcha `kind` and waits for its answer.
    fn ask_captcha(&mut self, id: PlayerId, kind: ECaptchaType, now: Instant) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let (account, character) = (placed.player.account, placed.player.character);
        let Some(session) = self.udp_session_mut(id).filter(|s| s.is_joined()) else {
            return GmReply::Refused(GmRefusal::NotJoined);
        };
        session.ask_captcha(kind);
        self.policy.captchas.insert(
            id,
            Asked {
                open: OpenCaptcha {
                    kind,
                    opened_at: now,
                },
                account,
                character,
            },
        );
        GmReply::Done
    }

    /// The kind of the captcha the player `id` has to solve.
    pub(in crate::instance) fn open_captcha(&self, id: PlayerId) -> Option<ECaptchaType> {
        self.policy.captchas.get(id).map(|asked| asked.open.kind)
    }

    /// Apply phase: `Server_ResponseCpt`.
    pub(in crate::instance) fn on_captcha_answer(
        &mut self,
        id: PlayerId,
        kind: ECaptchaType,
        now: Instant,
    ) {
        let asked = self.policy.captchas.get(id).copied();
        match judge(asked.as_ref().map(|asked| &asked.open), kind, now) {
            Answer::Solved => {
                self.policy.captchas.remove(id);
                // The upgrade captcha starts the count of the upgrades again (K324).
                if kind == ECaptchaType::UpgradeCount
                    && let Some(placed) = self.players.get_mut(id)
                {
                    placed.upgrade_tally.solved();
                    if let Some(conn) = placed.conn.as_mut() {
                        conn.leave.upgrades_counted(placed.upgrade_tally.count());
                    }
                }
                if let Some(asked) = asked {
                    tracing::info!(character_id = asked.character.0, ?kind, "captcha solved");
                    self.note_captcha(&asked, PlayEventKind::CaptchaPassed(u8::from(kind)));
                }
            }
            Answer::Nothing(why) => {
                let character = self.players.get(id).map(|placed| placed.player.character);
                let violation = Violation {
                    kind: ViolationKind::ClientReport,
                    severity: Severity::Low,
                    context: ViolationContext {
                        character,
                        opcode: None,
                        detail: why,
                    },
                };
                violation.count(self.violations.counters());
            }
        }
    }

    /// Start of the apply phase: the captchas whose time is over, and those of players who left.
    pub(super) fn end_captchas(&mut self, now: Instant) {
        if self.policy.captchas.is_empty() {
            return;
        }
        let ended: Vec<(PlayerId, Asked)> = self
            .policy
            .captchas
            .iter()
            .filter(|(id, asked)| asked.open.is_over(now) || !self.players.contains_key(*id))
            .map(|(id, asked)| (id, *asked))
            .collect();
        for (id, asked) in ended {
            self.policy.captchas.remove(id);
            let kind = asked.open.kind;
            tracing::warn!(
                character_id = asked.character.0,
                ?kind,
                "captcha not solved"
            );
            self.note_captcha(&asked, PlayEventKind::CaptchaFailed(u8::from(kind)));
            if self.players.contains_key(id) {
                self.leave_or_wait(id, LeaveReason::Disconnected);
            }
        }
    }

    fn note_captcha(&self, asked: &Asked, what: PlayEventKind) {
        self.note_play(PlayEvent {
            account: asked.account,
            character: asked.character,
            what,
        });
    }
}
