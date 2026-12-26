//! Rewards (Phase 7 Task 7): what an event pays ([`choice`], [`pool`]), the lines that are stored for it
//! ([`lines`]), and how a line reaches the player ([`delivery`], [`ledger`], [`desk`]).
//!
//! **Paid once.** A reward has one key, `ro_db::EventKey` for an event, and the claim with that key exists
//! once in the database. Two writers use it: the server's own write (`ro_db::EventRewardRepo`: the end of a
//! room, people who are not online) and the item transaction of an online player ([`delivery::plan_claim`]).
//! Whichever comes second changes nothing.
//!
//! **Delivered once.** Everything the server's own write pays, and what did not fit into the bag, waits in
//! `game.pending_reward`. The player's instance reads what waits when the player enters and when it is told
//! of new lines ([`tell_parked`]), and gives it:
//!
//! | Line | Given by | Marked delivered by |
//! |---|---|---|
//! | item, gold, action points | an item transaction, after its commit | the same transaction |
//! | experience, battle points | the instance, in memory | the next save that holds the new values |
//!
//! So a stop of the server between the two halves is not possible for the first kind, and for the second one
//! it takes back the points and leaves the line: the next entry gives it again.
//!
//! **What the player was does not matter any more.** The lines are chosen and stored when the event ends. A
//! change of nation, class or level afterwards changes none of them.

pub mod choice;
pub mod delivery;
pub mod desk;
pub mod ledger;
pub mod lines;
pub mod pool;

use ro_util::CharacterId;

use crate::instance::InstanceInput;
use crate::world::WorldHandle;

/// Tells the instances of `characters` that rewards wait for them. Who is not in the game, or changes the
/// instance at this moment, finds them at the next entry.
pub async fn tell_parked(world: &WorldHandle, characters: &[CharacterId]) {
    for &character in characters {
        match world.instance_of(character).await {
            Ok(Some(instance)) => {
                // An instance that stops takes no input; its players read their rewards elsewhere.
                let _ = instance
                    .tx
                    .send(InstanceInput::RewardParked { character })
                    .await;
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "waiting rewards not announced: World is gone");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
