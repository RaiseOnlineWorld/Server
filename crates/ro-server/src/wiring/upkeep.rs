//! What the start of the game sets going beside the instances (P9-411: moved from the start in `wiring.rs`):
//! the word on Exile Island, the daily purges and the log of the players' machines.

use super::*;

/// P9-292 (b): an island the rows do not serve keeps its prisoners out of the game; the operator is told.
/// `serves_island`: a planned channel is of Exile Island (read before the call: a planned instance is not
/// `Sync`, so no borrow of the plans is held across the read).
pub(super) async fn report_island(jail: &crate::jail::Jail, serves_island: bool) {
    match jail.locked_out(serves_island).await {
        Ok(0) => {}
        Ok(held) => tracing::error!(
            target: subsystem::BOOT,
            held,
            "no channel of Exile Island (zone 5500) is in the game-server rows: characters on the island or sent there cannot log in until one is (docs/phase-8/jail.md)"
        ),
        Err(error) => tracing::error!(
            target: subsystem::DB,
            %error,
            "jail: who is held on Exile Island is not read"
        ),
    }
}

/// The daily purges, each a task of its own: the economy log's period (K276 (3)) and the machines not seen
/// for 12 months (K301 (1)).
pub(super) fn spawn_daily_purges(cfg: &Config, pool: &PgPool, clock: &Arc<dyn Clock>) {
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::EconomyLogPurge {
            log: ro_db::PgEconomyLog::new(pool.clone()),
            keep_days: cfg.db.economy_log_keep_days,
        },
    ));
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::MachinePurge {
            machines: ro_db::PgAccountHardware::new(pool.clone()),
            clock: Arc::clone(clock),
        },
    ));
    // And the logins of the accounts' history, kept 90 days (K300 (3)).
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::LoginPurge(PgAccountEvents::new(pool.clone())),
    ));
    // And the quest log, kept `db.quest_log_keep_days` days (K388).
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::QuestLogPurge {
            log: ro_db::PgQuestLog::new(pool.clone()),
            keep_days: cfg.db.quest_log_keep_days,
        },
    ));
}

/// The log of the players' machines, when `RO_HARDWARE_KEY` is set; says so when it is not.
///
/// # Errors
/// [`BootError::Config`] for a key that does not parse.
pub(super) fn hardware_log(
    cfg: &Config,
    pool: &PgPool,
    clock: &Arc<dyn Clock>,
    world: &WorldHandle,
) -> Result<Option<ro_game::hardware_id::HardwareDesk>, BootError> {
    let hardware = cfg
        .hardware_key()
        .map_err(|e| BootError::Config(format!("{e:#}")))?
        .map(|key| {
            let machines = ro_db::PgAccountHardware::new(pool.clone());
            crate::hardware_log::spawn_hardware_log(key, machines, Arc::clone(clock), world.clone())
        });
    if hardware.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the machines of the players are not noted: RO_HARDWARE_KEY is not set"
        );
    }
    Ok(hardware)
}

/// Starts the channels of the boot and opens them in World; a failure asks the started instances to stop.
///
/// # Errors
/// The instance's start error, or [`BootError::World`] when World does not open a channel.
pub(super) async fn open_boot_channels(
    plans: Vec<PlannedInstance>,
    factory: &Arc<InstanceFactory>,
    announced: &HashMap<EndpointId, SocketAddr>,
    world: &WorldHandle,
    instances: &mut Vec<InstanceHandle>,
) -> Result<(), BootError> {
    for plan in plans {
        let zone = plan.def.zone;
        let name = plan.def.name.clone();
        let (entry, capacity) = (plan.entry, plan.capacity);
        let handle = match factory.start(plan.id, plan.def, plan.setup) {
            Ok(handle) => handle,
            Err(e) => {
                stop_instances(instances);
                return Err(e);
            }
        };
        instances.push(handle.clone());
        let open = ChannelOpen {
            entry,
            endpoint: plan.endpoint,
            // What a zone transfer into the channel names (Phase 2 Task 27): the address the
            // login API hands out for the endpoint.
            address: announced.get(&plan.endpoint).copied(),
            capacity: Some(capacity),
            handle,
        };
        if let Err(e) = world.open_channel(open).await {
            stop_instances(instances);
            return Err(BootError::World(e));
        }
        tracing::info!(
            target: subsystem::BOOT,
            instance_id = plan.id.0,
            zone_id = zone.0,
            endpoint_id = plan.endpoint.0,
            "instance {name} running"
        );
    }
    Ok(())
}
