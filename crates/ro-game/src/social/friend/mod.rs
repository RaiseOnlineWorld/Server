//! The friends (Phase 6 Task 14): one task ([`task`]) that holds the lists of the players in the game,
//! the open invitations and the word about who plays.
//!
//! **What the client does** (`docs/phase-6/re-friends.md`, "What the client really sends"): everything
//! goes over the clan socket. It asks for the list, invites by name, accepts the `hash` of an invitation
//! and removes an entry. There is no answer for a refusal, and the server pushes only two things: an
//! invitation, and the word that the list is another one, after which the client asks for it again.
//!
//! **The truth is the database.** A list is read when its character comes into the game and after every
//! change, whatever became of it: a friend that was renamed or deleted meanwhile, a list that another
//! character filled, a commit whose answer was lost (K145) all end the same way, and the answer to the
//! player is what the rows say. Nothing else is read or written (K171).
//!
//! **Who learns what.** Only a friend sees whether a character plays; nobody sees where (the client's
//! window shows no place). An invitation to a name that does not play, does not exist or was deleted has
//! one answer, so a name cannot be tried out further than the official game allows.
//!
//! **What is not here.** The block list belongs to the client: it shows no invitation of a blocked player
//! and tells nobody. The invitation then ends with its time, like any that is not answered.

mod requests;
mod task;

use std::fmt::Debug;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use rand::CryptoRng;
use ro_util::{CharacterId, Clock};
use tokio::sync::{mpsc, oneshot};

use super::roster::{Card, Sighting};
pub use task::spawn;

/// The numbers of the friends. All `guessed` but the open nations (plan U9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FriendRules {
    /// The most friends of a character: 100.
    pub list_limit: usize,
    /// How long an invitation can be accepted: 60 seconds.
    pub invitation_lifetime: Duration,
    /// The most invitations a character waits for at once: 5.
    pub sent_limit: usize,
    /// The most invitations that wait for one character at once: 5, so that nobody is buried in dialogs.
    pub waiting_limit: usize,
    /// The least time between two words to one player that its list changed: 5 seconds.
    pub word_interval: Duration,
    /// Whether players of the two nations can be friends: yes.
    pub across_nations: bool,
}

impl Default for FriendRules {
    fn default() -> Self {
        Self {
            list_limit: 100,
            invitation_lifetime: Duration::from_secs(60),
            sent_limit: 5,
            waiting_limit: 5,
            word_interval: Duration::from_secs(5),
            across_nations: true,
        }
    }
}

/// What a player asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FriendCommand {
    /// Its list.
    List,
    /// Ask the player of this name.
    Invite(String),
    /// Accept the invitation of this `hash`.
    Accept(String),
    /// End the friendship with this character.
    Remove(CharacterId),
}

/// A friend as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Friend {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its level.
    pub level: i32,
    /// Its class (`EPlayerClass`).
    pub class: i32,
    /// Whether it plays.
    pub is_online: bool,
    /// Since when they are friends.
    pub since: Timestamp,
}

/// What a carried out command answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FriendAnswer {
    /// The list, by character.
    List(Vec<Friend>),
    /// The player sees the invitation now.
    Asked,
    /// The two are friends.
    Added {
        /// The new friend's name; empty when the list could not be read.
        name: String,
    },
    /// The two are no friends any more.
    Removed,
}

/// Why a command was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FriendRefusal {
    /// The character that asks is not in the game.
    #[error("the character does not play")]
    NotPlaying,
    /// Nobody of that name plays.
    #[error("nobody of that name plays")]
    NotOnline,
    /// The character asked itself.
    #[error("the character asked itself")]
    Yourself,
    /// The player belongs to the other nation, and the rules keep them apart.
    #[error("the player belongs to the other nation")]
    OtherNation,
    /// They are friends already.
    #[error("they are friends already")]
    AlreadyFriends,
    /// The own list is full.
    #[error("the own list is full")]
    ListFull,
    /// The other's list is full.
    #[error("the other's list is full")]
    TheirListFull,
    /// An invitation to that player still waits.
    #[error("an invitation to that player still waits")]
    StillWaiting,
    /// The character waits for too many answers.
    #[error("too many invitations wait for an answer")]
    TooManySent,
    /// Too many invitations wait for the other.
    #[error("too many invitations wait for the player")]
    TooManyWaiting,
    /// The invitation is not there: answered, too old, or somebody else's.
    #[error("there is no such invitation")]
    NoInvitation,
    /// They are not friends.
    #[error("they are not friends")]
    NotFriends,
    /// The database did not take it.
    #[error("not carried out")]
    Failed,
    /// Too much at once.
    #[error("busy")]
    Busy,
    /// The server shuts down.
    #[error("the service is closing")]
    Closing,
    /// The change may stand or not; the next list shows it.
    #[error("the outcome is unknown")]
    Unknown,
}

