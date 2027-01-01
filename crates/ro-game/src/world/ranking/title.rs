//! The titles (Phase 7 Task 26), without the database and the service around them: which rank a place
//! gives ([`held_ranks`]), who holds a title of the king ([`KingTitles`]) and which characters have to be
//! told ([`TitleFeed`]).
//!
//! | Title | Who gives it | When it ends |
//! |---|---|---|
//! | a battle-point rank | the place on the board | with the place; the season's at its end |
//! | a clan rank | the place of the clan, for every member | with the place or the membership |
//! | the king's own | the election | with the reign |
//! | the 15 others | the king to characters of its nation, a game master in its place | taken back, with the reign (guessed), when the holder is deleted, changes the nation, or after a change of class or gender no longer meets the condition of the title (the user's rule K299 (4)) |
//!
//! **What the service does.** It keeps the book in step with the table: judge ([`KingTitles::check_assign`]),
//! write (`ro_db::KingTitleRepo`, whose keys decide), then change the book. After a change of the king's
//! titles it runs the feed at once, for the ranks every [`RANK_INTERVAL`]. When a character enters an
//! instance it calls [`TitleFeed::forget`] and runs the feed for it, so the new instance hears everything.

use std::collections::BTreeMap;
use std::time::Duration;

use ro_content::{KingTitleId, KingTitleTable, Nation, PlayerClass, Race};
use ro_protocol::enums::{ClassType, ECharacterGender, EPlayerRankingGroups};
use ro_util::CharacterId;

use super::board::{RankTitle, RankingBoard, RankingKind};
use crate::player::titles::HeldTitles;

/// How often the ranks are looked at. A battle point can move many places at once, and each change is a
/// recalc and a record (guessed, our own).
pub const RANK_INTERVAL: Duration = Duration::from_secs(60);

/// The clan places with a title (`content.specific_title_bonus`, ranking 3).
pub const CLAN_TITLES: usize = 5;

/// The titles of one character for its instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleUpdate {
    /// The character.
    pub character: CharacterId,
    /// Every title it holds; what is not named is lost.
    pub titles: HeldTitles,
}

/// The ranks of a character with these places. The battle points give one rank: the client's body takes the
/// primary ranking and looks at the secondary one only without a title there (`0x145777FF0`). Primary is the
/// overall ranking (`rank_type` 1), secondary the season (guessed; both give the same bonuses).
pub fn held_ranks(
    overall: Option<usize>,
    season: Option<usize>,
    clan: Option<usize>,
) -> HeldTitles {
    let grade = |place: Option<usize>| place.and_then(RankTitle::of_place).map(RankTitle::grade);
    let mut ranks = Vec::new();
    let personal_place = if let Some(grade) = grade(overall) {
        ranks.push((EPlayerRankingGroups::PrimaryBpRanking, grade));
        overall
    } else if let Some(grade) = grade(season) {
        ranks.push((EPlayerRankingGroups::SecondaryBpRanking, grade));
        season
    } else {
        overall.or(season)
    };
    if let Some(place) = clan.filter(|place| (1..=CLAN_TITLES).contains(place))
        && let Ok(grade) = i32::try_from(place)
    {
        ranks.push((EPlayerRankingGroups::ClanRanking, grade));
    }
    HeldTitles {
        ranks,
        personal_place,
        clan_place: clan,
        king: None,
    }
}

/// What the conditions of a title ask of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleCandidate {
    /// The character.
    pub character: CharacterId,
    /// Its nation.
    pub nation: Nation,
    /// The line of its class.
    pub class: Option<ClassType>,
    /// Its gender.
    pub gender: Option<ECharacterGender>,
}

impl TitleCandidate {
    /// The candidate of this nation, class and race.
    pub fn new(character: CharacterId, nation: Nation, class: PlayerClass, race: Race) -> Self {
        let buyer = crate::cash_shop::Buyer::of_identity(nation, race, class, 0);
        Self {
            character,
            nation,
            class: buyer.class,
            gender: buyer.gender,
        }
    }
}

