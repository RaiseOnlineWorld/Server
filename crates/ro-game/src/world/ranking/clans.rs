//! What the rankings ask of the clans (Phase 7 Tasks 26 and 36): their owner in the server, a list in the tests.

use std::future::Future;
use std::pin::Pin;

use ro_content::Nation;
use ro_db::clan::ClanState;
use ro_util::CharacterId;

use crate::social::clan::ClanQuery;
use crate::social::{ClanAnswer, ClanCommand, ClanHandle};

/// A clan as the rankings read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedClan {
    /// `clan_id`.
    pub clan: i32,
    /// Its name.
    pub name: String,
    /// Its nation.
    pub nation: Option<Nation>,
    /// Its grade.
    pub grade: u8,
    /// Its leader.
    pub leader: CharacterId,
    /// Everybody in it.
    pub members: Vec<CharacterId>,
}

impl RankedClan {
    fn of(state: &ClanState) -> Self {
        let clan = &state.clan;
        Self {
            clan: clan.id.0,
            name: clan.name.clone(),
            nation: Nation::try_from(clan.nation).ok(),
            grade: u8::try_from(clan.grade).unwrap_or(0),
            leader: clan.leader,
            members: state
                .members
                .iter()
                .map(|member| member.character)
                .collect(),
        }
    }
}

/// The answer of [`Clans`]; `None` = the clans do not answer.
pub type ClanFuture<'a, T> = Pin<Box<dyn Future<Output = Option<T>> + Send + 'a>>;

/// The clans.
pub trait RankedClans: Send + Sync {
    /// The first `count` clans of each nation, the most donated battle points first.
    fn leading(&self, count: usize) -> ClanFuture<'_, Vec<RankedClan>>;

    /// The clan of a character, if it has one.
    fn of(&self, character: CharacterId) -> ClanFuture<'_, Option<RankedClan>>;
}

/// The leading clans are asked for by nobody: the owner's list does not depend on who asks.
const NOBODY: CharacterId = CharacterId(0);

impl RankedClans for ClanHandle {
    fn leading(&self, count: usize) -> ClanFuture<'_, Vec<RankedClan>> {
        Box::pin(async move {
            let command = ClanCommand::List(ClanQuery::Leading(count));
            match self.ask(NOBODY, command).await {
                Ok(ClanAnswer::Clans(clans)) => {
                    Some(clans.iter().map(|state| RankedClan::of(state)).collect())
                }
                _ => None,
            }
        })
    }

    fn of(&self, character: CharacterId) -> ClanFuture<'_, Option<RankedClan>> {
        Box::pin(async move {
            match self.ask(character, ClanCommand::Own).await {
                Ok(ClanAnswer::Clan(clan)) => Some(clan.map(|state| RankedClan::of(&state))),
                _ => None,
            }
        })
    }
}
