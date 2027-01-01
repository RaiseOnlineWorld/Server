//! The commands of the admin API (P9-411: moved from the start of the game in `wiring.rs`): World's views,
//! the state commands, the load permit, the GM commands of a loopback admin API and the development ones.

use super::*;

/// What the commands of the admin API are made of.
pub(super) struct RegistryParts<'a> {
    pub(super) cfg: &'a Config,
    pub(super) network: &'a Network,
    pub(super) latch: &'a ShutdownLatch,
    pub(super) pool: &'a PgPool,
    pub(super) world: &'a WorldHandle,
    pub(super) admin: &'a AdminInputs,
    pub(super) clock: &'a Arc<dyn Clock>,
    pub(super) gm: &'a GmContext,
    pub(super) content_desk: &'a ContentDesk,
    pub(super) event_commands: &'a EventDirectorHandle,
    pub(super) rankings: &'a RankingHandle,
    pub(super) event_desk: Arc<ro_script::EventScriptDesk>,
    pub(super) cash_shop: &'a Arc<ro_db::PgCashShop>,
    pub(super) quest_scripts: &'a Arc<ro_script::ScriptDesk>,
}

/// Registers every command of the admin API.
pub(super) fn admin_registry(parts: RegistryParts<'_>) -> Result<CommandRegistry, BootError> {
    let RegistryParts {
        cfg,
        network,
        latch,
        pool,
        world,
        admin,
        clock,
        gm,
        content_desk,
        event_commands,
        rankings,
        event_desk,
        cash_shop,
        quest_scripts,
    } = parts;
    let mut registry = CommandRegistry::new();
    register_admin(
        &mut registry,
        world,
        latch,
        pool,
        network.server_id,
        cfg.mode,
    )?;
    register_state_commands(&mut registry, &admin.state)?;
    // Phase 8 Task 30 (K228 (5)): the permit of the load client; a server without `load_test` or without an
    // admin token answers with the reason.
    let load_switch = crate::load_permit::LoadSwitch {
        load_test: cfg.load_test,
        admin_token: admin
            .config
            .token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty()),
    };
    if load_switch.load_test {
        tracing::warn!(
            target: subsystem::BOOT,
            admin_token = load_switch.admin_token,
            "load_test is on: the load client may ask for a permit"
        );
    }
    crate::load_permit::register_load_permit(
        &mut registry,
        &Arc::new(crate::load_permit::LoadPermits::new(
            load_switch,
            Arc::clone(clock),
            csprng()?,
        )),
    )?;
    // GM commands (Phase 2 Task 29): only on a loopback admin API; the development-only ones only
    // in development.
    if crate::admin_commands::register_gm_commands(
        &mut registry,
        gm,
        Arc::new(PgAccountRepo::new(pool.clone())),
        admin.config.bind,
    )? {
        // Phase 8 Task 22: the content of the database again, without a restart.
        crate::content_reload::register_reload(&mut registry, content_desk)?;
        // Phase 8 Task 21: the settings the running server follows (G-P3-57).
        crate::setting_command::register_setting(
            &mut registry,
            pool,
            world,
            cfg.items.test_shop_open(None),
        )?;
        // Phase 8 Task 11: the characters that broke their instance.
        crate::held_back::register_held_back(&mut registry, world)?;
        crate::admin_commands::events::register_event_commands(&mut registry, event_commands)?;
        crate::admin_commands::ranking::register_ranking_commands(&mut registry, rankings)?;
        crate::admin_commands::dungeons::register_dungeon_commands(
            &mut registry,
            &ro_db::DungeonEntryRepo::new(pool.clone()),
        )?;
        registry.register(
            EVENT_RELOAD_COMMAND,
            event_reload_handler(event_desk, event_commands.clone()),
        )?;
        // Phase 4 Task 28: Cash of an account, online or not (Cash is not kept in memory).
        // Phase 6 Task 19: a GM punishes and pardons.
        let desk = Moderation::new(
            PgModeration::new(pool.clone()),
            world.clone(),
            Arc::clone(clock),
        );
        for name in [moderation::PUNISH_COMMAND, moderation::PARDON_COMMAND] {
            let accounts = Arc::new(PgAccountRepo::new(pool.clone()));
            registry.register(name, moderation::handler(name, desk.clone(), accounts))?;
        }
        // K413 (3): a GM bars a character from the next events.
        registry.register(
            moderation::event_ban::EVENT_BAN_COMMAND,
            moderation::event_ban::handler(
                ro_db::EventBanRepo::new(pool.clone()),
                Arc::new(PgAccountRepo::new(pool.clone())),
                Arc::clone(clock),
            ),
        )?;
        registry.register(
            "cash_give",
            crate::web_shop::cash_give_handler(Arc::clone(cash_shop), Arc::clone(clock)),
        )?;
        // Phase 5 Task 12b: the quest scripts, read again while the server runs.
        registry.register(
            crate::quest_scripts::RELOAD_COMMAND,
            crate::quest_scripts::reload_handler(Arc::clone(quest_scripts)),
        )?;
        tracing::info!(target: subsystem::BOOT, "GM admin commands registered");
    }
    // K278: the calls no recording shows, to a GM's own client; development only, behind a setting.
    if crate::admin_commands::register_debug_call(
        &mut registry,
        gm,
        cfg.admin.debug_calls,
        admin.config.bind,
    )? {
        tracing::info!(
            target: subsystem::BOOT,
            command = "debug_call",
            "development admin command registered"
        );
    }
    // Development-only commands (Task 37): never in production, only on a loopback admin API.
    if register_dev_commands(&mut registry, world, cfg.mode, admin.config.bind)? {
        tracing::info!(
            target: subsystem::BOOT,
            command = DEV_SEND_POSITION,
            "development admin command registered"
        );
    }
    Ok(registry)
}
