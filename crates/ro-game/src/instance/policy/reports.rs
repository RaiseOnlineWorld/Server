//! The reports of the clients about themselves in the running instance (Phase 8 Task 20,
//! [`crate::client_report`]).

use super::super::{Instance, InstanceInput};
use crate::client_report::{ClientReport, ReportWatch};
use crate::hardware_id::HardwareClaim;
use crate::unit::PlayerId;
use ro_protocol::TcpMessage;
use std::time::{Duration, Instant};

/// How often it is looked for players whose reports stay away.
const LOOK_EVERY: Duration = Duration::from_secs(10);

impl Instance {
    /// Start of the apply phase: the reports c2s 0x82 of this tick, and now and then who sends none.
    pub(super) fn take_client_reports(&mut self, now: Instant) {
        let mut reports: Vec<(PlayerId, ClientReport)> = Vec::new();
        for input in self.inputs.iter().flatten() {
            if let InstanceInput::Tcp {
                character,
                admission,
                msg: TcpMessage::ClientCleanStatusReport(report),
            } = input
                && let Some(id) = self.by_character.get(character)
                && self
                    .players
                    .get(*id)
                    .is_some_and(|placed| placed.admission == *admission)
            {
                let text = report.clean_status_text.as_bytes();
                reports.push((*id, ClientReport::verdict(text)));
            }
        }
        for (id, report) in reports {
            self.on_client_report(id, report, now);
        }
        if self.policy.look_for_reports.is_none_or(|at| at <= now) {
            self.policy.look_for_reports = now.checked_add(LOOK_EVERY);
            self.look_for_missing_reports(now);
        }
    }

    /// Apply phase: a client's report about itself.
    pub(in crate::instance) fn on_client_report(
        &mut self,
        id: PlayerId,
        report: ClientReport,
        now: Instant,
    ) {
        let Some((character, watch)) = self.report_watch(id, now) else {
            return;
        };
        if let Some(violation) = watch.take(report, character, now) {
            violation.count(self.violations.counters());
        }
    }

    /// Apply phase: the client names its machine. One report of a stay is taken, the rest changes nothing.
    pub(in crate::instance) fn on_hardware_claim(
        &mut self,
        id: PlayerId,
        claim: &HardwareClaim,
        now: Instant,
    ) {
        let Some((character, watch)) = self.report_watch(id, now) else {
            return;
        };
        if !watch.first_machine() {
            return;
        }
        let Some(account) = self.players.get(id).map(|placed| placed.player.account) else {
            return;
        };
        let is_named = self
            .policy
            .hardware
            .as_ref()
            .map(|desk| desk.note(account, claim));
        // Its values are never logged.
        tracing::info!(
            character_id = character.0,
            mac_present = !claim.mac.is_empty(),
            hardware_id_present = !claim.hardware_id.is_empty(),
            is_named,
            "client hardware report"
        );
    }

    fn look_for_missing_reports(&mut self, now: Instant) {
        let ids: Vec<PlayerId> = self.players.keys().collect();
        for id in ids {
            if let Some((character, watch)) = self.report_watch(id, now)
                && let Some(violation) = watch.missing(character, now)
            {
                violation.count(self.violations.counters());
            }
        }
    }

    /// What is known of the reports of the player `id`; none without a connection.
    fn report_watch(
        &mut self,
        id: PlayerId,
        now: Instant,
    ) -> Option<(ro_util::CharacterId, &mut ReportWatch)> {
        let placed = self.players.get(id)?;
        let entered = placed.conn.as_ref()?.joined_at.min(now);
        let character = placed.player.character;
        if !self.policy.reports.contains_key(id) {
            self.policy.reports.insert(id, ReportWatch::new(entered));
        }
        Some((character, self.policy.reports.get_mut(id)?))
    }
}
