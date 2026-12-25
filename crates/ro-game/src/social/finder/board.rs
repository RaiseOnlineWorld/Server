//! The party board as data ([`super`]): the entries, what is known of the players and their parties, and
//! every rule. No clock and no channel of its own: the caller gives the time and sends what
//! [`Board::take_words`] hands out.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use ro_protocol::enums::EFindPartyType;
use ro_util::{CharacterId, ZoneId};

use super::{Draft, Entry, Filter, FinderRefusal, FinderRules, Page, SeekState, Word};
use crate::party::{PartyMember, PartyUpdate, PartyView};
use crate::player::stats::class_category;
use crate::social::roster::{Card, Place, Roster, Sighting};

/// What the board knows of a party's member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Membership {
    leads: bool,
    size: usize,
}

/// An entry as it was made. What can change is looked up when it is shown.
#[derive(Debug, Clone)]
struct Listing {
    /// Higher for a newer entry.
    order: u64,
    title: String,
    purpose: EFindPartyType,
    /// The class looked for: 0 every class, else a class category (1 warrior to 4 priest).
    class: u8,
    /// Lowest and highest level looked for; a highest level of 0 is no limit.
    levels: (i32, i32),
    /// The player leads a party.
    is_leader: bool,
}

/// The party board.
#[derive(Debug)]
pub struct Board {
    rules: FinderRules,
    /// The names of the zones.
    zones: HashMap<ZoneId, String>,
    roster: Roster,
    members: HashMap<CharacterId, Membership>,
    listings: HashMap<CharacterId, Listing>,
    last_order: u64,
    /// Until when a player (first) waits for the leader (second) it asked.
    asked: BTreeMap<(CharacterId, CharacterId), Instant>,
    words: Vec<(CharacterId, Word)>,
    /// Players whose state has to be told.
    untold: BTreeSet<CharacterId>,
}

impl Board {
    /// An empty board.
    pub fn new(rules: FinderRules, zones: HashMap<ZoneId, String>) -> Self {
        Self {
            rules,
            zones,
            roster: Roster::default(),
            members: HashMap::new(),
            listings: HashMap::new(),
            last_order: 0,
            asked: BTreeMap::new(),
            words: Vec::new(),
            untold: BTreeSet::new(),
        }
    }

    // ------------------------------------------------------------ what is known

    /// Takes a player's card. Its instance sends one at every entry, and gets the player's state back.
    pub fn take_card(&mut self, card: Card) {
        let character = card.character;
        self.roster.take_card(card);
        if self.listings.contains_key(&character) {
            self.untold.insert(character);
        }
    }

    /// Takes World's word about who plays.
    pub fn sight(&mut self, sighting: Sighting, now: Instant) {
        self.roster.sight(sighting, now);
    }

    /// Takes a change of a party.
    pub fn party(&mut self, update: &PartyUpdate) {
        match update {
            PartyUpdate::Changed { view, cause, who } => {
                if cause.is_departure() {
                    self.members.remove(who);
                    self.review(*who);
                }
                self.put_party(view);
            }
            PartyUpdate::Ended { members, .. } => {
                for member in members {
                    self.members.remove(member);
                    self.review(*member);
                }
            }
            PartyUpdate::Invited { .. } | PartyUpdate::Declined { .. } => {}
        }
    }

    /// Replaces everything known of the parties: changes were lost.
    pub fn all_parties(&mut self, parties: &[PartyView]) {
        self.members.clear();
        for view in parties {
            self.put_party(view);
        }
        let entered: Vec<CharacterId> = self.listings.keys().copied().collect();
        for character in entered {
            self.review(character);
        }
    }

    fn put_party(&mut self, view: &PartyView) {
        for member in &view.members {
            let membership = Membership {
                leads: member.character == view.leader,
                size: view.members.len(),
            };
            self.members.insert(member.character, membership);
        }
        for member in &view.members {
            self.review(member.character);
        }
    }

    /// Ends the entry of `character` when it is not true any more: who looked for a party has one, or who
    /// looked for members leads none or has no place left.
    fn review(&mut self, character: CharacterId) {
        let Some(listing) = self.listings.get(&character) else {
            return;
        };
        let is_true = match self.members.get(&character) {
            Some(membership) => {
                listing.is_leader && membership.leads && membership.size < self.rules.party_size
            }
            None => !listing.is_leader,
        };
        if !is_true {
            self.end(character);
        }
    }

    fn end(&mut self, character: CharacterId) -> bool {
        let is_ended = self.listings.remove(&character).is_some();
        if is_ended {
            self.asked.retain(|(_, leader), _| *leader != character);
            self.untold.insert(character);
        }
        is_ended
    }