impl FriendRefusal {
    /// The line the player reads (our own words, `guessed`).
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotPlaying => "Not possible while you change the zone.",
            Self::NotOnline => "The player is not online.",
            Self::Yourself => "You cannot add yourself.",
            Self::OtherNation => "You cannot add a player of the other nation.",
            Self::AlreadyFriends => "This player is already your friend.",
            Self::ListFull => "Your friend list is full.",
            Self::TheirListFull => "The friend list of this player is full.",
            Self::StillWaiting => "This player has not answered yet.",
            Self::TooManySent => "Wait for an answer to your other requests first.",
            Self::TooManyWaiting => "This player has too many open requests.",
            Self::NoInvitation => "This friend request is no longer valid.",
            Self::NotFriends => "This player is not your friend.",
            Self::Failed | Self::Busy => "Not possible now. Try again in a moment.",
            Self::Closing => "The server is shutting down.",
            Self::Unknown => "The result is being checked. Open the list again to see it.",
        }
    }
}

/// An invitation on its way to the player who is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    /// The name of who asks.
    pub name: String,
    /// The text the client sends back to accept.
    pub hash: String,
}

/// The way to the clan sockets. Never waits.
pub trait FriendSocket: Send + Sync + Debug {
    /// Shows `invitation` to the player `to`; `false` when it has no clan socket.
    fn invite(&self, to: CharacterId, invitation: &Invitation) -> bool;

    /// Tells the player `to` that its list changed. A player without a clan socket asks for the list when
    /// it opens one.
    fn list_changed(&self, to: CharacterId);
}

type Reply = oneshot::Sender<Result<FriendAnswer, FriendRefusal>>;

#[derive(Debug)]
enum Message {
    Ask(CharacterId, FriendCommand, Reply),
    Card(Card),
    Sighting(Sighting),
    Stop(oneshot::Sender<()>),
}

/// The address of the friends. Cheap to clone.
#[derive(Debug, Clone)]
pub struct FriendHandle {
    tx: mpsc::Sender<Message>,
}

impl FriendHandle {
    /// Carries out `command` of `by` and waits for the end. Only outside a tick.
    ///
    /// # Errors
    /// Why it was not carried out.
    pub async fn ask(
        &self,
        by: CharacterId,
        command: FriendCommand,
    ) -> Result<FriendAnswer, FriendRefusal> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Message::Ask(by, command, reply))
            .await
            .map_err(|_| FriendRefusal::Closing)?;
        // The task ended with the command in it.
        answer.await.unwrap_or(Err(FriendRefusal::Unknown))
    }

    /// Takes a player's card, without waiting; `false` when it was not taken and has to be sent again.
    #[must_use]
    pub fn card(&self, card: Card) -> bool {
        self.tx.try_send(Message::Card(card)).is_ok()
    }

    /// Takes World's word about who plays. It waits for room: this word is not repeated.
    pub async fn sighting(&self, sighting: Sighting) {
        // A closed task needs no word.
        let _ = self.tx.send(Message::Sighting(sighting)).await;
    }

    /// Refuses new commands from now on and waits for the running changes.
    pub async fn stop(&self) {
        let (done, stopped) = oneshot::channel();
        if self.tx.send(Message::Stop(done)).await.is_ok() {
            let _ = stopped.await;
        }
    }
}

/// What the friends need from outside.
pub struct FriendDeps<R> {
    /// The lists.
    pub repo: Arc<R>,
    /// The way to the players' windows.
    pub socket: Arc<dyn FriendSocket>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// Draws the names of invitations.
    pub rng: Box<dyn CryptoRng + Send>,
    /// The numbers.
    pub rules: FriendRules,
    /// The messages that wait for the task.
    pub queue: NonZeroUsize,
}
