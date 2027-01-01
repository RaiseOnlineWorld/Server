//! The rankings in an instance (Phase 7 Task 25): the ranking of the zone it owns
//! ([`crate::zone_ranking`]), and the battle points of its players for the board of the server
//! ([`crate::world::ranking`]).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::Nation;
use ro_protocol::enums::EZoneRankWindowType;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::CharacterId;

use super::super::Instance;
use crate::event::notice::EventCall;
use crate::gm::{GmCall, is_full_gm};
use crate::unit::PlayerId;
use crate::world::ranking::RankingPeriodId;
use crate::world::ranking::board::CharacterScore;
use crate::world::ranking::message::{RankingInput, RankingReport, RankingReporter};
use crate::zone_ranking::{RankedPlayer, RankingRpc, RankingView, ZoneRanking};

/// How often the instance looks for changed battle points (ours).
const REPORT_INTERVAL: Duration = Duration::from_secs(1);
/// The shortest time between two questions of one player (`guessed`, ours).
const ASK_INTERVAL: Duration = Duration::from_secs(1);

/// The rankings of an instance.
#[derive(Default)]
pub(super) struct Rankings {
    zone: ZoneRanking,
    /// Where the battle points are reported; `None` until the service said it.
    service: Option<RankingReporter>,
    season: Option<RankingPeriodId>,
    /// What the service was last told: nation, all points, points of the season.
    reported: BTreeMap<CharacterId, (Nation, i64, i64)>,
    /// Who left since the last look, also one that came back at once.
    left: Vec<CharacterId>,
    next_report: Option<Instant>,
    asked: BTreeMap<CharacterId, Instant>,
    /// The tax and the events of the kingdoms (WP-2.2); none until the service tells them.
    kingdoms: std::sync::Arc<crate::world::ranking::kingdom::KingdomBoard>,
}

impl Rankings {
    /// `character` left the instance.
    pub(super) fn note_leave(&mut self, character: CharacterId) {
        if self.service.is_some() {
            self.left.push(character);
        }
    }
}

impl Instance {
    /// The tax and the events of the kingdoms as the ranking service last told them (WP-2.2).
    pub(in crate::instance) fn kingdom_board(
        &self,
    ) -> &crate::world::ranking::kingdom::KingdomBoard {
        &self.events.rankings.kingdoms
    }

    /// [`Self::kingdom_board`], shared: what a pass holds while it changes the players.
    pub(in crate::instance) fn shared_kingdom_board(
        &self,
    ) -> std::sync::Arc<crate::world::ranking::kingdom::KingdomBoard> {
        std::sync::Arc::clone(&self.events.rankings.kingdoms)
    }

    /// Reports the kingdom's tax of a committed purchase from an NPC (WP-2.2); without a service it is lost (gold may
    /// go missing, never appear).
    pub(in crate::instance) fn report_kingdom_tax(&self, nation: Nation, tax: ro_util::Gold) {
        if tax.0 > 0
            && let Some(service) = &self.events.rankings.service
        {
            service.send(RankingReport::KingdomTax { nation, tax });
        }
    }

    /// Now, for the day of the ranking.
    fn ranking_time(&self) -> Timestamp {
        Timestamp::from_second(self.unix_s()).unwrap_or(Timestamp::UNIX_EPOCH)
    }

    /// Apply phase: the player `attacker` killed the player `victim` and won `points` battle points.
    pub(in crate::instance) fn rank_kill(
        &mut self,
        attacker: PlayerId,
        victim: PlayerId,
        points: i64,
    ) {
        let now = self.ranking_time();
        let who = |id| {
            self.players
                .get(id)
                .map(|placed| RankedPlayer::of(&placed.player))
        };
        if let (Some(killer), Some(victim)) = (who(attacker), who(victim)) {
            self.events
                .rankings
                .zone
                .killed(killer, victim, points, now);
        }
    }

