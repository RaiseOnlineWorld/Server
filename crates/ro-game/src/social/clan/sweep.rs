//! The end of a clan's constructions (Phase 6 Task 12b), of the sessions at its bank (Task 12c) and of the wait of a
//! bought name (K392): once a second on the injected clock of the clans' owner, and at the start for what was
//! finished while the server was down. As the market's sweep
//! ([`crate::social::market`]), it asks what is due and ends each by a command, which waits its turn.

use std::time::Duration;

use ro_util::CharacterId;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::{ClanAnswer, ClanCommand, ClanHandle};
use crate::social::SocialRefusal;

/// How often it looks.
pub const CLAN_SWEEP_CLOCK: Duration = Duration::from_secs(1);

/// Who asks: the server. No character has the number 0.
const SERVER: CharacterId = CharacterId(0);

/// Starts the sweep of `clans`. It ends with them.
pub fn spawn_clan_sweep(clans: ClanHandle, every: Duration) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut clock = tokio::time::interval(every);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            clock.tick().await;
            let ends = ClanCommand::EndBankSessions;
            if clans.ask(SERVER, ends).await == Err(SocialRefusal::Closing) {
                return;
            }
            // The members hear of a Clan Premium that ended (P9-417).
            if clans.ask(SERVER, ClanCommand::EndPremiums).await == Err(SocialRefusal::Closing) {
                return;
            }
            let due = match clans.ask(SERVER, ClanCommand::Due).await {
                Ok(ClanAnswer::Due(due)) => due,
                Err(SocialRefusal::Closing) => return,
                other => {
                    tracing::error!(?other, "the clans did not say what is finished");
                    continue;
                }
            };
            for (clan, building) in due {
                let finish = ClanCommand::FinishUpgrade { clan, building };
                match clans.ask(SERVER, finish).await {
                    Ok(_) => tracing::info!(clan_id = clan.0, building, "clan building finished"),
                    Err(SocialRefusal::Closing) => return,
                    // The clan ended, or is being read again: the next look says.
                    Err(reason) => {
                        tracing::debug!(clan_id = clan.0, building, %reason, "not finished yet");
                    }
                }
            }
            // K392: the bought names whose delay is over show now.
            let names = match clans.ask(SERVER, ClanCommand::NamesDue).await {
                Ok(ClanAnswer::NamesDue(due)) => due,
                Err(SocialRefusal::Closing) => return,
                other => {
                    tracing::error!(?other, "the clans did not say which names are due");
                    continue;
                }
            };
            for clan in names {
                match clans.ask(SERVER, ClanCommand::ShowName(clan)).await {
                    Ok(_) => tracing::info!(clan_id = clan.0, "a clan's new name shows"),
                    Err(SocialRefusal::Closing) => return,
                    Err(reason) => tracing::debug!(clan_id = clan.0, %reason, "name not shown yet"),
                }
            }
        }
    })
}
