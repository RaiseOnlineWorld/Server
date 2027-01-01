//! The captcha in the running instance (Phase 8 Task 20, [`crate::captcha`]): started by a GM, or by the
//! server itself every so many upgrades (K324, [`crate::upgrade::tally`]), when enough players report the
//! same one, and after a stretch of play (K363, P9-450); answered by the client, ended by its time. One that
//! is not solved is a detected macro: the Z key is blocked and the upgrades are refused for the stay. The
//! server's own macro captchas wait while the player fishes, crafts or keeps its stall, and never come in
//! Death Valley (patch notes 1.3.0 and 6.0.0, [`crate::captcha::server_may_ask`]).

use super::super::Instance;
use crate::captcha::{Answer, Occupation, OpenCaptcha, judge, random_due, server_may_ask};
use crate::gm::{GmRefusal, GmReply};
use crate::play_event::{PlayEvent, PlayEventKind};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::enums::{ECaptchaType, PlayerResHpType};
use ro_util::{AccountId, CharacterId};
use std::time::{Duration, Instant};

/// The line a watching GM reads when the watched player fails its captcha (ours, guessed).
const WATCHED_MACRO: &str = "A player you watch did not solve the macro check.";

/// Which record tells the client to open its captcha window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Window {
    /// The controller's records (`Client_ForceCaptchaReason`, `ClientForceUpgradeCaptcha`,
    /// `OnClientRandomMacroCaptcha`).
    Controller,
    /// The pawn's `ClientRandomMacroCaptcha()` (kind 5 only).
    Pawn,
}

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
        self.ask_captcha_by(id, kind, now, Window::Controller)
    }

    /// [`Self::ask_captcha`] through the record `window` names.
    fn ask_captcha_by(
        &mut self,
        id: PlayerId,
        kind: ECaptchaType,
        now: Instant,
        window: Window,
    ) -> GmReply {
        let Some(placed) = self.players.get(id) else {
            return GmReply::NotHere;
        };
        let (account, character) = (placed.player.account, placed.player.character);
        let Some(session) = self.udp_session_mut(id).filter(|s| s.is_joined()) else {
            return GmReply::Refused(GmRefusal::NotJoined);
        };
        match window {
            Window::Controller => session.ask_captcha(kind),
            Window::Pawn => session.ask_random_check(),
        }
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

    /// The captcha `open` that the client of the player `id` opened by itself (the macro-report captcha after
    /// the reports, P9-450): the server waits for its answer as for one it asked for. Whether it waits now:
    /// `false` for a player not here.
    pub(in crate::instance) fn expect_captcha(&mut self, id: PlayerId, open: OpenCaptcha) -> bool {
        let Some(placed) = self.players.get(id) else {
            return false;
        };
        let (account, character) = (placed.player.account, placed.player.character);
        self.policy.captchas.insert(
            id,
            Asked {
                open,
                account,
                character,
            },
        );
        true
    }

    /// The kind of the captcha the player `id` has to solve.
    pub(in crate::instance) fn open_captcha(&self, id: PlayerId) -> Option<ECaptchaType> {
        self.policy.captchas.get(id).map(|asked| asked.open.kind)
    }

    /// The player `id` leaves with its captcha open (G-P8-60): the captcha is taken out unjudged, so it is not
    /// noted as failed, and goes with the player to its next entry. Apply phase only.
    pub(in crate::instance) fn take_open_captcha(&mut self, id: PlayerId) -> Option<ECaptchaType> {
        self.policy.captchas.remove(id).map(|asked| asked.open.kind)
    }

    /// Start of the apply phase: the captchas the players owe from an earlier stay (G-P8-60), asked again with a
    /// new deadline once the client has joined; not while another captcha waits or the assistant plays for it.
    pub(super) fn ask_owed_captchas(&mut self, now: Instant) {
        let owing: Vec<(PlayerId, ECaptchaType)> = self
            .players
            .iter()
            .filter_map(|(id, placed)| placed.captcha_owed.map(|kind| (id, kind)))
            .collect();
        for (id, kind) in owing {
            if self.open_captcha(id).is_some() || self.helper_runs(id) {
                continue;
            }
            if !self
                .udp_session(id)
                .is_some_and(|session| session.is_joined())
            {
                continue;
            }
            if matches!(self.ask_captcha(id, kind, now), GmReply::Done) {
                if let Some(placed) = self.players.get_mut(id) {
                    placed.captcha_owed = None;
                }
                tracing::info!(
                    ?id,
                    ?kind,
                    "a captcha owed from an earlier stay is asked again"
                );
            }
        }
    }

    /// Apply phase: `Server_ResponseCpt`.
    ///
    /// **Protocol limit (K404 (8), P9-600):** the record carries no answer, only the captcha's kind, so the
    /// server cannot prove that a person solved it; a bot that answers at once passes. No timing floor is
    /// applied (the user's decision); the server's own rate limits stay the control.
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
                self.detect_macro(id, asked.character);
            }
        }
    }

    /// A captcha of the player `id` went unsolved (K363, P9-450): its Z key is blocked (`ClientZblock`, once
    /// a stay) and its upgrades are refused until it leaves; it stays in the game.
    fn detect_macro(&mut self, id: PlayerId, character: CharacterId) {
        if self.policy.macro_detected.insert(id, ()).is_some() {
            return;
        }
        tracing::warn!(
            character_id = character.0,
            "macro detected: the Z key is blocked and the upgrades are refused for the stay"
        );
        if let Some(session) = self.udp_session_mut(id).filter(|s| s.is_joined()) {
            session.block_z_key();
        }
        // The GM who watches the player hears of it (K368, P9-452; how the official GM is told is not known).
        let watcher = self
            .policy
            .spied_by
            .get(id)
            .and_then(|gm| self.player_id(*gm));
        if let Some(gm) = watcher {
            self.service_line(gm, WATCHED_MACRO, false);
        }
    }

    /// `/spy` (K368, P9-452): arms the macro watch of the player `id` for the GM `gm`, `ClientSpyMod(GMID)` with
    /// the GM's character id (which id the client stores is guessed), or ends a running one, `ClientSpyMod(0)`:
    /// the client's handler toggles.
    pub(in crate::instance) fn gm_spy(&mut self, id: PlayerId, gm: CharacterId) -> GmReply {
        let ending = self.policy.spied_by.remove(id).is_some();
        let told = if ending {
            0
        } else {
            // The client stores an `int32`; a character id beyond it (never seen) cannot be told.
            let Ok(told) = i32::try_from(gm.0) else {
                tracing::error!(
                    character_id = gm.0,
                    "a GM's id beyond the client's int32: no watch"
                );
                return GmReply::NotHere;
            };
            self.policy.spied_by.insert(id, gm);
            told
        };
        match self.udp_session_mut(id).filter(|s| s.is_joined()) {
            Some(session) => {
                session.spy(told);
                GmReply::Done
            }
            None => {
                self.policy.spied_by.remove(id);
                GmReply::Refused(GmRefusal::NotJoined)
            }
        }
    }

    /// The GM who watches the player `id` (`/spy`, K368, P9-452).
    pub fn spied_by(&self, id: PlayerId) -> Option<CharacterId> {
        self.policy.spied_by.get(id).copied()
    }

    /// Whether a captcha of the player `id` went unsolved in this stay (K363, P9-450).
    pub fn macro_detected(&self, id: PlayerId) -> bool {
        self.policy.macro_detected.contains_key(id)
    }

    /// Whether the server may ask the player `id` for a macro captcha of its own now (K401 (3), P9-450): not when
    /// a development server turned them off, nor while the player fishes, crafts or keeps its stall, nor in Death
    /// Valley (patch notes 1.3.0 and 6.0.0, [`server_may_ask`]). The client opens its macro-report captcha by
    /// itself once it holds enough reports, so for that kind this decides whether a report is passed on at all.
    pub(in crate::instance) fn server_may_ask_now(&self, id: PlayerId, kind: ECaptchaType) -> bool {
        if self.macro_captchas_off {
            return false;
        }
        if !server_may_ask(self.def.zone, self.occupation(id)) {
            tracing::debug!(
                ?id,
                ?kind,
                "the server's captcha waits: busy player or Death Valley"
            );
            return false;
        }
        true
    }

    /// The server's own check of the keys for the player `id` (P9-450): not while another captcha waits or its
    /// assistant plays for it, nor when [`Self::server_may_ask_now`] holds it back; whether it was opened. Told
    /// through the pawn's `ClientRandomMacroCaptcha()` (K403 (1), matrix-86 #36: it opens the same
    /// MacroProtection window of kind 5 as the controller's `OnClientRandomMacroCaptcha`, which a GM's captcha of
    /// that kind keeps). Which of the two twins the official server sends is not known; the split is `guessed`.
    fn random_check(&mut self, id: PlayerId) -> bool {
        if self.open_captcha(id).is_some()
            || self.helper_runs(id)
            || !self.server_may_ask_now(id, ECaptchaType::KeyPressDetection)
        {
            return false;
        }
        let now = self.tick_at;
        matches!(
            self.ask_captcha_by(id, ECaptchaType::KeyPressDetection, now, Window::Pawn),
            GmReply::Done
        )
    }

    /// What the player `id` is doing that holds the server's own macro captcha back (patch notes 1.3.0): it
    /// fishes (the fishing stance), a craft of its runs (`Server_CraftingStart` without its end), or its
    /// stall is open.
    fn occupation(&self, id: PlayerId) -> Option<Occupation> {
        let player = &self.players.get(id)?.player;
        if player.activity.posture == PlayerResHpType::PlayerUserIsFish {
            Some(Occupation::Fishing)
        } else if player.professions.started_at().is_some() {
            Some(Occupation::Crafting)
        } else if self.stall_lines(id).is_some() {
            Some(Occupation::Merchant)
        } else {
            None
        }
    }

    /// Start of the apply phase: the check of the keys of every joined player whose stretch of play is over
    /// (`OnClientRandomMacroCaptcha`, K363, P9-450). Only where the server wiring switched it on.
    pub(super) fn check_keys(&mut self, now: Instant) {
        let Some(every) = self.random_captcha_every else {
            return;
        };
        self.policy
            .keys_checked
            .retain(|id, _| self.players.contains_key(id));
        let ids: Vec<PlayerId> = self.players.keys().collect();
        for id in ids {
            let Some(since) = self.policy.keys_checked.get(id).copied() else {
                // A new player: its stretch starts at its first tick here.
                self.policy.keys_checked.insert(id, now);
                continue;
            };
            if !random_due(since, now, every) {
                continue;
            }
            if self.random_check(id) {
                tracing::info!(?id, "check of the keys after a stretch of play");
            }
            // Asked or not (another captcha, the assistant, not joined): the next stretch starts now.
            self.policy.keys_checked.insert(id, now);
        }
    }

    /// Turns the server's own macro captchas (the check of the keys, the macro-report captcha) off or on: off
    /// only on a development server for live RE sessions (K401 (3); the configuration refuses it in
    /// production). A GM's captcha and the upgrade captcha are not touched. Before the instance runs.
    pub fn set_macro_captchas_off(&mut self, off: bool) {
        self.macro_captchas_off = off;
    }

    /// After how many gathered materials the gathering captcha comes (official guide F 17072,
    /// [`crate::captcha::GATHERED_FOR_CAPTCHA`]); 0: never. Before the instance runs.
    pub fn set_gathering_captcha_every(&mut self, every: u32) {
        self.gathering_captcha_every = every;
    }

    /// A gathering turn of the player `id` gave a material (official guide F 17072: the captcha after 50
    /// gathered materials, 60 s to answer). The material that reaches the count asks for the gathering captcha
    /// (`ECaptchaType::PossesNativeObjects`) and starts the count again; not while another captcha waits, while
    /// the assistant plays for it (patch notes 3.0.1), nor where [`Self::server_may_ask_now`] holds the server's
    /// own captchas back (Death Valley, patch notes 6.0.0): the next material asks again. Whether it was asked.
    pub(in crate::instance) fn gathered_for_captcha(&mut self, id: PlayerId) -> bool {
        let every = self.gathering_captcha_every;
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let memory = &mut placed.gathering;
        memory.gathered_since_captcha = memory.gathered_since_captcha.saturating_add(1);
        if every == 0 || memory.gathered_since_captcha < every {
            return false;
        }
        let kind = ECaptchaType::PossesNativeObjects;
        if self.open_captcha(id).is_some()
            || self.helper_runs(id)
            || !self.server_may_ask_now(id, kind)
        {
            return false;
        }
        let now = self.tick_at;
        if !matches!(self.ask_captcha(id, kind, now), GmReply::Done) {
            return false;
        }
        if let Some(placed) = self.players.get_mut(id) {
            placed.gathering.gathered_since_captcha = 0;
        }
        tracing::info!(?id, every, "gathering captcha after the gathered materials");
        true
    }

    /// The stretch of play after which the check of the keys comes (P9-450, [`crate::captcha::RANDOM_EVERY`]);
    /// `None`: never. Before the instance runs.
    pub fn set_random_captcha_every(&mut self, every: Option<Duration>) {
        self.random_captcha_every = every;
    }

    fn note_captcha(&self, asked: &Asked, what: PlayEventKind) {
        self.note_play(PlayEvent {
            account: asked.account,
            character: asked.character,
            what,
        });
    }
}
