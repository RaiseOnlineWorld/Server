//! The ways between the owners and the instances ([`super`]): ports into an owner that never wait, and the
//! route through World into the instance that plays a character.

use std::fmt::Debug;
use std::sync::Arc;

use ro_protocol::tcp::ChatItemLink;
use ro_util::CharacterId;
use tokio::sync::{mpsc, watch};

use super::clan::ClanEvent;
use super::clan::bank_desk::BankWord;
use super::market::{MarketCommand, Merchants, Shelf};
use super::{ClanCommand, ClanTag, PointPayment, ShowPort, SocialPayment, SocialRefusal};
use crate::world::{AdmissionId, WorldHandle};

/// A player as its instance names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asker {
    /// The character.
    pub character: CharacterId,
    /// Its admission: an answer never reaches a later one.
    pub admission: AdmissionId,
}

/// The number an instance gives a request of a player it follows until its end (P9-293): a refusal names it, so
/// the refusal of a request that already ended is not taken for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AskId(pub u64);

impl AskId {
    /// The number after this one.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// The way of a tick into an owner: it never waits. `false`: the owner's queue is full or closed, and the
/// caller tells the player ([`SocialRefusal::Busy`]) or tries again on the next tick.
pub trait Port<C>: Send + Sync + Debug {
    /// Sends `command` of `by`. A refusal comes back as [`SocialInput::Refused`] or
    /// [`SocialInput::MarketRefused`].
    #[must_use]
    fn send(&self, by: Asker, command: C) -> bool;

    /// [`Self::send`] of the request `ask` its instance follows: a refusal of it names `ask`
    /// ([`SocialInput::MarketRefused`]). A port that cannot carry the number sends the command alone.
    #[must_use]
    fn send_asked(&self, by: Asker, command: C, ask: AskId) -> bool {
        let _ = ask;
        self.send(by, command)
    }

    /// `by` is in its instance now: the owner answers with its projection.
    #[must_use]
    fn entered(&self, by: Asker) -> bool;

    /// Sends `command` of the server about `by`, who may play nowhere: nobody hears its answer or its refusal.
    /// `false`: the owner's queue is full or closed, or the port carries no such command (the default).
    #[must_use]
    fn send_unheard(&self, by: CharacterId, command: C) -> bool {
        let _ = (by, command);
        false
    }
}

/// The owners an instance can reach. The tasks of the friends, the finder and the market add theirs.
#[derive(Debug, Clone)]
pub struct ActorPorts {
    /// The clans.
    pub clan: Arc<dyn Port<ClanCommand>>,
    /// The items shown to a party, a clan or an alliance.
    pub shows: Arc<dyn ShowPort>,
    /// The market.
    pub market: Arc<dyn Port<MarketCommand>>,
    /// The merchants that stand in the world ([`super::market::Market::merchants`]).
    pub merchants: watch::Receiver<Merchants>,
    /// The rules of the market, the same value its owner has: the instance judges an offer by them before
    /// the market is asked (P9-293).
    pub rules: super::market::MarketRules,
}

/// What an instance gets for one of its players.
#[derive(Debug)]
pub enum SocialInput {
    /// The character's side of a payment is asked for.
    Pay(Box<SocialPayment>),
    /// Points of the character are asked for.
    PayPoints(Box<PointPayment>),
    /// Something happened that no projection shows.
    Event(SocialEvent),
    /// The state of the player changed, or it just entered.
    Update(Projection),
    /// A request the instance sent for the player was refused.
    Refused(SocialRefusal),
    /// The same of a request to the market: the window that waits for it has to hear. With the number of the
    /// request when the instance sent one ([`Port::send_asked`]).
    MarketRefused(SocialRefusal, Option<AskId>),
    /// The player whispered to somebody who is not online.
    NotOnline,
    /// Another service refused what a punishment forbids (Phase 6 Task 19): the player reads why.
    Forbidden(crate::moderation::punishment::Forbidden),
    /// An answer for the window of the Clan Bank.
    Bank(BankWord),
    /// A member of the player's party, clan or alliance shows an item.
    Item(Arc<ChatItemLink>),
    /// A word of the party board, with a receipt when it has to arrive.
    Finder(super::finder::Word, Option<Receipt>),
}

impl SocialInput {
    /// The character is not where this was sent. A payment is refused. A projection is not missed: the
    /// next instance asks for the state once the player is in.
    pub fn absent(self) {
        match self {
            Self::Pay(payment) => payment.ticket.refuse(SocialRefusal::NotPlaying),
            Self::PayPoints(payment) => payment.ticket.refuse(SocialRefusal::NotPlaying),
            Self::Update(projection) => {
                projection.take();
            }
            Self::Refused(_)
            | Self::MarketRefused(..)
            | Self::Event(_)
            | Self::NotOnline
            | Self::Forbidden(_)
            | Self::Bank(_)
            | Self::Item(_) => {}
            // The next instance sends the player's card and is told the state then.
            Self::Finder(_, receipt) => {
                if let Some(receipt) = receipt {
                    receipt.arrived();
                }
            }
        }
    }
}

/// What a player hears of a service once and only while it plays: nothing depends on its arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialEvent {
    /// Of a clan.
    Clan(ClanEvent),
}

/// A [`SocialInput`] on its way to the admission that plays the character.
#[derive(Debug)]
pub struct SocialDelivery {
    /// The player.
    pub to: Asker,
    /// What it gets.
    pub input: SocialInput,
}

/// The state of a player in one social service, whole.
#[derive(Debug, Clone, PartialEq)]
pub enum SocialUpdate {
    /// Its clan; `None` without one.
    Clan(Option<Arc<ClanTag>>),
    /// Its merchant, its listings and its My Orders box.
    Market(Arc<Shelf>),
}

/// A [`SocialUpdate`] with its version and the word that it arrived.
#[derive(Debug)]
pub struct Projection {
    version: u64,
    update: SocialUpdate,
    receipt: Receipt,
}

impl Projection {
    /// The state `update` as of `version`.
    pub fn new(version: u64, update: SocialUpdate, receipt: Receipt) -> Self {
        Self {
            version,
            update,
            receipt,
        }
    }

    /// The state, left in place: World notes the clan it shows for the channel placement (K298 (3)).
    pub(crate) fn update(&self) -> &SocialUpdate {
        &self.update
    }

    /// The version and the state: it arrived.
    pub fn take(self) -> (u64, SocialUpdate) {
        self.receipt.arrived();
        (self.version, self.update)
    }
}

/// Tells the owner that a projection was lost on the way, when it is dropped (a full queue).
#[derive(Debug)]
pub struct Receipt(Option<(CharacterId, mpsc::UnboundedSender<CharacterId>)>);

impl Receipt {
    /// The receipt of a projection of `character`; its loss goes to `lost`.
    pub fn new(character: CharacterId, lost: mpsc::UnboundedSender<CharacterId>) -> Self {
        Self(Some((character, lost)))
    }

    /// It arrived.
    pub(crate) fn arrived(mut self) {
        self.0 = None;
    }
}

impl Drop for Receipt {
    fn drop(&mut self) {
        if let Some((character, lost)) = self.0.take() {
            // The owner may be gone (shutdown).
            let _ = lost.send(character);
        }
    }
}

/// The way of an owner to the instance that plays a character.
pub trait Route: Send + Sync + Debug {
    /// Sends `input` to the player `to`, to the admission `admission` only when it is named. Never waits;
    /// what cannot be delivered is dropped, and its ticket or receipt says so.
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput);
}

impl Route for WorldHandle {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        self.try_social(to, admission, input);
    }
}
