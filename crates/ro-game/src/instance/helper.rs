//! The player helper in the instance (plan Phase 4 Task 33, [`crate::helper`]; apply phase): the start and
//! the stop, the time a running helper spends, the item that adds time, what the other players see, and
//! the official rules that stop it ([`crate::helper::rules`], P9-185).

use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_protocol::TcpMessage;
use ro_protocol::enums::FmmoPlayerHelperStartMode as Mode;

use super::Instance;
use crate::effect::Effect;
use crate::helper::item::{self, UseRefusal, refusal_text};
use crate::helper::{
    HelperCall, HelperRefusal, HelperRpc, HelperRun, free_time_s, premium_allows, rules,
};
use crate::item::TxnNotice;
use crate::progression::PawnTarget;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

/// The text of an answer that needs none: the client shows its own "Start Player AI" or "Stop Player AI".
const CLIENT_TEXT: &str = "";

impl Instance {
    /// A request of the client's helper between ticks, as if the client of `id` sent it. Test support
    /// only: production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn helper_request(&mut self, id: PlayerId, request: HelperRpc) {
        self.on_helper_rpc(id, request);
    }

    /// Whether the helper of `id` runs.
    pub fn helper_runs(&self, id: PlayerId) -> bool {
        self.players.get(id).is_some_and(|p| p.helper_run.is_some())
    }

    /// Compute: the running helpers with a whole second to count.
    pub(super) fn compute_helpers(&self, now: Instant, out: &mut Vec<Effect>) {
        for (id, placed) in &self.players {
            if placed.helper_run.is_some_and(|run| run.due(now) > 0) {
                out.push(Effect::HelperRan { player: id });
            }
        }
    }

    /// Apply phase: one request of the client's helper.
    pub(super) fn on_helper_rpc(&mut self, id: PlayerId, request: HelperRpc) {
        match request {
            HelperRpc::Start(true) => self.start_requested(id),
            HelperRpc::Start(false) => self.stop_requested(id),
            HelperRpc::Status => {
                let tick = self.ticks;
                let Some(placed) = self.players.get_mut(id) else {
                    return;
                };
                if placed.helper_pace.first_status(tick) {
                    placed.helper_pace.status_due = true;
                    self.count_helper_time(id);
                } else {
                    self.helper_flood(id);
                }
            }
            HelperRpc::PartyTarget { net_guid } => self.helper_party_target(id, net_guid),
            HelperRpc::UseItem(slot) => self.use_helper_item(id, slot),
            HelperRpc::TownForce => self.helper_town_force(id),
        }
    }

    /// `TownForce` of the client's assistant (K385 section F): the town return of c2s 0x05/0x01, through the
    /// same dispatch (`inbound::dispatch_tcp` with `InboundTcp::TownReturn`): the dead player's drop, the
    /// freeze, the punishment, the health and the re-use and damage windows refuse it as they refuse the town
    /// button, so it gives nothing the button does not (controller ruling of 2026-12-27, `guessed`).
    fn helper_town_force(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let mut out = Vec::new();
        if let Some(placed) = self.players.get(id) {
            super::inbound::dispatch_tcp(
                self,
                id,
                placed,
                super::inbound::InboundTcp::TownReturn,
                now,
                &mut out,
            );
        }
        for effect in out {
            self.apply_effect(effect);
        }
    }

    /// A start of the client: judged where it is the first start or stop of its tick; any other counts
    /// as a flood and is answered with the state as it is. A start of a running helper is answered with
    /// its state. Any other needs [`rules::SWITCH_COOLDOWN`] after the client's last start or stop
    /// (PN 5.0.4); within it the client is told why, which is no violation: the client has no cooldown of
    /// its own (P9-185).
    fn start_requested(&mut self, id: PlayerId) {
        let (tick, now) = (self.ticks, self.tick_at);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let runs = placed.helper_run.is_some();
        let pace = &mut placed.helper_pace;
        if !pace.first_answer(tick) {
            pace.answer.get_or_insert(CLIENT_TEXT);
            self.helper_flood(id);
        } else if !runs && !pace.may_switch(now) {
            tracing::debug!(player = ?id, "player helper start within the cooldown refused");
            pace.answer = Some(HelperRefusal::Cooldown.text());
        } else {
            self.start_helper(id);
            if !runs
                && let Some(placed) = self.players.get_mut(id)
                && placed.helper_run.is_some()
            {
                placed.helper_pace.switched(now);
            }
        }
    }

    /// A stop of the client ends a running helper where it is the first start or stop of its tick and
    /// [`rules::SWITCH_COOLDOWN`] passed since the client's last start or stop (PN 5.0.4); within the
    /// cooldown the helper runs on and the client is told why. A stop of a helper that does not run is
    /// answered with the state. A stop repeated in its tick counts as a flood.
    fn stop_requested(&mut self, id: PlayerId) {
        let (tick, now) = (self.ticks, self.tick_at);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let runs = placed.helper_run.is_some();
        let pace = &mut placed.helper_pace;
        if !pace.first_answer(tick) {
            pace.answer.get_or_insert(CLIENT_TEXT);
            self.helper_flood(id);
        } else if !runs {
            pace.answer.get_or_insert(CLIENT_TEXT);
        } else if !pace.may_switch(now) {
            tracing::debug!(player = ?id, "player helper stop within the cooldown refused");
            pace.answer = Some(HelperRefusal::Cooldown.text());
        } else {
            pace.switched(now);
            self.count_helper_time(id);
            self.set_helper(id, false, CLIENT_TEXT);
        }
    }

    /// Apply: the player `id` lost health to `from` and has `hp` of `max_hp` left. A hit the official
    /// rules name stops its running helper ([`rules::stop_on_hit`]: below half the health on a PvP map,
    /// damage of the other nation in Death Valley); the client reads why in s2c 0x83 at the end of the
    /// apply phase. A stop of the server does not hold the client's next start back.
    pub(super) fn helper_struck(
        &mut self,
        id: PlayerId,
        from: Option<UnitRef>,
        hp: i32,
        max_hp: i32,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.helper_run.is_none() {
            return;
        }
        let attacker = match from {
            Some(UnitRef::Player(by)) if by != id => {
                self.players.get(by).map(|other| other.player.nation)
            }
            _ => None,
        };
        let pvp_map = self
            .session
            .content
            .zones
            .definition(self.def.zone)
            .is_some_and(rules::is_pvp_map);
        let hit = rules::Hit {
            zone: self.def.zone,
            pvp_map,
            own: placed.player.nation,
            attacker,
            hp,
            max_hp,
        };
        if let Some(stop) = rules::stop_on_hit(&hit) {
            tracing::debug!(player = ?id, ?stop, "player helper stopped by a hit");
            self.count_helper_time(id);
            self.refuse_helper(id, stop);
        }
    }

    /// Apply: the player `id` was sent to town (WP-5.9; mini update F 14968, 2022-09-27): its running helper
    /// stops, and the client reads why in s2c 0x83 at the end of the apply phase.
    pub(super) fn helper_sent_to_town(&mut self, id: PlayerId) {
        if self
            .players
            .get(id)
            .is_none_or(|placed| placed.helper_run.is_none())
        {
            return;
        }
        tracing::debug!(player = ?id, "player helper stopped by a town return");
        self.count_helper_time(id);
        self.refuse_helper(id, HelperRefusal::SentToTown);
    }

    /// Counts a helper request that came too fast.
    fn helper_flood(&mut self, id: PlayerId) {
        self.helper_violation(
            id,
            ViolationKind::FloodRate,
            "player helper requests too fast",
        );
    }

    /// Records a violation of a helper request.
    fn helper_violation(&mut self, id: PlayerId, kind: ViolationKind, detail: &'static str) {
        self.record_client_violation(id, kind, Severity::Low, detail);
    }

    /// `StartHelperServer(true)`. A start of a running helper is answered with its state.
    fn start_helper(&mut self, id: PlayerId) {
        self.count_helper_time(id);
        self.enter_helper_period(id);
        match self.helper_refusal(id) {
            Some(refusal) => {
                tracing::debug!(player = ?id, ?refusal, "player helper refused");
                self.refuse_helper(id, refusal);
            }
            None => {
                self.set_helper(id, true, CLIENT_TEXT);
                if let Some(stop) = self.helper_zone_stop() {
                    self.stop_at_once(id, stop);
                }
            }
        }
    }

    /// Why a start in this instance's zone is taken and stopped at once ([`rules::stops_at_once`]: a dungeon).
    fn helper_zone_stop(&self) -> Option<HelperRefusal> {
        self.session
            .content
            .zones
            .definition(self.def.zone)
            .and_then(rules::stops_at_once)
    }

    /// K409 (3): the helper of `id`, just started, is stopped at once, as the official server does in a
    /// dungeon: the start's answer (s2c 0x83 start true) and `ChangePlayerHelper(true)` go out now, the stop's
    /// (0x83 start false with the refusal's text, `ChangePlayerHelper(false)`) at the end of the apply phase. A
    /// stop of the server: it does not hold the client's next start back.
    fn stop_at_once(&mut self, id: PlayerId, stop: HelperRefusal) {
        tracing::debug!(player = ?id, ?stop, "player helper started and stopped at once");
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let text = placed.helper_pace.answer.take().unwrap_or(CLIENT_TEXT);
        let told = std::mem::replace(&mut placed.helper_pace.told, true);
        self.answer_helper(id, text);
        if !told {
            self.tell_helper_flag(id, true);
        }
        self.refuse_helper(id, stop);
    }

    /// Why the helper of `id` may not run now, in the order of the checks.
    fn helper_refusal(&self, id: PlayerId) -> Option<HelperRefusal> {
        let player = &self.players.get(id)?.player;
        if !premium_allows(&player.premiums) {
            Some(HelperRefusal::NoPremium)
        } else if !self.helper_channel() {
            Some(HelperRefusal::Channel)
        } else if player.helper.mode().is_none() {
            Some(HelperRefusal::NoTime)
        } else if self.helper_in_the_centre(player.unit.position) {
            Some(HelperRefusal::CentreZone)
        } else {
            None
        }
    }

    /// Whether a start at `at` is in the Death Valley centre (P11-020, K421 (2)): within the guessed radius of a
    /// point of this instance's level that spawns the Nation Crystal ([`rules::in_the_centre`]).
    fn helper_in_the_centre(&self, at: glam::Vec3) -> bool {
        self.def.zone == rules::DEATH_VALLEY
            && rules::in_the_centre(
                self.def.zone,
                at,
                &rules::centre_points(self.spawns.points()),
            )
    }

    /// Whether the helper may run on this channel: the configuration says every channel, or the
    /// channel's rule allows it.
    fn helper_channel(&self) -> bool {
        self.item_deps.helper_every_channel
            || self
                .session
                .content
                .channel_rules
                .rule(self.def.zone, self.def.channel)
                .is_some_and(|rule| rule.is_row_enable)
    }

    /// Enters the daily period of now for a player whose premium allows the helper; the numbers of any
    /// other player stay as they were last left (captured).
    fn enter_helper_period(&mut self, id: PlayerId) {
        let now_ms = self.clock.unix_millis();
        let reset_minute = self.quest_settings.daily_reset_minute_utc;
        let content = Arc::clone(&self.session.content);
        if let Some(placed) = self.players.get_mut(id) {
            let player = &mut placed.player;
            if premium_allows(&player.premiums) {
                let free_s = free_time_s(&player.premiums, &content);
                if player.helper.enter_period(now_ms, free_s, reset_minute) {
                    tracing::warn!(
                        character_id = player.character.0,
                        "helper period of a clock that ran ahead corrected"
                    );
                }
            }
        }
    }

    /// Counts the whole seconds a running helper of `id` ran since the last count.
    fn count_helper_time(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let Some(run) = placed.helper_run.as_mut() else {
            return;
        };
        let seconds = run.due(now);
        let counted = run
            .counted_until
            .checked_add(Duration::from_secs(u64::from(seconds)));
        run.counted_until = counted.unwrap_or(now);
        placed.player.helper.spend(seconds);
    }

    /// Apply of [`Effect::HelperRan`]: counts the time, enters a new period, and stops a helper that may
    /// not run any more. The status follows when the minutes or the mode the client shows changed
    /// (guessed: no running helper was captured).
    pub(super) fn helper_ran(&mut self, id: PlayerId) {
        let shown = self.helper_shown(id);
        self.count_helper_time(id);
        self.enter_helper_period(id);
        if self.helper_shown(id).0.is_none() {
            return;
        }
        if let Some(refusal) = self.helper_refusal(id) {
            tracing::debug!(player = ?id, ?refusal, "player helper stopped");
            self.refuse_helper(id, refusal);
        } else if self.helper_shown(id) != shown {
            self.helper_status_due(id);
        }
    }

    /// The helper of `id` may not run. Without time the client gets the status too: its HUD
    /// ("ROWA {n}m left") reads no other record, so it would keep the last minute.
    fn refuse_helper(&mut self, id: PlayerId, refusal: HelperRefusal) {
        self.set_helper(id, false, refusal.text());
        if refusal == HelperRefusal::NoTime {
            self.helper_status_due(id);
        }
    }

    /// The client of `id` gets the status at the end of the tick.
    pub(super) fn helper_status_due(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get_mut(id) {
            placed.helper_pace.status_due = true;
        }
    }

    /// The mode of the running helper of `id` and the minutes its client shows.
    fn helper_shown(&self, id: PlayerId) -> (Option<Mode>, i32) {
        self.players.get(id).map_or((None, 0), |placed| {
            let time = &placed.player.helper;
            let mode = placed
                .helper_run
                .map(|_| time.mode().unwrap_or(Mode::StopMode));
            (mode, time.total_minutes())
        })
    }

    /// Lets the helper of `id` run or not. Its client is answered, and the others hear of a change, at the
    /// end of the apply phase ([`Self::tell_helpers`]).
    fn set_helper(&mut self, id: PlayerId, runs: bool, text: &'static str) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let pace = &mut placed.helper_pace;
        pace.answer = Some(text);
        placed.player.display.is_player_helper = runs;
        placed.helper_run = match placed.helper_run {
            Some(run) if !runs => {
                pace.stopped(now, run.counted_until);
                None
            }
            None if runs => Some(HelperRun {
                counted_until: pace.started(now),
            }),
            same => same,
        };
    }

    /// End of the apply phase: one s2c 0x83 to each player whose helper was asked for or stopped, and one
    /// `ChangePlayerHelper` to it and its observers where the helper runs now and did not before the tick,
    /// or the other way round. A status that is due is written here as well, so every record of a tick holds
    /// the same state.
    pub(super) fn tell_helpers(&mut self) {
        let mut due = Vec::new();
        for (id, placed) in &mut self.players {
            let answer = placed.helper_pace.answer.take();
            let status = std::mem::take(&mut placed.helper_pace.status_due);
            let runs = placed.helper_run.is_some();
            let changed = std::mem::replace(&mut placed.helper_pace.told, runs) != runs;
            if answer.is_some() || changed || status {
                due.push((id, answer, changed.then_some(runs), status));
            }
        }
        for (id, answer, changed, status) in due {
            if let Some(text) = answer {
                self.answer_helper(id, text);
            }
            if status {
                self.push_helper_status(id);
            }
            if let Some(runs) = changed {
                self.tell_helper_flag(id, runs);
            }
        }
    }

    /// `ChangePlayerHelper(runs)` to the player `id` and its observers.
    fn tell_helper_flag(&mut self, id: PlayerId, runs: bool) {
        self.queue_helper_call(id, HelperCall::flag(PawnTarget::Own, runs));
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                let call = HelperCall::flag(PawnTarget::Remote(id), runs);
                self.queue_helper_call(viewer, call);
            }
        }
    }

    /// s2c 0x83 with the state of now.
    fn answer_helper(&mut self, id: PlayerId, text: &str) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let time = &placed.player.helper;
        let mode = placed.helper_run.and_then(|_| time.mode());
        let answer = TcpMessage::PlayerHelperStartResult(time.start_result(mode, text));
        self.queue_tcp(id, answer);
    }

    /// `ClinetGetStatus` with the state of now, today's period entered.
    fn push_helper_status(&mut self, id: PlayerId) {
        self.enter_helper_period(id);
        let (mode, _) = self.helper_shown(id);
        if let Some(placed) = self.players.get(id) {
            let status = placed.player.helper.status(mode);
            self.queue_helper_call(id, HelperCall::Status(Box::new(status)));
        }
    }

    /// `ServerPlayerHelperUpdate(slot)`: the item of the slot is used up and adds its time.
    fn use_helper_item(&mut self, id: PlayerId, slot: u8) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match item::plan(placed, slot, &content, self.tick_at) {
            Ok(txn) => {
                self.service_started(id);
                self.start_noticed_txn(id, txn, TxnNotice::HelperCharged);
            }
            Err(refusal) => self.helper_item_refused(id, refusal),
        }
    }

    /// A refused item use: one chat line a tick. A request the client never sends is a violation each
    /// time; any other is a flood from the second of its tick on.
    fn helper_item_refused(&mut self, id: PlayerId, refusal: UseRefusal) {
        let tick = self.ticks;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let first = placed.helper_pace.first_refusal(tick);
        tracing::debug!(player = ?id, ?refusal, "helper item refused");
        if refusal == UseRefusal::Impossible {
            let detail = "helper item the client never offers";
            self.helper_violation(id, ViolationKind::UnexpectedMessage, detail);
        } else if !first {
            self.helper_flood(id);
        }
        if first {
            self.service_line(id, refusal_text(refusal), false);
        }
    }

    /// Queues a helper RPC on player `id`'s UDP session (dropped without one).
    fn queue_helper_call(&mut self, id: PlayerId, call: HelperCall) {
        match self.udp_session_mut(id) {
            Some(session) => session.queue_helper_call(call),
            None => tracing::debug!(
                player = ?id,
                rpc = call.name(),
                "helper rpc of a player without a udp session dropped"
            ),
        }
    }
}
