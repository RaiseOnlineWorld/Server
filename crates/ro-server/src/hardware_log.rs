//! Writes the machines the players' clients name into `game.account_hardware` (Phase 8 Task 20), as the keyed
//! hashes the instances made of them. A task of its own; an instance never waits for it.
//!
//! **A banned machine** (Q6, G-P8-61): the id comes by an RPC after the join, so the login could not know it. Once
//! the machine is noted, a machine ban of another account that played on it holds for this account too
//! (`ro_db::moderation::machine_bans`); then World reads the account's punishments again, which ends its stay and
//! its session as for any ban. A later login is refused at the selection.

use std::sync::Arc;

use ro_db::{DOUBTFUL_ABOVE_ACCOUNTS, PgAccountHardware, SeenMachine};
use ro_game::hardware_id::{HardwareDesk, HardwareKey, MachineSeen};
use ro_game::world::WorldHandle;
use ro_util::Clock;
use tokio::sync::mpsc;

use crate::logging::subsystem;

/// Machines that wait for the database: everybody returning at once. More are dropped, and the next stay
/// reports them again. Guessed.
const QUEUE: usize = 8192;

/// Starts the task; returns what the instances need.
pub fn spawn_hardware_log(
    key: HardwareKey,
    machines: PgAccountHardware,
    clock: Arc<dyn Clock>,
    world: WorldHandle,
) -> HardwareDesk {
    let (tx, mut rx) = mpsc::channel::<MachineSeen>(QUEUE);
    tokio::spawn(async move {
        while let Some(machine) = rx.recv().await {
            let Ok(at) = jiff::Timestamp::from_millisecond(clock.unix_millis()) else {
                continue;
            };
            let seen = SeenMachine {
                account: machine.account,
                hardware_hash: machine.hardware_hash,
                mac_hash: machine.mac_hash,
                at,
            };
            match machines.note(&seen).await {
                // Told when it happens, not at every later login of the crowd.
                Ok(accounts) => {
                    if accounts == DOUBTFUL_ABOVE_ACCOUNTS + 1 {
                        tracing::warn!(
                            target: subsystem::DB,
                            account_id = seen.account.0,
                            accounts,
                            "one hardware id on many accounts: doubtful, compare it with nothing"
                        );
                    }
                    shut_out_if_banned(&machines, &world, seen.account, at).await;
                }
                // Not repeated: the next stay reports it again.
                Err(error) => tracing::warn!(
                    target: subsystem::DB,
                    account_id = seen.account.0,
                    %error,
                    "machine not noted"
                ),
            }
        }
    });
    HardwareDesk { key, tx }
}

/// Ends the stay of `account` when a machine ban of another account holds for it now (module documentation).
async fn shut_out_if_banned(
    machines: &PgAccountHardware,
    world: &WorldHandle,
    account: ro_util::AccountId,
    now: jiff::Timestamp,
) {
    match machines.is_banned_elsewhere(account, now).await {
        Ok(false) => {}
        Ok(true) => {
            tracing::warn!(
                target: subsystem::DB,
                account_id = account.0,
                "a machine of a banned account: the account is shut out"
            );
            if let Err(error) = world.punishments_changed(account).await {
                tracing::error!(account_id = account.0, %error, "the machine ban counts from the next login on");
            }
        }
        Err(error) => tracing::warn!(
            target: subsystem::DB,
            account_id = account.0,
            %error,
            "machine bans not read; the next login asks again"
        ),
    }
}
