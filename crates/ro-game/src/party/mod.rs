//! Parties (plan Phase 5 Task 7): who plays together, on every zone and channel of the server.
//!
//! **Ownership.** World owns the one [`PartyBook`], in memory only (K171); a server restart ends every
//! party. An instance holds a read-only copy of the parties of its own players (`instance::party`).
//!
//! **One path to an instance.** World queues `InstanceInput::Party` into the inbound queue of each
//! instance that holds a member, from its own task and without waiting, so the inputs of one instance
//! arrive in the order the book changed. A queue that is full loses the input; World remembers which
//! characters it was about and sends their state ([`PartyInput::State`]) as soon as the queue takes it
//! (`world::party`). An instance asks for the same state when a player enters ([`PartyCommand::Resync`]).
//!
//! **One path to World.** A tick sends its commands through [`PartyPort`], which never waits
//! (R-ARCH-1). A refused command comes back as [`PartyInput::Refused`].
//!
//! The server's checks, their order, the times and what a refusal looks like are not in the client
//! (`docs/phase-6/re-party.md`), so every number of [`PartyRules`] but the size is `guessed`.

mod book;
pub mod durations;
pub mod meter;
pub mod share;
pub mod wire;

pub use book::{PartyBook, RoomTeam};

use crate::instance::InputIndex;
use crate::player::Player;
use crate::unit::PlayerId;
use crate::world::ChannelKey;
use ro_util::CharacterId;
use std::time::Duration;

/// The id of a party, given out by the [`PartyBook`] at the first invite and never used again while the
/// server runs. The wire carries it as it is; −1 there is no party (`PlayerPartId`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartyId(pub i32);

/// The numbers of the party rules. The server takes them from the section `[party]` of its settings
/// (P9-294); the default is what the committed settings hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyRules {
    /// The most members of a party: 8 (official).
    pub maximum_members: usize,
    /// How long an invite can be accepted: 30 seconds (`guessed`).
    pub invite_lifetime: Duration,
    /// How long a member that is not in the game keeps its place: 60 seconds (K223 (3), `guessed`).
    pub absence_grace: Duration,
    /// The least time between two reports of one member's health and mana to World: 2 seconds
    /// (`guessed`).
    pub vitals_interval: Duration,
}

impl Default for PartyRules {
    fn default() -> Self {
        Self {
            maximum_members: 8,
            invite_lifetime: Duration::from_secs(30),
            absence_grace: Duration::from_secs(60),
            vitals_interval: Duration::from_secs(2),
        }
    }
}

/// The changing values of a member that its party frame shows (`MMOPartyFrame`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PartyVitals {
    /// Maximum HP.
    pub max_hp: i32,
    /// Current HP.
    pub hp: i32,
    /// Maximum MP.
    pub max_mp: i32,
    /// Current MP.
    pub mp: i32,
    /// A worn piece needs a repair.
    pub needs_equipment_repair: bool,
    /// A weapon needs a repair.
    pub needs_weapon_repair: bool,
}

/// A member of a party, as every other member sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyMember {
    /// The character.
    pub character: CharacterId,
    /// The character id on the wire (`MMOPartyFrame.PlayerID`), checked when the member is built.
    pub player_id: i32,
    /// Its name.
    pub name: String,
    /// Its class (`EPlayerClass`).
    pub class: u8,
    /// Its level.
    pub level: u8,
    /// Its awakening level.
    pub awake_level: u8,
    /// Where it plays; `None` while it is not in the game. World fills it: what an instance sends
    /// here is not read.
    pub channel: Option<ChannelKey>,
    /// Its health and mana, the last known ones while it is not in the game.
    pub vitals: PartyVitals,
}

impl PartyMember {
    /// The character id on the wire.
    ///
    /// # Errors
    /// [`PartyRefusal::IdBeyondWire`] for an id that no `i32` holds: such a character can be in no
    /// party.
    pub fn wire_id(character: CharacterId) -> Result<i32, PartyRefusal> {
        i32::try_from(character.0).map_err(|_| PartyRefusal::IdBeyondWire)
    }

