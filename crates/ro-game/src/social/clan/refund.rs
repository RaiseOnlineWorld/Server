//! The gold of a removed member waits in its My Orders box, which the market's owner holds in memory. The
//! clan's record wrote the entry, so the market has to be told to read the box again.

use std::fmt::Debug;
use std::time::Duration;

use ro_util::CharacterId;

use crate::social::{MarketCommand, MarketHandle, SocialRefusal};

/// How long to wait before a busy box is asked for again. Ours.
const AGAIN: Duration = Duration::from_secs(1);

/// Hears of an entry somebody else wrote into the box of a character.
pub trait BoxKeeper: Send + Sync + Debug {
    /// The box of `character` has another entry in the database now. Never waits.
    fn read_again(&self, character: CharacterId);
}

impl BoxKeeper for MarketHandle {
    fn read_again(&self, character: CharacterId) {
        let market = self.clone();
        tokio::spawn(async move {
            // Busy: a step of the character runs. Being checked: a read is under way, which may have
            // started before the entry was written. Both pass.
            loop {
                match market
                    .ask(character, MarketCommand::Reread(character))
                    .await
                {
                    Err(SocialRefusal::Busy | SocialRefusal::BeingChecked) => {
                        tokio::time::sleep(AGAIN).await;
                    }
                    // Nothing is lost at the end of the server: the next start reads every box.
                    Ok(_) | Err(SocialRefusal::Closing) => break,
                    Err(reason) => {
                        tracing::error!(
                            character_id = character.0,
                            %reason,
                            "the market does not know the refund of a clan until it reads the box again"
                        );
                        break;
                    }
                }
            }
        });
    }
}
