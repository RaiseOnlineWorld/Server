//! What the windows of the clans list (Phase 6 Task 11): clans that match, the ranking, the ally, and open
//! applications. All out of memory, a page at a time.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use ro_db::clan::ClanState;
use ro_util::{CharacterId, ClanId};

use super::name::folded;
use super::rights::ClanRight;
use super::{Clans, Newcomer};
use crate::social::SocialRefusal;

/// The most clans a list shows (ours, `guessed`).
const LISTED: usize = 50;
/// The most open applications a list shows (the same).
const APPLICATIONS_LISTED: usize = 50;

/// Which clans are asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanQuery {
    /// Those with this text in the name; every clan for an empty one.
    Named(String),
    /// Those a player with this level and these points may ask, from this grade on.
    Open {
        /// The lowest grade.
        grade: i16,
        /// `min_level` of the clan is at most this one; 0 asks for nothing.
        level: i32,
        /// `min_point` of the clan is at most this one; 0 asks for nothing.
        points: i64,
    },
    /// The clans with the most donated battle points.
    Ranking,
    /// The first clans of each nation in that order, so many of each: for the titles (Phase 7 Task 26).
    Leading(usize),
    /// The ally of the own clan.
    Ally,
}

/// An open application to the own clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApplication {
    /// Who asks.
    pub character: CharacterId,
    /// When it asked.
    pub at: Timestamp,
    /// What is known of it; `None` after a start of the server.
    pub who: Option<Newcomer>,
}

fn page<'a>(clans: impl Iterator<Item = &'a Arc<ClanState>>) -> Vec<Arc<ClanState>> {
    clans.take(LISTED).cloned().collect()
}

impl<R> Clans<R> {
    /// Every clan, the most donated battle points first.
    fn ranked(&self) -> Vec<&Arc<ClanState>> {
        let mut clans: Vec<&Arc<ClanState>> = self.clans.values().collect();
        clans.sort_by_key(|state| (Reverse(state.clan.balances.battle_points), state.clan.id));
        clans
    }

    pub(super) fn list(&self, by: CharacterId, query: &ClanQuery) -> Vec<Arc<ClanState>> {
        match query {
            ClanQuery::Named(text) => {
                // No name is longer than this, so a longer text matches none; it is not folded against
                // every clan (P9-422).
                if text.trim().chars().count() > self.rules.name_max {
                    return Vec::new();
                }
                let text = folded(text.trim());
                let named = |state: &&Arc<ClanState>| folded(&state.clan.name).contains(&text);
                page(self.clans.values().filter(named))
            }
            ClanQuery::Open {
                grade,
                level,
                points,
            } => {
                let fits = |state: &&Arc<ClanState>| {
                    let asks = &state.clan.recruitment;
                    state.clan.grade >= *grade
                        && (*level == 0 || asks.minimum_level <= *level)
                        && (*points == 0 || asks.minimum_points <= *points)
                };
                page(self.clans.values().filter(fits))
            }
            ClanQuery::Ranking => page(self.ranked().into_iter()),
            ClanQuery::Leading(count) => {
                let mut taken = BTreeMap::<i32, usize>::new();
                self.ranked()
                    .into_iter()
                    // Like a player without points, a clan without them has no place.
                    .filter(|state| state.clan.balances.battle_points > 0)
                    .filter(|state| {
                        let of_nation = taken.entry(state.clan.nation).or_default();
                        *of_nation = of_nation.saturating_add(1);
                        *of_nation <= *count
                    })
                    .cloned()
                    .collect()
            }
            ClanQuery::Ally => {
                let ally = self.own(by).ok().and_then(|own| self.ally(own));
                ally.into_iter().cloned().collect()
            }
        }
    }

    /// The clans `by` has asked and waits for.
    pub(super) fn asked(&self, by: CharacterId) -> Vec<(ClanId, String)> {
        let waits = |state: &&Arc<ClanState>| state.applications.iter().any(|a| a.character == by);
        let clans = self.clans.values().filter(waits).take(LISTED);
        clans
            .map(|state| (state.clan.id, state.clan.name.clone()))
            .collect()
    }

    /// The applications to the clan of `by`, oldest first.
    pub(super) fn applications(
        &self,
        by: CharacterId,
    ) -> Result<Vec<OpenApplication>, SocialRefusal> {
        let state = self.with_right(by, ClanRight::Applications)?;
        let rows = state.applications.iter().take(APPLICATIONS_LISTED);
        Ok(rows
            .map(|row| OpenApplication {
                character: row.character,
                at: row.created_at,
                who: self.applicants.get(&row.character).cloned(),
            })
            .collect())
    }
}
