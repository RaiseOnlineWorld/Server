//! The end of listings and goods whose time is over (Phase 6 Task 15): once a second, on the injected
//! clock of the market's owner, and at the start for what ended while the server was down.
//!
//! A task of its own asks the owner what is due and has each thing ended by a command, so an end waits its
//! turn beside a purchase of the same listing like any other step, and the owner needs no timer. Nothing
//! depends on it: what has ended can be neither bought nor taken before it was swept.

use std::time::Duration;

use ro_util::CharacterId;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::{MarketAnswer, MarketCommand, MarketHandle};
use crate::social::SocialRefusal;

/// How often it looks.
pub const SWEEP_CLOCK: Duration = Duration::from_secs(1);

/// Who asks: the server. No character has the number 0.
const SERVER: CharacterId = CharacterId(0);

/// Starts the sweep of `market`. It ends with the market.
pub fn spawn_sweep(market: MarketHandle, every: Duration) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut clock = tokio::time::interval(every);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            clock.tick().await;
            let due = match market.ask(SERVER, MarketCommand::Due).await {
                Ok(MarketAnswer::Due(due)) => due,
                Err(SocialRefusal::Closing) => return,
                other => {
                    tracing::error!(?other, "the market did not say what has ended");
                    continue;
                }
            };
            for ending in due {
                match market.ask(SERVER, MarketCommand::End(ending)).await {
                    Ok(_) => tracing::debug!(?ending, "ended in the market"),
                    Err(SocialRefusal::Closing) => return,
                    // Somebody was first, or its owner is being read again: the next look says.
                    Err(reason) => tracing::debug!(?ending, %reason, "not ended yet"),
                }
            }
        }
    })
}
