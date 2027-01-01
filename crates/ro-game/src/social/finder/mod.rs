//! The party board (Phase 6 Task 8): who looks for a party and which leader looks for members. Memory
//! only; a restart empties it.
//!
//! **What the client does** (`docs/phase-6/re-party.md`, "The party board: the clan socket"): it reads,
//! enters and leaves the board over the clan socket. The button of an entry sends one of two RPC-side
//! requests: a normal party invitation to a player that looks for a party, or
//! `Server_SeekPartyCanYouAddMeRequest` to a leader, which only asks. **Nobody joins from the board**: the
//! one way into a party is an accepted invitation, which World judges ([`crate::party`]: a free place, the
//! nation, no other party).
//!
//! **An entry is true as long as it stands** ([`board`]). It ends when its player leaves the game, joins a
//! party, loses the lead, or has no place left; name, level, class, zone and members are looked up when a
//! page is shown. Level and class of who asks are compared when it asks. What the client says about
//! itself (its role, zone and members) is not read.
//!
//! **The mark over the head** (`isPartySeeking`) follows the board: the player's instance is told the
//! state ([`Word::State`]), again until it arrived. The client's own `ServerChangeSeekParty` changes
//! nothing but the end of the entry.

pub mod board;

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use ro_protocol::enums::EFindPartyType;
use ro_util::{CharacterId, Clock, ZoneId};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

pub use self::board::Board;
use super::companions::WhisperTo;
use super::roster::{Card, Sighting};
use super::{Asker, Receipt, Route, SocialInput};
use crate::party::{PartyUpdate, PartyView};

/// How often the board looks for what is over and sends again what was lost.
const CLOCK: Duration = Duration::from_secs(1);

/// The numbers of the party board. All `guessed` but the size of a party.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinderRules {
    /// The members of a full party: 8 (client text "{1}/8"), the same value as
    /// [`crate::party::PartyRules::maximum_members`].
    pub party_size: usize,
    /// Entries of a page: 10, by which the client divides its old list.
    pub page_size: NonZeroUsize,
    /// The longest title: 60 characters. The window takes 40 (client text C4) and the client puts
    /// "[Leader] " in its own language before them.
    pub title_length: usize,
    /// How long a leader is not asked by the same player again: 30 seconds.
    pub asked_lifetime: Duration,
    /// The most open questions of one player, and to one leader: 5.
    pub asked_limit: usize,
}

impl Default for FinderRules {
    fn default() -> Self {
        Self {
            party_size: 8,
            page_size: NonZeroUsize::MIN.saturating_add(9),
            title_length: 60,
            asked_lifetime: Duration::from_secs(30),
            asked_limit: 5,
        }
    }
}

/// A new entry as the client typed it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    /// Its text.
    pub title: String,
    /// What the party is for (`EFindPartyType`).
    pub purpose: i64,
    /// The class looked for: 0 every class, 1 warrior, 2 rogue, 3 mage, 4 priest.
    pub class: i64,
    /// Lowest level looked for.
    pub min_level: i64,
    /// Highest level looked for; 0 is no limit.
    pub max_level: i64,
}

/// What a client looks for. A default filter shows everything.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    /// The page, from 1.
    pub page: i64,
    /// Text in the title or the name.
    pub text: String,
    /// The name of a zone; "All" or nothing for every zone.
    pub zone: String,
    /// Lowest level of the player.
    pub min_level: i64,
    /// Highest level of the player; 0 is no limit.
    pub max_level: i64,
}

/// An entry as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The player.
    pub card: Card,
    /// Its text.
    pub title: String,
    /// What the party is for.
    pub purpose: EFindPartyType,
    /// The class looked for ([`Draft::class`]).
    pub class: u8,
    /// Lowest level looked for.
    pub min_level: i32,
    /// Highest level looked for; 0 is no limit.
    pub max_level: i32,
    /// The player leads a party and looks for members; otherwise it looks for a party.
    pub is_leader: bool,
    /// The zone it is in, as the wire numbers it.
    pub zone: ZoneId,
    /// The name of that zone.
    pub zone_name: String,
    /// The members of its party, 1 without one.
    pub members: usize,
    /// The members of a full party.
    pub places: usize,
}

impl Entry {
    /// The state of its player: an entry stands, so never [`SeekState::None`].
    pub fn state(&self) -> SeekState {
        if self.is_leader {
            SeekState::ForMembers
        } else {
            SeekState::ForParty
        }
    }
}

/// A page of the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The own entry, if there is one, then the others.
    pub entries: Vec<Entry>,
    /// How many pages there are, at least 1.
    pub pages: usize,
}

/// Whether a player has an entry (`isPartySeeking`, `seek_open`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum SeekState {
    /// It has none.
    #[default]
    None = 0,
    /// It leads a party and looks for members.
    ForMembers = 1,
    /// It looks for a party.
    ForParty = 2,
}

