//! The bonus events in an instance (Phase 7 Task 24, [`crate::event::bonus`]): World's list, the rates on
//! the players and the lines their clients get. The events of a king (WP-2.2, K412 (5)) raise the same rates for the
//! characters of the king's nation; of a king's event and a bonus event of the same kind the higher rate counts and
//! they are never added (guessed, as two bonus events of one kind).

use std::time::Instant;

use ro_content::{BonusKind, Nation};

use super::Instance;
use crate::event::bonus::{BonusUpdate, minutes_left, name, rate_mut};
use crate::gain::AreaRates;
use crate::world::ranking::kingdom::KingdomBoard;
use crate::zone::udp_join::UdpSession;

/// The rates of `area` raised by the running events of `nation`'s king; the kinds a king's event decides.
fn with_king(
    mut area: AreaRates,
    board: &KingdomBoard,
    nation: Nation,
    now: Instant,
) -> (AreaRates, Vec<BonusKind>) {
    let mut by_king = Vec::new();
    for kind in BonusKind::ALL {
        let king = board.rate(nation, kind, now);
        let rate = rate_mut(&mut area, kind);
        if king > *rate {
            *rate = king;
            by_king.push(kind);
        }
    }
    (area, by_king)
}

/// The line of a king's event of `kind` that gives `percent` and ends at `ends` (our words, guessed).
fn king_line(kind: BonusKind, percent: u16, ends: Option<Instant>, now: Instant) -> String {
    let what = name(kind);
    let minutes = ends.map_or(0, |ends| minutes_left(ends.saturating_duration_since(now)));
    format!("The king's bonus event: +{percent}% {what}, {minutes} min left.")
}

impl Instance {
    /// Apply of [`crate::effect::Effect::Bonuses`]: World's list, unless a newer one is here already.
    pub(super) fn set_bonuses(&mut self, update: BonusUpdate) {
        if update.generation > self.bonuses.generation {
            tracing::info!(
                generation = update.generation,
                running = update.running.len(),
                "bonus events changed"
            );
            self.bonuses = update;
        }
    }

    /// First step of the apply phase ([`Instance::apply`], R-ARCH-2): writes the rates of this moment on every player, so everything the
    /// tick gives counts with them, and tells the players in the world what changed for them. A player that
    /// just entered was told nothing yet, so it hears of a bonus that runs already.
    pub(super) fn refresh_area_rates(&mut self, now: Instant) {
        let place = (self.def.zone, self.def.channel);
        let area = self.bonuses.rates(place, now);
        // Every tick: the board is shared, not copied, and a player's rates are copied alone; the kinds a king decides
        // are read only for who is told (review r2-tick-2).
        let board = self.shared_kingdom_board();
        let lunaskar = with_king(area, &board, Nation::Karus, now);
        let protean = with_king(area, &board, Nation::Elmorad, now);
        let mut due = Vec::new();
        for (id, placed) in &mut self.players {
            let rates = match placed.player.nation {
                Nation::Karus => lunaskar.0,
                Nation::Elmorad => protean.0,
                Nation::All | Nation::None => area,
            };
            placed.player.area_rates = rates;
            let in_world = placed
                .conn
                .as_ref()
                .and_then(|conn| conn.udp.as_deref())
                .is_some_and(UdpSession::reaches_social_component);
            if in_world && placed.told_rates != rates {
                due.push((id, placed.player.nation, placed.told_rates, rates));
                placed.told_rates = rates;
            }
        }
        for (id, nation, mut told, mut rates) in due {
            let by_king: &[BonusKind] = match nation {
                Nation::Karus => &lunaskar.1,
                Nation::Elmorad => &protean.1,
                Nation::All | Nation::None => &[],
            };
            // The kinds a king's event decides get its line; the others the line of the bonus event.
            let mut lines = Vec::new();
            for kind in by_king {
                let (before, after) = (*rate_mut(&mut told, *kind), *rate_mut(&mut rates, *kind));
                if before != after {
                    let ends = board.of(nation).and_then(|view| {
                        view.events
                            .iter()
                            .filter(|event| event.kind == *kind && now < event.ends)
                            .max_by_key(|event| event.percent)
                            .map(|event| event.ends)
                    });
                    lines.push(king_line(*kind, after, ends, now));
                }
                *rate_mut(&mut told, *kind) = after;
            }
            lines.extend(self.bonuses.lines(place, now, told, rates));
            for line in lines {
                self.service_line(id, &line, true);
            }
        }
    }
}
