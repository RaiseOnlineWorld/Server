//! The social services: clans, friends, the party finder and the market (Phase 6 Task 4). Each has one
//! owner, a tokio task that holds its state and decides ([`actor`]); instances and sockets only ask.
//!
//! **The way of a payment.** Some requests move something of a character and something of the owner's at
//! once: a donation, a founding, a sale, a purchase. Whether a client asked through a socket or through an
//! RPC, the way is one:
//!
//! 1. The owner judges the request, reserves its objects (a clan, a listing) and sends the character's
//!    instance a [`SocialPayment`]: what the character gives and gets ([`CharacterSide`]), what changes on
//!    the owner's side ([`SocialChange`]) and a [`Ticket`].
//! 2. World passes it to the admission that plays now ([`crate::world::WorldHandle::try_social`]).
//! 3. The instance checks the bag and the gold, locks them, and queues **one record with both sides** in
//!    the character's own persistence queue. It knows nothing of clans or listings.
//! 4. The writer applies the record in one database transaction and answers twice: the instance changes
//!    the bag, and the ticket tells the owner, which changes its state and answers who asked.
//!
//! Points go the same way ([`PointPayment`]): the instance takes them out of the player's hands at once
//! ([`crate::player::points`]) and gives them back when the payment was refused.
//!
//! Nobody waits inside a tick, and only the database transaction decides.
//!
//! **Every payment has one end.** The ticket travels with the payment and tells the owner what became of
//! it, whoever drops it:
//!
//! | What happens | The owner hears | Then |
//! |---|---|---|
//! | the character plays nowhere, or changes the zone | refused | the reservation ends, nothing was written |
//! | World's or the instance's queue is full, the instance ends | refused (the dropped ticket) | the same |
//! | the bag or the gold does not cover it, the persistence queue is full | refused | the same |
//! | the player leaves after the record was queued | what the writer says | the record is before the final save in the character's queue |
//! | the database refuses the record | refused | nothing was written; the owner reads its rows again |
//! | nobody knows whether it committed | unknown | the objects are frozen until their rows were read again; the record is never tried again (K145) |
//!
//! So no reservation needs a timeout, and none can outlive its payment.
//!
//! **Projections.** An instance holds a read-only copy of what it needs of its players, for clans the
//! [`ClanTag`]. The owner sends the whole state, never a difference, with a version: an older one is
//! dropped. It is sent when it changes, when the instance reports that the player is in ([`Port::entered`]:
//! a change made while the player was between two instances is in that answer), and again when a full queue
//! lost it ([`Receipt`]).
//!
//! **No circle.** World and the instances never wait for an owner: they send with `try_send`. An owner
//! never waits for World or for an instance either.
//!
//! **Friends and the party board** ([`friend`], [`finder`]) have tasks of their own kind: no character pays
//! for anything there, so they need none of the above but the way to an instance. [`companions`] joins them
//! to World and the instances.
//!
//! **A service without an owner task**, such as the web shop, uses the same path with
//! [`Ticket::alone`]: the payment and one receiver for its end.

pub mod actor;
pub mod clan;
pub mod companions;
mod desk;
pub mod finder;
pub mod friend;
mod group;
pub mod market;
mod payment;
mod port;
mod refusal;
pub mod roster;
mod show;
mod ticket;

pub use clan::{ClanAnswer, ClanCommand, ClanHandle, ClanTag};
pub use group::{Asking, Group, GroupScope, GroupSource, Groups};
pub use market::{MarketAnswer, MarketCommand, MarketHandle};
pub use payment::{
    CharacterSide, Committing, Handing, NoSocial, PointPayment, PointPrice, SocialChange,
    SocialCommit, SocialCommitted, SocialPayment, SocialRecord, SocialRepos,
};
pub use port::{
    ActorPorts, AskId, Asker, Port, Projection, Receipt, Route, SocialDelivery, SocialEvent,
    SocialInput, SocialUpdate,
};
pub use refusal::SocialRefusal;
pub use show::{ItemShows, ShowPort, ShownItem, spawn_item_shows};
pub use ticket::{PaymentEnd, PaymentOutcome, RequestId, Ticket};