    /// Ends what is over at `now`: questions without an answer and the entries of who left.
    pub fn sweep(&mut self, now: Instant) {
        self.asked.retain(|_, until| now < *until);
        for (character, _) in self.roster.sweep(now) {
            self.end(character);
            self.asked.retain(|(asker, _), _| *asker != character);
        }
    }

    // ------------------------------------------------------------ the requests

    /// Enters `by`, or replaces its entry.
    ///
    /// # Errors
    /// Why not; an earlier entry stays.
    pub fn publish(&mut self, by: CharacterId, draft: Draft) -> Result<(), FinderRefusal> {
        let is_here = self.roster.get(by).is_some_and(|known| known.is_here());
        if !is_here || self.roster.card(by).is_none() {
            return Err(FinderRefusal::NotPlaying);
        }
        let is_leader = match self.members.get(&by) {
            None => false,
            Some(membership) if !membership.leads => return Err(FinderRefusal::InParty),
            Some(membership) if membership.size >= self.rules.party_size => {
                return Err(FinderRefusal::PartyFull);
            }
            Some(_) => true,
        };
        let title = clean(&draft.title);
        if title.is_empty() || title.chars().count() > self.rules.title_length {
            return Err(FinderRefusal::BadTitle);
        }
        let purpose = u8::try_from(draft.purpose)
            .ok()
            .and_then(|purpose| EFindPartyType::try_from(purpose).ok())
            .ok_or(FinderRefusal::Invalid)?;
        let class = u8::try_from(draft.class)
            .ok()
            .filter(|class| *class <= HIGHEST_CATEGORY)
            .ok_or(FinderRefusal::Invalid)?;
        let levels = levels(draft.min_level, draft.max_level);
        self.last_order = self.last_order.saturating_add(1);
        let listing = Listing {
            order: self.last_order,
            title,
            purpose,
            class,
            levels,
            is_leader,
        };
        self.listings.insert(by, listing);
        self.untold.insert(by);
        Ok(())
    }

    /// Takes the entry of `by` off the board; whether there was one.
    pub fn withdraw(&mut self, by: CharacterId) -> bool {
        self.end(by)
    }

    /// Whether `by` has an entry, and which.
    pub fn state(&self, by: CharacterId) -> SeekState {
        match self.listings.get(&by) {
            None => SeekState::None,
            Some(listing) if listing.is_leader => SeekState::ForMembers,
            Some(_) => SeekState::ForParty,
        }
    }

    /// A page of the board for `by`: its own entry first, then the newest entries it could take part in.
    ///
    /// # Errors
    /// The character does not play.
    pub fn search(&self, by: CharacterId, filter: &Filter) -> Result<Page, FinderRefusal> {
        let viewer = self.roster.card(by).ok_or(FinderRefusal::NotPlaying)?;
        let wanted = clean(&filter.text).to_lowercase();
        let zone = filter.zone.trim();
        let any_zone = zone.is_empty() || zone.eq_ignore_ascii_case(ALL_ZONES);
        let (lowest, highest) = levels(filter.min_level, filter.max_level);
        let mut found: Vec<(u64, Entry)> = self
            .listings
            .iter()
            .filter(|(character, _)| **character != by)
            .filter_map(|(character, listing)| Some((listing.order, self.show(*character)?)))
            .filter(|(_, entry)| {
                entry.card.nation == viewer.nation
                    && (any_zone || entry.zone_name.eq_ignore_ascii_case(zone))
                    && fits(entry.card.level, lowest, highest)
                    && (wanted.is_empty()
                        || entry.title.to_lowercase().contains(&wanted)
                        || entry.card.name.to_lowercase().contains(&wanted))
            })
            .collect();
        found.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        let size = self.rules.page_size.get();
        let pages = found.len().div_ceil(size).max(1);
        let page = usize::try_from(filter.page).unwrap_or(1).clamp(1, pages);
        let shown = found
            .into_iter()
            .map(|(_, entry)| entry)
            .skip(page.saturating_sub(1).saturating_mul(size))
            .take(size);
        Ok(Page {
            entries: self.show(by).into_iter().chain(shown).collect(),
            pages,
        })
    }

    /// The entry of `character` as it is now; `None` while the player is between two zones.
    fn show(&self, character: CharacterId) -> Option<Entry> {
        let listing = self.listings.get(&character)?;
        let known = self.roster.get(character).filter(|known| known.is_here())?;
        let place = known.place?;
        Some(Entry {
            card: known.card.clone()?,
            title: listing.title.clone(),
            purpose: listing.purpose,
            class: listing.class,
            min_level: listing.levels.0,
            max_level: listing.levels.1,
            is_leader: listing.is_leader,
            zone: place.wire_zone,
            zone_name: self.zones.get(&place.zone).cloned().unwrap_or_default(),
            members: self.members.get(&character).map_or(1, |m| m.size),
            places: self.rules.party_size,
        })
    }