    /// `player` as a member. A level beyond the byte is shown as the byte's limit.
    ///
    /// # Errors
    /// [`PartyRefusal::IdBeyondWire`], see [`Self::wire_id`].
    pub fn of(player: &Player) -> Result<Self, PartyRefusal> {
        Ok(Self {
            character: player.character,
            player_id: Self::wire_id(player.character)?,
            name: player.name.clone(),
            class: u8::from(player.class),
            level: wire_level(player.level),
            awake_level: wire_level(player.awake_level),
            channel: None,
            vitals: PartyVitals::of(player),
        })
    }

    /// Whether the member still shows the name, class, level and awakening level of `player`; without
    /// building the member, as this is asked every tick.
    pub fn shows(&self, player: &Player) -> bool {
        self.name == player.name
            && self.class == u8::from(player.class)
            && self.level == wire_level(player.level)
            && self.awake_level == wire_level(player.awake_level)
    }

    /// Whether `other` shows the same name, class, level and awakening level.
    pub fn same_facts(&self, other: &Self) -> bool {
        (self.class, self.level, self.awake_level) == (other.class, other.level, other.awake_level)
            && self.name == other.name
    }
}

impl PartyVitals {
    /// The values of `player` now.
    pub fn of(player: &Player) -> Self {
        Self {
            max_hp: player.unit.max_health,
            hp: player.unit.health,
            max_mp: player.unit.max_mana,
            mp: player.unit.mana,
            needs_equipment_repair: player.repair.equipment,
            needs_weapon_repair: player.repair.weapon,
        }
    }
}

/// A level as a member's byte, at the byte's limits beyond them.
fn wire_level(level: i32) -> u8 {
    u8::try_from(level.max(0)).unwrap_or(u8::MAX)
}

/// What a player's instance asks of the parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyCommand {
    /// Invite a player. `mixed_nations`: the inviter's zone lets both nations play in one party
    /// (official for the Crystal Fortress War, Phase 7).
    Invite {
        /// The invited character.
        to: CharacterId,
        /// Whether the other nation may be invited too.
        mixed_nations: bool,
    },
    /// Accept the open invite; the id is the one the client echoes.
    Accept(PartyId),
    /// Decline the open invite.
    Decline(PartyId),
    /// Leave the party.
    Leave,
    /// The leader removes a member.
    Kick(CharacterId),
    /// The leader hands the party over.
    Promote(CharacterId),
    /// The leader ends the party.
    Disband,
    /// The sender's name, class, level or awakening level changed: `by` carries the new ones.
    Refresh,
    /// The sender's health or mana changed.
    Vitals(PartyVitals),
    /// Send the sender's instance the sender's state ([`PartyInput::State`]).
    Resync,
    /// The sender entered a room whose event forms the parties itself (Crystal Fortress War, RE E3): it joins the
    /// party of its `team` in that room ([`PartyBook::join_room_party`]). The instance sends it, never the client.
    JoinRoomParty {
        /// The sender's team in the room (1 or 2).
        team: u8,
    },
}

impl PartyCommand {
    /// Whether the player itself asked for it, so that a refusal is told to it.
    pub const fn is_request(&self) -> bool {
        !matches!(
            self,
            Self::Refresh | Self::Vitals(_) | Self::Resync | Self::JoinRoomParty { .. }
        )
    }
}

/// Why a party changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyCause {
    /// A player accepted its invite.
    Joined,
    /// A member left.
    Left,
    /// The leader removed a member.
    Kicked,
    /// A member that was not in the game did not come back in time.
    Lost,
    /// The leader handed the party over.
    Promoted,
    /// A member's name, class, level or awakening level changed.
    Refreshed,
    /// A member entered a channel or is not in the game any more; it keeps its place.
    Moved,
}

impl PartyCause {
    /// Whether the member the change is about is no member any more.
    pub const fn is_departure(self) -> bool {
        matches!(self, Self::Left | Self::Kicked | Self::Lost)
    }
}