    /// Apply phase: a player asks for a ranking.
    pub(super) fn ranking_request(&mut self, id: PlayerId, request: RankingRpc) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let (character, nation) = (placed.character(), placed.player.nation);
        if request == RankingRpc::Reset {
            // The right of the account, asked at every call (K240 (5)).
            if is_full_gm(placed.player.authority) {
                tracing::info!(
                    character_id = character.0,
                    zone_id = self.def.zone.0,
                    "a game master started the ranking of the zone again"
                );
                self.events.rankings.zone.reset();
            } else {
                let call = GmCall::Unserved(social::ServerRankResetParams::NAME);
                self.refuse_gm_calls(id, &[call]);
            }
            return;
        }
        let asked = &mut self.events.rankings.asked;
        asked.retain(|_, at| now.saturating_duration_since(*at) < ASK_INTERVAL);
        if asked.contains_key(&character) {
            return;
        }
        asked.insert(character, now);
        let (at, zone) = (self.ranking_time(), self.def.zone);
        let mut view = || self.events.rankings.zone.view(character, nation, zone, at);
        let answer = match request {
            RankingRpc::Window {
                window: window @ EZoneRankWindowType::DefaultRank,
                is_bowl: false,
            } => EventCall::Ranking(Box::new(view().window(window))),
            // What counts for the bowl is not known, and the castle war is not built: an empty list.
            RankingRpc::Window {
                window:
                    window @ (EZoneRankWindowType::DefaultRank
                    | EZoneRankWindowType::CastleDefenseWarRank),
                ..
            } => {
                tracing::debug!(
                    character_id = character.0,
                    ?window,
                    "a ranking this server does not have"
                );
                EventCall::Ranking(Box::new(RankingView::empty().window(window)))
            }
            // The client's receiver does nothing with any other window.
            RankingRpc::Window { .. } | RankingRpc::Reset => return,
            RankingRpc::Rank => EventCall::Rank(Box::new(view().rank())),
        };
        self.tell(character, answer);
    }

    /// Apply phase: the ranking service speaks.
    pub(super) fn ranking_input(&mut self, input: RankingInput) {
        match input {
            RankingInput::Connect { reports, season } => {
                self.events.rankings.service = Some(reports);
                self.events.rankings.season = Some(season);
            }
            RankingInput::Kings(holders) => {
                if let Some(zone) = &mut self.zone {
                    zone.set_kings(&holders);
                }
                return;
            }
            RankingInput::Kingdoms(board) => {
                self.events.rankings.kingdoms = board;
                return;
            }
            RankingInput::GiftWaits(character) => {
                self.gift_waits(character);
                return;
            }
            RankingInput::NewSeason(reset) => {
                self.events.rankings.season = Some(reset.open);
                for placed in self.players.values_mut() {
                    placed.player.reset_season(&reset);
                }
            }
        }
        // Whose points the season changed is reported with the next tick. Nobody becomes new by it: the
        // service would take the player for one without titles.
        self.events.rankings.next_report = None;
    }

    /// Apply phase, at the end of a tick: once a second the changed battle points go to the service.
    pub(super) fn ranking_pass(&mut self) {
        let now = self.tick_at;
        let rankings = &mut self.events.rankings;
        let (Some(service), Some(season)) = (&rankings.service, rankings.season) else {
            return;
        };
        if rankings.next_report.is_some_and(|at| now < at) {
            return;
        }
        rankings.next_report = now.checked_add(REPORT_INTERVAL);
        for character in std::mem::take(&mut rankings.left) {
            if rankings.reported.remove(&character).is_some() {
                service.send(RankingReport::Left {
                    character,
                    instance: self.id,
                });
            }
        }
        let mut present = BTreeMap::new();
        for placed in self.players.values_mut() {
            let player = &mut placed.player;
            player.open_season(season);
            let score = (player.nation, player.loyalty, player.loyalty_monthly);
            let known = rankings.reported.remove(&player.character);
            if known != Some(score) {
                service.send(RankingReport::Score {
                    score: CharacterScore {
                        character: player.character,
                        nation: score.0,
                        overall: score.1,
                        season: score.2,
                        period: season,
                    },
                    instance: self.id,
                    is_new: known.is_none(),
                });
            }
            present.insert(player.character, score);
        }
        rankings.reported = present;
    }
}