    /// `by` asks the leader of an entry to be taken in. The leader is asked at most; only its own
    /// invitation adds anybody. Everything the entry promised is checked now, not when the page was
    /// shown.
    ///
    /// # Errors
    /// Why the leader is not asked.
    pub fn ask_leader(
        &mut self,
        by: CharacterId,
        leader: CharacterId,
        now: Instant,
    ) -> Result<(), FinderRefusal> {
        let asker = self.roster.card(by).ok_or(FinderRefusal::NotPlaying)?;
        if self.members.contains_key(&by) {
            return Err(FinderRefusal::InParty);
        }
        // An entry ends with the lead, with the last free place and with the leader's stay (`review`,
        // `sweep`), so one that is shown is still true.
        let entry = self
            .show(leader)
            .filter(|entry| entry.is_leader && leader != by)
            .ok_or(FinderRefusal::NoEntry)?;
        if asker.nation != entry.card.nation {
            return Err(FinderRefusal::NoEntry);
        }
        let zone_of = |who| self.roster.get(who)?.place.map(|place: Place| place.zone);
        if zone_of(by) != zone_of(leader) {
            return Err(FinderRefusal::OtherZone);
        }
        if !fits(asker.level, entry.min_level, entry.max_level) {
            return Err(FinderRefusal::WrongLevel);
        }
        if entry.class != ANY_CLASS && entry.class != class_category(asker.class) {
            return Err(FinderRefusal::WrongClass);
        }
        if self
            .asked
            .get(&(by, leader))
            .is_some_and(|until| now < *until)
        {
            return Err(FinderRefusal::StillWaiting);
        }
        let limit = self.rules.asked_limit;
        if self.open_questions(now, |asker, _| asker == by) >= limit
            || self.open_questions(now, |_, asked| asked == leader) >= limit
        {
            return Err(FinderRefusal::TooMany);
        }
        PartyMember::wire_id(by).map_err(|_| FinderRefusal::Invalid)?;
        let word = Word::Asks(Box::new(asker.clone()));
        let until = now.checked_add(self.rules.asked_lifetime).unwrap_or(now);
        self.asked.insert((by, leader), until);
        self.words.push((leader, word));
        Ok(())
    }

    /// The questions open at `now` that are `of` this asker and leader.
    fn open_questions(&self, now: Instant, of: impl Fn(CharacterId, CharacterId) -> bool) -> usize {
        self.asked
            .iter()
            .filter(|((asker, leader), until)| now < **until && of(*asker, *leader))
            .count()
    }

    /// The card of `character`, if it plays.
    pub fn player(&self, character: CharacterId) -> Option<&Card> {
        self.roster.card(character)
    }

    /// What has to go to the players' instances now.
    pub fn take_words(&mut self) -> Vec<(CharacterId, Word)> {
        let mut words = std::mem::take(&mut self.words);
        for character in std::mem::take(&mut self.untold) {
            words.push((character, Word::State(self.state(character))));
        }
        words
    }

    /// The state of `character` did not arrive: it goes out again.
    pub fn untold(&mut self, character: CharacterId) {
        self.untold.insert(character);
    }
}

/// The client's word for every zone in its zone box.
const ALL_ZONES: &str = "All";
/// The index of "Class" in the client's class box: every class.
const ANY_CLASS: u8 = 0;
/// The last class of the box, the priest: the box is in the order of the class categories.
const HIGHEST_CATEGORY: u8 = crate::player::stats::CATEGORY_PRIEST;
/// No level on the wire is higher than its byte.
const HIGHEST_LEVEL: i64 = 255;

/// A text in one line, without control characters.
fn clean(text: &str) -> String {
    let line: String = text.chars().filter(|c| !c.is_control()).collect();
    line.trim().to_owned()
}

/// The two levels a client typed, inside the range of a level and the lower one first. A highest level of
/// 0 stays: no limit.
fn levels(lowest: i64, highest: i64) -> (i32, i32) {
    let level = |typed: i64| i32::try_from(typed.clamp(0, HIGHEST_LEVEL)).unwrap_or(0);
    let (lowest, highest) = (level(lowest), level(highest));
    if highest != 0 && highest < lowest {
        (highest, lowest)
    } else {
        (lowest, highest)
    }
}

fn fits(level: i32, lowest: i32, highest: i32) -> bool {
    level >= lowest && (highest == 0 || level <= highest)
}
