//! What the instances and the dungeon desk say to each other (Phase 7 Task 10).
//!
//! A player asks its instance, the instance asks the desk ([`DungeonRequest`], never waiting, R-ARCH-1), and
//! the desk ([`super::desk`]) asks the instances of everybody concerned ([`DungeonInput`]): a party may stand
//! on several channels, and only a member's own instance knows whether it lives, trades or holds a key.

use std::collections::BTreeMap;

use ro_content::{Nation, PlayerClass, Race};
use ro_db::EnterBatch;
use ro_protocol::enums::{EDungeonDifficulty, EDungeonType};
use ro_util::{AccountId, CharacterId, ItemId, ZoneId};
use tokio::sync::{mpsc, oneshot};

use super::group::GroupChange;
use super::wire::DungeonLine;
use crate::world::RoomKey;

/// The address of the desk.
pub type DungeonDesk = mpsc::Sender<DungeonRequest>;

/// A request to the desk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DungeonRequest {
    /// How many entries has `by` left in `zone`?
    Remaining {
        /// Who asks.
        by: CharacterId,
        /// Its account.
        account: AccountId,
        /// Whether the account has a premium.
        has_premium: bool,
        /// The dungeon, as the client named it.
        zone: ZoneId,
    },
    /// `by` enters, alone or with its party.
    Enter {
        /// Who asks.
        by: CharacterId,
        /// The dungeon.
        zone: ZoneId,
        /// Alone, as a party, as a clan.
        kind: EDungeonType,
        /// The difficulty.
        difficulty: EDungeonDifficulty,
    },
    /// `by`, alone or with its party, waits for a group, or stops waiting.
    Pool {
        /// Who asks.
        by: CharacterId,
        /// The dungeon.
        zone: ZoneId,
        /// The difficulty.
        difficulty: EDungeonDifficulty,
    },
    /// `by` closes the old room of its party.
    Reset {
        /// Who asks.
        by: CharacterId,
    },
    /// The final boss of a room is dead.
    Finished {
        /// The room.
        room: RoomKey,
    },
    /// A party changed.
    Group(GroupChange),
    /// The boss of a clan (Task 11c). Whoever sends it has asked the owner of the clans for the rights.
    Clan {
        /// Who asks, or who left.
        by: CharacterId,
        /// Its clan.
        clan: i32,
        /// What.
        step: ClanStep,
    },
}

/// What a member of a clan does about the clan's boss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanStep {
    /// The leader opens the room.
    Open {
        /// The place in the boss's list ([`super::desk::boss_difficulty`]).
        difficulty: u8,
        /// The members of the clan that play now.
        online: u32,
    },
    /// A member enters the open room.
    Join,
    /// A player is no member any more.
    Left,
    /// Everybody in the clan now, after news were lost; empty = the clan is no more. `by` is nobody.
    Members(Vec<CharacterId>),
}

/// The room of a clan as its window shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanRoomState {
    /// It is being opened.
    Starting,
    /// Members enter.
    Open,
}

/// The rooms of all clans that have one.
pub type ClanRooms = BTreeMap<i32, ClanRoomState>;

/// What the desk tells an instance.
#[derive(Debug)]
pub enum DungeonInput {
    /// The address of the desk. The instances are started before the desk, which needs World.
    Connect(DungeonDesk),
    /// The instance is a dungeon's room: always its first input after [`Self::Connect`].
    Start(DungeonStart),
    /// How is a player of the instance?
    Ask(MemberQuestion),
    /// A player pays its entry with a key.
    PayKey(KeyPayment),
    /// A player is told something.
    Tell {
        /// The player.
        character: CharacterId,
        /// What.
        notice: DungeonNotice,
    },
}

impl DungeonInput {
    /// The player it concerns, if it concerns one.
    pub(crate) fn character(&self) -> Option<CharacterId> {
        match self {
            Self::Connect(_) | Self::Start(_) => None,
            Self::Ask(question) => Some(question.character),
            Self::PayKey(payment) => Some(payment.character),
            Self::Tell { character, .. } => Some(*character),
        }
    }
}

/// The room a dungeon runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonStart {
    /// The room.
    pub room: RoomKey,
    /// The level it loaded.
    pub level_path: String,
    /// `EDungeonDifficulty`.
    pub difficulty: u8,
    /// Everybody it was opened for.
    pub roster: Vec<RosterMember>,
}

/// A member of the group of a dungeon, for the window that waits for all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterMember {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its level.
    pub level: u32,
    /// Its class.
    pub class: PlayerClass,
    /// Its race.
    pub race: Race,
    /// Its nation.
    pub nation: Nation,
    /// The name of its clan.
    pub clan: Option<String>,
}

/// A question about a player; the reply is dropped when the player is not in the instance.
#[derive(Debug)]
pub struct MemberQuestion {
    /// The player.
    pub character: CharacterId,
    /// The key that is counted.
    pub key: Option<ItemId>,
    /// Where the answer goes.
    pub reply: oneshot::Sender<MemberFacts>,
}

/// How a player is, as its instance sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberFacts {
    /// Its name.
    pub name: String,
    /// Its class.
    pub class: PlayerClass,
    /// The name of its clan.
    pub clan: Option<String>,
    /// Its account.
    pub account: AccountId,
    /// Its level.
    pub level: u32,
    /// Its nation.
    pub nation: Nation,
    /// Its race.
    pub race: Race,
    /// It lives.
    pub is_alive: bool,
    /// It trades, runs a stall, gathers, or an item transaction of it is under way.
    pub is_busy: bool,
    /// It is asked for a duel, prepares one or fights one.
    pub is_in_duel: bool,
    /// It is registered for an event.
    pub is_registered: bool,
    /// It is in a room.
    pub is_in_room: bool,
    /// A punishment keeps it out of dungeons it enters alone.
    pub is_solo_punished: bool,
    /// A punishment keeps it out of dungeons it enters with others.
    pub is_group_punished: bool,
    /// Its account has a premium.
    pub has_premium: bool,
    /// It is a game master.
    pub is_game_master: bool,
    /// Its keys that open the dungeon.
    pub keys: u32,
}

/// One key for one entry. The key and the room record are one database transaction.
#[derive(Debug)]
pub struct KeyPayment {
    /// Who pays.
    pub character: CharacterId,
    /// With what.
    pub key: ItemId,
    /// The room record that is written with it.
    pub entry: EnterBatch,
    /// `true` = committed; `false` = refused, nothing changed. **Dropped** = the outcome is not known here:
    /// the player left or was disconnected meanwhile. Whoever waits then releases the record, which does
    /// nothing if there is none.
    pub reply: oneshot::Sender<bool>,
}

/// What a player is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonNotice {
    /// The answer to the question for the entries left: `(is it a dungeon, how many)`.
    Remaining((bool, u32)),
    /// The state of the pool it waits in.
    Pool {
        /// The players of the fullest group.
        current: u32,
        /// The players a group needs.
        maximum: u32,
        /// The difficulty.
        difficulty: EDungeonDifficulty,
    },
    /// Its group is complete: it waits no more. Nothing is shown.
    Called,
    /// A chat line.
    Line(DungeonLine),
}