/// Who gives or takes a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleGiver {
    /// A character, who must be the king of the nation.
    Character(CharacterId),
    /// A game master or an operator, in the king's place.
    GameMaster,
}

/// Why a title is not given or taken; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TitleRefusal {
    /// The giver is not the king of the nation.
    #[error("only the king of the nation gives its titles")]
    NotKing,
    /// The king's own title comes from the election.
    #[error("the king's own title is given by the election")]
    KingsOwn,
    /// The content has no such title.
    #[error("no such title")]
    UnknownTitle,
    /// The character belongs to no nation.
    #[error("the character belongs to no nation")]
    NoNation,
    /// The title is for another class.
    #[error("the title is for another class")]
    Class,
    /// The title is for the other gender.
    #[error("the title is for the other gender")]
    Gender,
    /// Somebody holds it.
    #[error("character {} holds the title", .0.0)]
    Taken(CharacterId),
    /// The character has a title already.
    #[error("the character holds title {} already", .0.get())]
    HoldsAnother(KingTitleId),
    /// Nobody holds the title that was to be taken.
    #[error("nobody holds the title")]
    NotHeld,
}

/// The book of the king's titles, both nations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KingTitles {
    /// By the number of the nation and the title.
    holders: BTreeMap<(u8, KingTitleId), CharacterId>,
}

impl KingTitles {
    /// The book of the stored holders.
    pub fn new(holders: impl IntoIterator<Item = (Nation, KingTitleId, CharacterId)>) -> Self {
        Self {
            holders: holders
                .into_iter()
                .map(|(nation, title, character)| ((u8::from(nation), title), character))
                .collect(),
        }
    }

    /// Who holds `title` in `nation`.
    pub fn holder(&self, nation: Nation, title: KingTitleId) -> Option<CharacterId> {
        self.holders.get(&(u8::from(nation), title)).copied()
    }

    /// The holders of a nation in the order of the client's list, for the social game state; `None` = free.
    pub fn list(&self, nation: Nation) -> Vec<Option<CharacterId>> {
        KingTitleId::all()
            .map(|title| self.holder(nation, title))
            .collect()
    }

    /// The title a character holds.
    pub fn title_of(&self, character: CharacterId) -> Option<KingTitleId> {
        self.place_of(character).map(|(_, title)| title)
    }

    fn place_of(&self, character: CharacterId) -> Option<(u8, KingTitleId)> {
        self.holders
            .iter()
            .find(|(_, holder)| **holder == character)
            .map(|(place, _)| *place)
    }

    /// Whether `by` may give or take titles of `nation`.
    fn check_giver(&self, by: TitleGiver, nation: Nation) -> Result<(), TitleRefusal> {
        match by {
            TitleGiver::GameMaster => Ok(()),
            TitleGiver::Character(giver)
                if self.holder(nation, KingTitleId::KING) == Some(giver) =>
            {
                Ok(())
            }
            TitleGiver::Character(_) => Err(TitleRefusal::NotKing),
        }
    }

    /// Judges giving `title` to `to`. The nation is the candidate's: a king has no say in the other one.
    ///
    /// # Errors
    /// The first condition that is not met.
    pub fn check_assign(
        &self,
        by: TitleGiver,
        title: KingTitleId,
        to: &TitleCandidate,
        titles: &KingTitleTable,
    ) -> Result<(), TitleRefusal> {
        if !matches!(to.nation, Nation::Karus | Nation::Elmorad) {
            return Err(TitleRefusal::NoNation);
        }
        self.check_giver(by, to.nation)?;
        if title == KingTitleId::KING && by != TitleGiver::GameMaster {
            return Err(TitleRefusal::KingsOwn);
        }
        fits(title, to, titles)?;
        if let Some(holder) = self.holder(to.nation, title) {
            return Err(TitleRefusal::Taken(holder));
        }
        match self.title_of(to.character) {
            Some(held) => Err(TitleRefusal::HoldsAnother(held)),
            None => Ok(()),
        }
    }

