//! Who plays now, as the friends ([`super::friend`]) and the party board ([`super::finder`]) see it.
//! Each keeps a copy of its own.
//!
//! **Two sources.** An instance sends a player's [`Card`] when the player is in and whenever something on
//! it changes, again on every tick until it was taken. World says where a character plays and when it
//! leaves ([`Sighting`], fed by [`super::companions::follow`]). A card may overtake World's word, and a
//! late "offline" is always followed by the "online" of the next stay, so both orders end right.
//!
//! **A change of the zone** is a leave and an entry. A character that left counts as playing for
//! [`LINGER`], so friends do not see it blink.
//!
//! **After a loss** ([`Sighting::All`]) World's full list replaces what is known.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use ro_util::{CharacterId, ZoneId};

use super::ClanTag;
use crate::player::Player;
use crate::world::{PeerCharacter, Presence, PresenceUpdate};

/// How long a character that left still counts as playing: 15 seconds (`guessed`), enough for a change of
/// the zone.
pub const LINGER: Duration = Duration::from_secs(15);

/// What others see of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its nation (`Nation`).
    pub nation: u8,
    /// Its class (`EPlayerClass`).
    pub class: u8,
    /// Its level.
    pub level: i32,
    /// Its awakening level.
    pub awake_level: i32,
    /// The name of its clan, empty without one.
    pub clan_name: String,
}

impl Card {
    /// The card of `player`, a member of `clan`, now.
    pub fn of(player: &Player, clan: Option<&ClanTag>) -> Self {
        Self {
            character: player.character,
            name: player.name.clone(),
            nation: u8::from(player.nation),
            class: u8::from(player.class),
            level: player.level,
            awake_level: player.awake_level,
            clan_name: clan.map_or_else(String::new, |clan| clan.name.clone()),
        }
    }

    /// Whether the card still shows `player`; without building another one, as this is asked every tick.
    pub fn shows(&self, player: &Player, clan: Option<&ClanTag>) -> bool {
        self.name == player.name
            && self.nation == u8::from(player.nation)
            && self.class == u8::from(player.class)
            && self.level == player.level
            && self.awake_level == player.awake_level
            && self.clan_name == clan.map_or("", |clan| clan.name.as_str())
    }
}

/// Where a character plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// The zone's main number.
    pub zone: ZoneId,
    /// The channel's number on the wire (`zone + channel - 1`, K113 Q2).
    pub wire_zone: ZoneId,
}

/// World's word about who plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sighting {
    /// A character was admitted to a channel.
    Online(CharacterId, Place),
    /// Its admission ended.
    Offline(CharacterId),
    /// Everybody who plays: earlier words were lost.
    All(Vec<(CharacterId, Place)>),
}

impl From<&PresenceUpdate> for Sighting {
    fn from(update: &PresenceUpdate) -> Self {
        match update.presence {
            Presence::Online {
                channel,
                zone_number,
                ..
            } => Self::Online(
                update.character,
                Place {
                    zone: channel.zone,
                    wire_zone: zone_number,
                },
            ),
            Presence::Offline => Self::Offline(update.character),
        }
    }
}

impl From<&[PeerCharacter]> for Sighting {
    fn from(players: &[PeerCharacter]) -> Self {
        let place = |player: &PeerCharacter| Place {
            zone: player.zone,
            wire_zone: ZoneId(player.zone_number),
        };
        Self::All(players.iter().map(|p| (p.character, place(p))).collect())
    }
}

/// A character that plays, or left a moment ago.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Its card; `None` until its instance sent one.
    pub card: Option<Card>,
    /// Where it plays; `None` until World said so.
    pub place: Option<Place>,
    /// When it left.
    left_at: Option<Instant>,
}

impl Known {
    /// Whether it is in a channel now, not on the way to one.
    pub fn is_here(&self) -> bool {
        self.left_at.is_none()
    }
}

/// What a card changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardNews {
    /// The character was not known.
    Came,
    /// Others see something else now.
    Changed,
    /// Nothing.
    Same,
}

/// The characters that play.
#[derive(Debug, Default)]
pub struct Roster {
    known: HashMap<CharacterId, Known>,
    /// By the name in lower case.
    by_name: HashMap<String, CharacterId>,
}

impl Roster {
    /// The character, if it plays.
    pub fn get(&self, character: CharacterId) -> Option<&Known> {
        self.known.get(&character)
    }

    /// The card of the character, if it plays.
    pub fn card(&self, character: CharacterId) -> Option<&Card> {
        self.get(character)?.card.as_ref()
    }

    /// The card of the character that plays under `name`, letters in any case.
    pub fn named(&self, name: &str) -> Option<&Card> {
        self.card(*self.by_name.get(&name.to_lowercase())?)
    }

    /// Takes the card an instance sent.
    pub fn take_card(&mut self, card: Card) -> CardNews {
        let character = card.character;
        let is_new = !self.known.contains_key(&character);
        let known = self.known.entry(character).or_default();
        known.left_at = None;
        if known.card.as_ref() == Some(&card) {
            return CardNews::Same;
        }
        let name = card.name.to_lowercase();
        let old = known.card.replace(card);
        if let Some(old) = &old {
            self.forget_name(old);
        }
        self.by_name.insert(name, character);
        if is_new {
            CardNews::Came
        } else {
            CardNews::Changed
        }
    }