impl From<SeekState> for u8 {
    fn from(state: SeekState) -> Self {
        match state {
            SeekState::None => 0,
            SeekState::ForMembers => 1,
            SeekState::ForParty => 2,
        }
    }
}

/// What the board tells a player's instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// The player's state.
    State(SeekState),
    /// The player of this card asks this leader to be taken in.
    Asks(Box<Card>),
    /// A request of the player was refused.
    Refused(FinderRefusal),
    /// Whether the player it wants to whisper to plays; not about the board, which knows everybody's card.
    Whisper {
        /// The other player; `None`: it does not play.
        card: Option<Box<Card>>,
        /// What was asked.
        to: Box<WhisperTo>,
    },
}

/// Why a request was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FinderRefusal {
    /// The character is not in a zone now.
    #[error("the character does not play")]
    NotPlaying,
    /// The character is in a party (client text C12).
    #[error("the character is in a party")]
    InParty,
    /// The party has no free place.
    #[error("the party is full")]
    PartyFull,
    /// The title is empty or too long.
    #[error("the title is empty or too long")]
    BadTitle,
    /// The request makes no sense.
    #[error("the request is not valid")]
    Invalid,
    /// The entry is not there any more.
    #[error("there is no such entry")]
    NoEntry,
    /// The leader is in another zone.
    #[error("the leader is in another zone")]
    OtherZone,
    /// The level is not looked for.
    #[error("the level is not looked for")]
    WrongLevel,
    /// The class is not looked for.
    #[error("the class is not looked for")]
    WrongClass,
    /// The leader was asked and has not answered.
    #[error("the leader was asked already")]
    StillWaiting,
    /// Too many open questions.
    #[error("too many open questions")]
    TooMany,
    /// Too much at once.
    #[error("busy")]
    Busy,
}

impl FinderRefusal {
    /// The line the player reads (`guessed`, except the two the client has itself).
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotPlaying => "Not possible while you change the zone.",
            Self::InParty => "You cannot use this function. Because you are already in a party!",
            Self::PartyFull => "Your party is full.",
            Self::BadTitle => "Write a shorter text for your entry.",
            Self::Invalid => "The request is not valid.",
            Self::NoEntry => "This entry is no longer on the board.",
            Self::OtherZone => "You cannot use this function. Because other user not in your zone!",
            Self::WrongLevel => "This party looks for another level.",
            Self::WrongClass => "This party looks for another class.",
            Self::StillWaiting => "You have already asked this party.",
            Self::TooMany => "Too many requests are open. Try again in a moment.",
            Self::Busy => "Not possible now. Try again in a moment.",
        }
    }
}

type Reply<T> = oneshot::Sender<Result<T, FinderRefusal>>;

#[derive(Debug)]
enum Message {
    Publish(CharacterId, Draft, Reply<()>),
    Withdraw(CharacterId, Reply<bool>),
    Search(CharacterId, Filter, Reply<Page>),
    State(CharacterId, Reply<SeekState>),
    AskLeader(Asker, CharacterId),
    Whisper(Asker, Box<WhisperTo>),
    TakeOff(CharacterId),
    Card(Card),
    Sighting(Sighting),
    Party(PartyUpdate),
    AllParties(Vec<PartyView>),
}

/// The address of the party board. Cheap to clone.
#[derive(Debug, Clone)]
pub struct FinderHandle {
    tx: mpsc::Sender<Message>,
}

impl FinderHandle {
    async fn ask<T>(&self, message: impl FnOnce(Reply<T>) -> Message) -> Result<T, FinderRefusal> {
        let (reply, answer) = oneshot::channel();
        let sent = self.tx.send(message(reply)).await;
        sent.map_err(|_| FinderRefusal::Busy)?;
        answer.await.unwrap_or(Err(FinderRefusal::Busy))
    }

    /// Enters `by`, or replaces its entry ([`Board::publish`]).
    ///
    /// # Errors
    /// Why not.
    pub async fn publish(&self, by: CharacterId, draft: Draft) -> Result<(), FinderRefusal> {
        self.ask(|reply| Message::Publish(by, draft, reply)).await
    }

    /// Takes the entry of `by` off; whether there was one.
    ///
    /// # Errors
    /// The board has ended.
    pub async fn withdraw(&self, by: CharacterId) -> Result<bool, FinderRefusal> {
        self.ask(|reply| Message::Withdraw(by, reply)).await
    }

    /// A page of the board ([`Board::search`]).
    ///
    /// # Errors
    /// The character does not play.
    pub async fn search(&self, by: CharacterId, filter: Filter) -> Result<Page, FinderRefusal> {
        self.ask(|reply| Message::Search(by, filter, reply)).await
    }

    /// Whether `by` has an entry.
    ///
    /// # Errors
    /// The board has ended.
    pub async fn state(&self, by: CharacterId) -> Result<SeekState, FinderRefusal> {
        self.ask(|reply| Message::State(by, reply)).await
    }

