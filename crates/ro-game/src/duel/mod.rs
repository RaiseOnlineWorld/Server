//! The duel of two players in the open world, the client's "command mode" (plan Phase 7 Task 19;
//! `docs/phase-7/re-duel.md`).
//!
//! **The flow.** A player asks another one from its target menu (`ServerCommandModeIsAgree`: despite its
//! name the request, not the answer); the other one is asked in a dialog (`ClinetCommandModeIsAgree`) and
//! accepts (`ServerCommandModeAccept`). The dialog's Cancel sends nothing, so a question ends by its time.
//! Both get the stake window (`ClinetPvPCommandModeStartBeginUI`); each confirms its stake
//! (`ServerCommandModePvpTradeOkey`), then declares itself ready (`ServerCommandModePvpTradeReady`). The
//! window closes (`ClinetCommandModeCancel`) and the duel starts (`ClinetCommandModeStart`, which draws the
//! ring), first with a short countdown. It ends by HP, by leaving the ring or by leaving the instance:
//! `ClinetCommandStop` to both and `MulticatCommandModeStop` on the winner's pawn.
//!
//! **Only the two fight.** While a duel runs, its two players are tied ([`DuelTie`] in the unit's combat
//! state). The one rule every attack, skill and heal reads is [`relation`]: the two are enemies wherever
//! they stand and whatever their nations; nobody else harms or helps either of them, and they harm and help
//! no other player (the user's rule K304 (2): the duellists are protected from outsiders while the duel runs).
//! Monsters are not part of it.
//!
//! **Nobody dies of a duel.** The opponent's hit leaves at least 1 HP and decides the duel, so none of the
//! consequences of a death follows (experience, battle points, kill count, anger gauge), and it wears no
//! item. A death by anything else in the middle is a real death, and loses the duel.
//!
//! **No stake yet** (question U5 of the plan): the window is served, a stake that is not empty is refused. K304 (3):
//! stakes on duels, party and clan fights are allowed where the client supports them; the RE peer checks the
//! client's stake fields (open as P9-199), and they are built only then.
//!
//! The parts: who is tied to whom ([`tie`]), who may duel ([`rules`]), the running duels ([`book`]), the
//! records ([`wire`]); the instance carries it out (`instance::duel`). Memory only (K171).

pub mod book;
pub mod rules;
pub mod tie;
pub mod wire;

use std::time::Duration;

use ro_content::{EventSettingKey as Key, EventSettings};
use ro_protocol::ue::ObjectRef;

pub use book::{Asked, DuelBook, DuelDue, Ended, Place, Progress};
pub use rules::{DuelRefusal, Duellist, check, zone_refuses};
pub use tie::{DuelPhase, DuelTie, Relation, may_help, relation};

/// A duel request of a client (the controller's RPCs), its parameters decoded.
#[derive(Debug, Clone, PartialEq)]
pub enum DuelRpc {
    /// `ServerCommandModeIsAgree(TargetPlayer)`: ask a player.
    Ask {
        /// The pawn of the player asked.
        target: Option<ObjectRef>,
    },
    /// `ServerCommandModeAccept(TargetPlayer)`: the player asked accepts.
    Accept {
        /// The pawn of the player that asked, as the question named it.
        asker: Option<ObjectRef>,
    },
    /// `ServerCommandModePvpTradeOkey(slot, TradeGold)`: the stake is confirmed.
    Stake {
        /// The inventory slot of the stake; [`NO_STAKE_SLOT`] for none.
        slot: i32,
        /// The gold of the stake.
        gold: i64,
    },
    /// `ServerCommandModePvpTradeReady()`: ready to fight.
    Ready,
    /// `ServerCommandModeCancel()`: the stake window is closed.
    Cancel,
}

/// The slot the client's window sends while no item lies in it (`PvpDuel_C.ShowTrade`:
/// `SetSlotIndex(-1)`).
pub const NO_STAKE_SLOT: i32 = -1;

/// The numbers of a duel. Only [`Self::minimum_health`] and [`Self::ring_radius_cm`] have a source in the
/// client; the others are `guessed`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DuelRules {
    /// The HP each side needs ("You need to have at least 100 hp to duel.", the client's text of
    /// `PvpDualHPLimit`).
    pub minimum_health: i32,
    /// How far apart the two may stand until the duel starts, cm (as a trade).
    pub ask_range_cm: f32,
    /// How long a question waits for its answer.
    pub question: Duration,
    /// The time between two questions of one player.
    pub ask_cooldown: Duration,
    /// How long a player must have been out of any fight before it asks, accepts or gets ready: a duel is
    /// no way out of a real fight.
    pub calm: Duration,
    /// The time between the start record and the first hit that counts.
    pub countdown: Duration,
    /// The radius of the ring around the place of the duel, cm (the sphere the client draws:
    /// `DualFxActor_C.Radius` 52 as the scale of a sphere of 50 cm).
    pub ring_radius_cm: f32,
    /// How long a player may stay outside the ring.
    pub outside: Duration,
    /// The longest duel; then it ends without a winner.
    pub maximum: Duration,
    /// How long the two cannot harm each other after the end: the loser stands at 1 HP, and where the
    /// nations fight the winner may be a real enemy.
    pub truce: Duration,
}

impl DuelRules {
    /// The numbers of `content.mechanic_setting`.
    pub fn of(settings: &EventSettings) -> Self {
        // Both ranges end far below 2^24: exact in f32.
        let centimetres = |key| settings.count(key) as f32;
        Self {
            minimum_health: i32::try_from(settings.count(Key::DuelMinimumHealth))
                .unwrap_or(i32::MAX),
            ask_range_cm: centimetres(Key::DuelAskRangeCm),
            question: settings.duration(Key::DuelQuestionMs),
            ask_cooldown: settings.duration(Key::DuelAskCooldownMs),
            calm: settings.duration(Key::DuelCalmMs),
            countdown: settings.duration(Key::DuelCountdownMs),
            ring_radius_cm: centimetres(Key::DuelRingRadiusCm),
            outside: settings.duration(Key::DuelOutsideMs),
            maximum: settings.duration(Key::DuelMaximumMs),
            truce: settings.duration(Key::DuelTruceMs),
        }
    }
}

impl Default for DuelRules {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}