    /// The row of the assignment is committed.
    pub fn assigned(&mut self, nation: Nation, title: KingTitleId, character: CharacterId) {
        self.removed(character);
        self.holders.insert((u8::from(nation), title), character);
    }

    /// Judges taking `title` of `nation` back; the holder it is taken from.
    ///
    /// # Errors
    /// [`TitleRefusal`].
    pub fn check_take(
        &self,
        by: TitleGiver,
        nation: Nation,
        title: KingTitleId,
    ) -> Result<CharacterId, TitleRefusal> {
        self.check_giver(by, nation)?;
        if title == KingTitleId::KING && by != TitleGiver::GameMaster {
            return Err(TitleRefusal::KingsOwn);
        }
        self.holder(nation, title).ok_or(TitleRefusal::NotHeld)
    }

    /// The character holds its title no more: it was taken, or the character was deleted. The title, if it
    /// had one.
    pub fn removed(&mut self, character: CharacterId) -> Option<KingTitleId> {
        let place = self.place_of(character)?;
        self.holders.remove(&place);
        Some(place.1)
    }

    /// The nation, class or race of a character changed. The nation and title it has to give up, if any; the
    /// caller deletes the row and calls [`Self::removed`].
    pub fn no_longer_fits(
        &self,
        now: &TitleCandidate,
        titles: &KingTitleTable,
    ) -> Option<(Nation, KingTitleId)> {
        let (nation, title) = self.place_of(now.character)?;
        let is_right = nation == u8::from(now.nation) && fits(title, now, titles).is_ok();
        if is_right {
            return None;
        }
        Nation::try_from(nation).ok().map(|nation| (nation, title))
    }

    /// The votes of `nation` are counted (`ro_db::KingTitleRepo::crown` committed): every title falls and
    /// `king` reigns; `None` = the throne stays empty.
    pub fn crowned(&mut self, nation: Nation, king: Option<CharacterId>) {
        self.holders.retain(|(of, _), _| *of != u8::from(nation));
        if let Some(king) = king {
            self.assigned(nation, KingTitleId::KING, king);
        }
    }
}

/// Whether the character meets the conditions of the title.
fn fits(
    title: KingTitleId,
    who: &TitleCandidate,
    titles: &KingTitleTable,
) -> Result<(), TitleRefusal> {
    let title = titles.title(title).ok_or(TitleRefusal::UnknownTitle)?;
    if title.required_class.is_some() && title.required_class != who.class {
        return Err(TitleRefusal::Class);
    }
    if title.required_gender.is_some() && title.required_gender != who.gender {
        return Err(TitleRefusal::Gender);
    }
    Ok(())
}

/// What each character in the game was last told.
#[derive(Debug, Default)]
pub struct TitleFeed {
    told: BTreeMap<CharacterId, HeldTitles>,
}

impl TitleFeed {
    /// The characters among `online` (each with the place of its clan) whose titles are not those they were
    /// last told. A character without any title that was told nothing is not named: it entered without one.
    pub fn changes(
        &mut self,
        online: impl IntoIterator<Item = (CharacterId, Option<usize>)>,
        board: &RankingBoard,
        kings: &KingTitles,
    ) -> Vec<TitleUpdate> {
        online
            .into_iter()
            .filter_map(|(character, clan_place)| {
                let titles = HeldTitles {
                    king: kings.title_of(character),
                    ..held_ranks(
                        board.position(RankingKind::Overall, character),
                        board.position(RankingKind::Season, character),
                        clan_place,
                    )
                };
                let told = self.told.entry(character).or_default();
                if *told == titles {
                    return None;
                }
                told.clone_from(&titles);
                Some(TitleUpdate { character, titles })
            })
            .collect()
    }

    /// The character enters an instance or leaves the game: nothing is known of what its instance holds.
    pub fn forget(&mut self, character: CharacterId) {
        self.told.remove(&character);
    }
}

#[cfg(test)]
mod tests;
