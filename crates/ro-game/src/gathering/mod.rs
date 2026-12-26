//! Gathering: wood, stone, ore, finds, skins, crops and herbs from the placed nodes of a level (Phase 5
//! Task 15b, G-P4-112; `docs/phase-5/re-gathering.md`). The rules ([`rules`]) and the state of the nodes
//! ([`node`]) are pure; who gathers what and the passing of time are the instance's
//! (`instance::gathering`).
//!
//! **The request** is `Server_PossesObject(node)`, the client's F key at a node. The answer is
//! `Client_ObjectEventLogMessage`: 0 when it begins, 1 when it ends, else why not. There is no request to
//! stop: a gathering ends when the player moves, is hit, dies, leaves, loses the tool or the room for the
//! item, or when the node is empty.
//!
//! **Where.** A node stands at a random point of its kind, and at another one after every respawn
//! ([`place`]).
//!
//! **What shows it.** The player's stance (`m_bResHpType` = the node's `AnimType`) plays the work; the client
//! offers the F key again only when it is standing, so every end stands the player up. The node itself
//! replicates its state and the turns it still holds ([`node::NodeShow`]).
//!
//! **What a turn gives** ([`yields`], K298 (2)): always something, in a random number of pieces; a quest item
//! by a chance that can miss.
//!
//! **A turn** takes the tool's time. It is taken from the node first, then its item is given in one
//! Exchange with the reason [`crate::item::txn::EconomyReason::GATHERING`]; a refused Exchange gives the
//! turn back, one with an unknown outcome does not. The experience and the wear of the tool follow the
//! commit.
//! `docs/phase-3/guessed-values.md` holds what is guessed (rows "P5 T15b").

pub mod node;
pub mod place;
pub mod rules;
pub mod yields;

use ro_protocol::enums::CraftSytemType;
use ro_util::{ItemId, ItemSerial};

use crate::unit::PlayerId;

/// What a turn did, kept with its Exchange until the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatherNotice {
    /// The node by its actor name in the instance's level.
    pub node: String,
    /// `ObjectDropID` of the node.
    pub object: i32,
    /// The profession.
    pub kind: CraftSytemType,
    /// The experience the turn teaches.
    pub experience: i64,
    /// The item given.
    pub item: ItemId,
    /// The pieces given.
    pub count: u32,
    /// The tool the turn wears and by how much, applied with the commit: a refused turn gave nothing and
    /// wears nothing (audit C-6).
    pub wear: Option<(ItemSerial, i32)>,
}

/// An item was gathered: raised once, after its commit (the hook of the gathering tasks of Phase 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gathered {
    /// Who.
    pub player: PlayerId,
    /// `ObjectDropID` of the node.
    pub object: i32,
    /// The item.
    pub item: ItemId,
    /// The pieces.
    pub count: u32,
}
