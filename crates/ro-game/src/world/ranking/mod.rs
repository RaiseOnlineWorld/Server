//! The rankings of the server (Phase 7 Task 25): the board in memory ([`board`]) and the season it is
//! counted in ([`period`]) with the rank rewards of its end ([`prize`]), the election of the kings ([`election`], Task 36), the kingdom's tax and treasury ([`kingdom`], WP-2.2), the titles both give
//! ([`title`], Task 26), and the one task that owns them ([`service`]) with what it and the instances tell each
//! other ([`message`]). The window of the client shows another ranking, that of the zone
//! ([`crate::zone_ranking`]).

pub mod board;
pub mod clans;
pub mod election;
pub mod kingdom;
pub mod ledger;
pub mod message;
pub mod period;
pub mod prize;
pub mod service;
pub mod title;

/// A row of `game.ranking_period`: one season. A later season has a higher number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RankingPeriodId(pub i64);