    /// `by` asks a leader, from its tick: it never waits. A refusal comes back as [`Word::Refused`];
    /// `false` when the board's queue is full, and the caller tells the player.
    #[must_use]
    pub fn ask_leader(&self, by: Asker, leader: CharacterId) -> bool {
        self.tx.try_send(Message::AskLeader(by, leader)).is_ok()
    }

    /// `by` asks whether a player plays, from its tick: it never waits. The answer is [`Word::Whisper`];
    /// `false` when the board's queue is full.
    #[must_use]
    pub fn whisper(&self, by: Asker, to: Box<WhisperTo>) -> bool {
        self.tx.try_send(Message::Whisper(by, to)).is_ok()
    }

    /// The client says that `by` looks for nobody any more, from its tick. Lost with a full queue: the
    /// client says the same over the socket.
    pub fn take_off(&self, by: CharacterId) {
        let _ = self.tx.try_send(Message::TakeOff(by));
    }

    /// Takes a player's card, without waiting; `false` when it has to be sent again.
    #[must_use]
    pub fn card(&self, card: Card) -> bool {
        self.tx.try_send(Message::Card(card)).is_ok()
    }

    /// Takes World's word about who plays.
    pub async fn sighting(&self, sighting: Sighting) {
        // A closed board needs no word.
        let _ = self.tx.send(Message::Sighting(sighting)).await;
    }

    /// Takes a change of a party.
    pub async fn party(&self, update: PartyUpdate) {
        let _ = self.tx.send(Message::Party(update)).await;
    }

    /// Takes every party there is: changes were lost.
    pub async fn all_parties(&self, parties: Vec<PartyView>) {
        let _ = self.tx.send(Message::AllParties(parties)).await;
    }
}

/// Starts the task of `board`. It ends when every handle is gone. `route` leads to the instances: World.
pub fn spawn(
    mut board: Board,
    route: Arc<dyn Route>,
    clock: Arc<dyn Clock>,
    queue: NonZeroUsize,
) -> (FinderHandle, JoinHandle<()>) {
    let (tx, mut asked) = mpsc::channel(queue.get());
    let (lost_tx, mut lost) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        let mut ticks = tokio::time::interval(CLOCK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            // A lost state waits for the next tick: the queue that lost it is full now.
            let is_tick = tokio::select! {
                biased;
                _ = ticks.tick() => true,
                message = asked.recv() => match message {
                    Some(message) => {
                        on_message(&mut board, &*route, message, clock.now());
                        false
                    }
                    None => break,
                },
            };
            if is_tick {
                board.sweep(clock.now());
                while let Ok(character) = lost.try_recv() {
                    board.untold(character);
                }
            }
            for (character, word) in board.take_words() {
                let receipt = match &word {
                    Word::State(_) => Some(Receipt::new(character, lost_tx.clone())),
                    Word::Asks(_) | Word::Refused(_) | Word::Whisper { .. } => None,
                };
                route.deliver(character, None, SocialInput::Finder(word, receipt));
            }
        }
    });
    (FinderHandle { tx }, task)
}

fn on_message(board: &mut Board, route: &dyn Route, message: Message, now: std::time::Instant) {
    // An asker may have given up: its answer is dropped.
    match message {
        Message::Publish(by, draft, reply) => {
            let _ = reply.send(board.publish(by, draft));
        }
        Message::Withdraw(by, reply) => {
            let _ = reply.send(Ok(board.withdraw(by)));
        }
        Message::Search(by, filter, reply) => {
            let _ = reply.send(board.search(by, &filter));
        }
        Message::State(by, reply) => {
            let _ = reply.send(Ok(board.state(by)));
        }
        Message::AskLeader(by, leader) => {
            if let Err(reason) = board.ask_leader(by.character, leader, now) {
                tracing::debug!(character_id = by.character.0, %reason, "leader not asked");
                let word = SocialInput::Finder(Word::Refused(reason), None);
                route.deliver(by.character, Some(by.admission), word);
            }
        }
        Message::Whisper(by, to) => {
            let card = board.player(CharacterId(i64::from(to.id)));
            let card = card.map(|card| Box::new(card.clone()));
            let word = SocialInput::Finder(Word::Whisper { card, to }, None);
            route.deliver(by.character, Some(by.admission), word);
        }
        Message::TakeOff(by) => {
            board.withdraw(by);
        }
        Message::Card(card) => board.take_card(card),
        Message::Sighting(sighting) => board.sight(sighting, now),
        Message::Party(update) => board.party(&update),
        Message::AllParties(parties) => board.all_parties(&parties),
    }
}

/// The names of the zones, for [`Board::new`].
pub fn zone_names<'a>(
    zones: impl IntoIterator<Item = &'a ro_content::ZoneDefinition>,
) -> HashMap<ZoneId, String> {
    zones
        .into_iter()
        .map(|zone| (zone.zone_id, zone.zone_name.clone()))
        .collect()
}
