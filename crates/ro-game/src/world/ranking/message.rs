//! What the ranking service ([`super::service`]) and the instances tell each other (R-ARCH-3).

use std::collections::BTreeMap;
use std::sync::Arc;

use ro_content::Nation;
use ro_util::{CharacterId, Gold};
use tokio::sync::mpsc;

use super::RankingPeriodId;
use super::board::CharacterScore;
use crate::instance::InstanceId;

/// From the service to an instance.
#[derive(Debug, Clone)]
pub enum RankingInput {
    /// Where the instance reports the battle points of its players, and the open season: before anything else.
    Connect {
        /// Where.
        reports: RankingReporter,
        /// The open season.
        season: RankingPeriodId,
    },
    /// The season ended and the next one is open. The database holds it already.
    NewSeason(Arc<SeasonReset>),
    /// Who holds the titles of the kings, for the game state (Task 26). An instance starts with nobody.
    Kings(Arc<super::service::KingHolders>),
    /// The tax and the running events of the two kingdoms (WP-2.2). An instance starts with none.
    Kingdoms(Arc<super::kingdom::KingdomBoard>),
    /// Gold of a treasury waits in the box of this character, who plays here: the market reads the box again.
    GiftWaits(CharacterId),
}

/// The end of a season for the players in the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonReset {
    /// The season that ended.
    pub closed: RankingPeriodId,
    /// The one that is open now.
    pub open: RankingPeriodId,
    /// The season points the board held of each character ([`super::board::SeasonEnd::held`]).
    pub held: BTreeMap<CharacterId, i64>,
}

/// From an instance to the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RankingReport {
    /// The battle points of a player changed, or the player is new here.
    Score {
        /// The points.
        score: CharacterScore,
        /// Where the player is.
        instance: InstanceId,
        /// The instance does not know its titles yet.
        is_new: bool,
    },
    /// The kingdom's tax of a committed purchase from an NPC (WP-2.2, K412 (7)): it goes into the treasury of the
    /// buyer's king.
    KingdomTax {
        /// The buyer's nation.
        nation: Nation,
        /// The tax, above 0.
        tax: Gold,
    },
    /// The player left the instance.
    Left {
        /// The player.
        character: CharacterId,
        /// Which instance.
        instance: InstanceId,
    },
}

/// Where an instance reports. Sending never waits; an instance sends at most one report a second for a player.
#[derive(Debug, Clone)]
pub struct RankingReporter(mpsc::UnboundedSender<RankingReport>);

impl RankingReporter {
    /// The reporter and the end the service reads.
    pub fn channel() -> (Self, mpsc::UnboundedReceiver<RankingReport>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Self(sender), receiver)
    }

    /// Sends `report`. Without a service the board is read from the database at the next boot.
    pub fn send(&self, report: RankingReport) {
        if self.0.send(report).is_err() {
            tracing::debug!("battle points reported to no ranking service");
        }
    }
}