    /// Takes World's word at `now`; the characters that were not known before.
    pub fn sight(&mut self, sighting: Sighting, now: Instant) -> Vec<CharacterId> {
        match sighting {
            Sighting::Online(character, place) => {
                if self.place(character, place) {
                    vec![character]
                } else {
                    Vec::new()
                }
            }
            Sighting::Offline(character) => {
                self.leave(character, now);
                Vec::new()
            }
            Sighting::All(players) => {
                let here: HashSet<CharacterId> = players.iter().map(|(who, _)| *who).collect();
                let left: Vec<CharacterId> = self
                    .known
                    .keys()
                    .filter(|who| !here.contains(*who))
                    .copied()
                    .collect();
                for character in left {
                    self.leave(character, now);
                }
                let mut came = Vec::new();
                for (character, place) in players {
                    if self.place(character, place) {
                        came.push(character);
                    }
                }
                came
            }
        }
    }

    /// Puts `character` at `place`; whether it was not known.
    fn place(&mut self, character: CharacterId, place: Place) -> bool {
        let is_new = !self.known.contains_key(&character);
        let known = self.known.entry(character).or_default();
        known.place = Some(place);
        known.left_at = None;
        is_new
    }

    fn leave(&mut self, character: CharacterId, now: Instant) {
        if let Some(known) = self.known.get_mut(&character) {
            known.left_at.get_or_insert(now);
        }
    }

    /// Takes out who left longer than [`LINGER`] ago.
    pub fn sweep(&mut self, now: Instant) -> Vec<(CharacterId, Option<Card>)> {
        let gone: Vec<CharacterId> = self
            .known
            .iter()
            .filter(|(_, known)| {
                known
                    .left_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= LINGER)
            })
            .map(|(character, _)| *character)
            .collect();
        gone.into_iter()
            .map(|character| {
                let card = self.known.remove(&character).and_then(|known| known.card);
                if let Some(card) = &card {
                    self.forget_name(card);
                }
                (character, card)
            })
            .collect()
    }

    fn forget_name(&mut self, card: &Card) {
        let name = card.name.to_lowercase();
        if self.by_name.get(&name) == Some(&card.character) {
            self.by_name.remove(&name);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    const A: CharacterId = CharacterId(1);
    const B: CharacterId = CharacterId(2);

    fn card(character: CharacterId, name: &str) -> Card {
        Card {
            character,
            name: name.to_owned(),
            nation: 1,
            class: 101,
            level: 60,
            awake_level: 0,
            clan_name: String::new(),
        }
    }

    fn at(zone: i32) -> Place {
        Place {
            zone: ZoneId(zone),
            wire_zone: ZoneId(zone),
        }
    }

    #[test]
    fn a_zone_change_does_not_blink_and_a_leave_ends() {
        let start = Instant::now();
        let mut roster = Roster::default();
        assert_eq!(roster.sight(Sighting::Online(A, at(7)), start), [A]);
        assert_eq!(roster.take_card(card(A, "Ayla")), CardNews::Changed);
        assert!(roster.sight(Sighting::Offline(A), start).is_empty());
        assert!(!roster.get(A).unwrap().is_here());
        let nearly = start + LINGER - Duration::from_millis(1);
        assert!(roster.sweep(nearly).is_empty());
        assert!(roster.sight(Sighting::Online(A, at(9)), nearly).is_empty());
        assert!(roster.sweep(start + LINGER).is_empty(), "it is back");
        assert_eq!(roster.get(A).unwrap().place, Some(at(9)));

        roster.sight(Sighting::Offline(A), nearly);
        let gone = roster.sweep(nearly + LINGER);
        assert_eq!(gone, [(A, Some(card(A, "Ayla")))]);
        assert!(roster.named("ayla").is_none());
    }

    /// The word about the old stay arrives after the card of the new one.
    #[test]
    fn a_late_leave_is_corrected_by_the_entry_behind_it() {
        let now = Instant::now();
        let mut roster = Roster::default();
        assert_eq!(roster.take_card(card(A, "Ayla")), CardNews::Came);
        roster.sight(Sighting::Offline(A), now);
        roster.sight(Sighting::Online(A, at(9)), now);
        assert!(roster.get(A).unwrap().is_here());
        assert!(roster.sweep(now + LINGER * 2).is_empty());
    }

    #[test]
    fn the_whole_list_corrects_what_was_lost() {
        let now = Instant::now();
        let mut roster = Roster::default();
        roster.take_card(card(A, "Ayla"));
        let came = roster.sight(Sighting::All(vec![(B, at(7))]), now);
        assert_eq!(came, [B]);
        assert_eq!(roster.sweep(now + LINGER).len(), 1);
        assert!(roster.get(A).is_none() && roster.get(B).is_some());
    }

    #[test]
    fn a_renamed_player_is_found_by_the_new_name_only() {
        let mut roster = Roster::default();
        roster.take_card(card(A, "Ayla"));
        assert_eq!(roster.take_card(card(A, "Selin")), CardNews::Changed);
        assert_eq!(roster.take_card(card(A, "Selin")), CardNews::Same);
        // Another one takes the free name; the first one's next change must not remove it.
        roster.take_card(card(B, "Ayla"));
        roster.take_card(card(A, "Derya"));
        assert_eq!(roster.named("AYLA").unwrap().character, B);
        assert_eq!(roster.named("derya").unwrap().character, A);
        assert!(roster.named("Selin").is_none());
    }
}