/// Why a party ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyEnd {
    /// The leader disbanded it.
    Disbanded,
    /// One member was left.
    TooFew,
}

/// A party as its members see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyView {
    /// Its id.
    pub id: PartyId,
    /// Its leader, always one of [`Self::members`].
    pub leader: CharacterId,
    /// Its members, the longest-standing first.
    pub members: Vec<PartyMember>,
    /// Higher after every change but the health and mana of a member.
    pub version: u64,
}

impl PartyView {
    /// The member `character`.
    pub fn member(&self, character: CharacterId) -> Option<&PartyMember> {
        self.members.iter().find(|m| m.character == character)
    }

    /// The member `character`, to change.
    pub(crate) fn member_mut(&mut self, character: CharacterId) -> Option<&mut PartyMember> {
        self.members.iter_mut().find(|m| m.character == character)
    }

    /// Whether `character` is a member.
    pub fn holds(&self, character: CharacterId) -> bool {
        self.member(character).is_some()
    }
}

/// An open invite, as the invited player sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyInvite {
    /// The party the player would join (`InvitePartID`).
    pub party: PartyId,
    /// The name the invite shows.
    pub leader_name: String,
}

/// What happened to the parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyUpdate {
    /// A player was invited.
    Invited {
        /// The invite.
        invite: PartyInvite,
        /// The invited character.
        to: CharacterId,
    },
    /// A player declined an invite.
    Declined {
        /// The character that declined.
        by: CharacterId,
        /// Its name.
        name: String,
        /// The inviter.
        to: CharacterId,
    },
    /// A party was formed or changed.
    Changed {
        /// The party after the change; `who` is not in it after a departure.
        view: PartyView,
        /// What changed.
        cause: PartyCause,
        /// The member it changed for.
        who: CharacterId,
    },
    /// A party ended.
    Ended {
        /// The party.
        id: PartyId,
        /// The members it had at its end.
        members: Vec<CharacterId>,
        /// Why.
        end: PartyEnd,
    },
}

/// A character's party state, which replaces what an instance knew of the character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyState {
    /// The character.
    pub character: CharacterId,
    /// Its party.
    pub party: Option<PartyView>,
    /// The invite it can still answer.
    pub invite: Option<PartyInvite>,
}

/// What World tells an instance about parties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyInput {
    /// A change that concerns a player of the instance.
    Update(PartyUpdate),
    /// The answer to [`PartyCommand::Resync`], and what a full queue lost.
    State(Vec<PartyState>),
    /// The health and mana of a member that plays in another instance.
    Vitals {
        /// The party.
        party: PartyId,
        /// The member.
        who: CharacterId,
        /// Its values.
        vitals: PartyVitals,
    },
    /// A request of a player was refused.
    Refused {
        /// The player that asked.
        by: CharacterId,
        /// Why.
        reason: PartyRefusal,
    },
}

/// Why a party command changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PartyRefusal {
    /// The sender is not in the game.
    #[error("the sender is not in the game")]
    NotPlaying,
    /// The character id does not fit the wire's `i32`.
    #[error("the character id does not fit the wire")]
    IdBeyondWire,
    /// The command names the sender itself.
    #[error("the command names its sender")]
    Yourself,
    /// The invited player is not in the game.
    #[error("the player is not in the game")]
    TargetNotPlaying,
    /// The invited player is in a party.
    #[error("the player is already in a party")]
    TargetInParty,
    /// The invited player has an open invite.
    #[error("the player has an open invite")]
    TargetInvited,
    /// The invited player belongs to the other nation.
    #[error("the player belongs to the other nation")]
    OtherNation,
    /// The other player plays in another zone or channel: a party plays in one (K357 (4)).
    #[error("the player plays in another zone or channel")]
    OtherChannel,
    /// The party has no free place; open invites count at an invite.
    #[error("the party is full")]
    PartyFull,
    /// Only the leader may do it.
    #[error("only the leader may do that")]
    NotLeader,
    /// The sender is in no party.
    #[error("the sender is in no party")]
    NotInParty,
    /// The sender is in a party.
    #[error("the sender is already in a party")]
    AlreadyInParty,
    /// The sender has no open invite with this id.
    #[error("there is no such invite")]
    NoInvite,
    /// The named character is not in the sender's party.
    #[error("the character is not a member of the party")]
    NotAMember,
    /// Every party id was given out.
    #[error("no party id is left")]
    NoIdLeft,
    /// World's queue is full; the command was not taken.
    #[error("the server is busy")]
    Busy,
}

impl PartyRefusal {
    /// The line the player reads (`guessed`: no official refusal text is known).
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotPlaying | Self::IdBeyondWire | Self::NoIdLeft | Self::Busy => {
                "The party request could not be processed. Please try again."
            }
            Self::Yourself => "You cannot do that to yourself.",
            Self::TargetNotPlaying => "The player is not online.",
            Self::TargetInParty => "The player is already in a party.",
            Self::TargetInvited => "The player already has a party invitation.",
            Self::OtherNation => "You cannot invite a player of the other nation.",
            // Our own words: no official text is known (guessed).
            Self::OtherChannel => "The player is in another zone or channel.",
            Self::PartyFull => "The party is full.",
            Self::NotLeader => "Only the party leader can do that.",
            Self::NotInParty => "You are not in a party.",
            Self::AlreadyInParty => "You are already in a party.",
            Self::NoInvite => "The party invitation is no longer valid.",
            Self::NotAMember => "The player is not a member of your party.",
        }
    }
}

/// How a tick sends a party command: World in the server, a recorder in tests.
pub trait PartyPort: Send + Sync + std::fmt::Debug {
    /// Sends `command` of `by` without waiting (R-ARCH-1), in the order of the calls. `false` when it
    /// was not taken (a full queue, or World has ended): the caller tries again or tells the player.
    fn send(&self, by: PartyMember, command: PartyCommand) -> bool;
}

/// The party a player is in, as its own records carry it (`PlayerPartId`, `isPlayerPartLeader`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyTag {
    /// The party.
    pub id: PartyId,
    /// Whether the player leads it.
    pub leader: bool,
}

/// A party request of a player's client (c2s 0x27), with the ids as the client sent them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyRequest {
    /// 0x27/0x03: invite the player with this id.
    Invite(i32),
    /// 0x27/0x04: accept the invite of this party.
    Accept(i32),
    /// 0x27/0x05: decline it.
    Decline(i32),
    /// 0x27/0x01.
    Leave,
    /// 0x27/0x07.
    Disband,
    /// 0x27/0x08: remove the member with this id.
    Kick(i32),
    /// 0x27/0x09: hand the party to the member with this id.
    Promote(i32),
}

impl PartyRequest {
    /// The command of the request; `mixed_nations` is a rule of the sender's zone.
    pub fn command(self, mixed_nations: bool) -> PartyCommand {
        let character = |id: i32| CharacterId(i64::from(id));
        match self {
            Self::Invite(id) => PartyCommand::Invite {
                to: character(id),
                mixed_nations,
            },
            Self::Accept(id) => PartyCommand::Accept(PartyId(id)),
            Self::Decline(id) => PartyCommand::Decline(PartyId(id)),
            Self::Leave => PartyCommand::Leave,
            Self::Disband => PartyCommand::Disband,
            Self::Kick(id) => PartyCommand::Kick(character(id)),
            Self::Promote(id) => PartyCommand::Promote(character(id)),
        }
    }
}

/// The party part of a tick's effects (`Effect::Party`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyEffect {
    /// Apply the party input at this index.
    Input(InputIndex),
    /// Carry out a request of a player's client.
    Request {
        /// The player.
        player: PlayerId,
        /// Its request.
        request: PartyRequest,
    },
    /// c2s 0x27/0x31: a player sets the party's target (Phase 6 Task 7).
    Target {
        /// The player.
        player: PlayerId,
        /// The low 32 bits of the selected pawn's IRep (RE batch 17).
        target_id: i32,
    },
}
