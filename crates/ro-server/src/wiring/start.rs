//! The start of the game in the boot order (P9-411: moved from `wiring.rs`; module documentation of `wiring`).

use super::*;

/// Starts the game in the boot order (module documentation). A failure stops what was started:
/// dropped listeners close, dropped World and persistence handles end their tasks, started
/// instances are told to stop.
pub(crate) async fn start_game(
    cfg: &Config,
    network: &Network,
    pools: &Pools,
    content: Content,
    latch: &ShutdownLatch,
    admin: AdminInputs,
    steps: &mut Vec<BootStep>,
) -> Result<Game, BootError> {
    let pool = &pools.main;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    // The development wire log (Task 41): off unless `log.wire_dump`, refused in production.
    let wire =
        start_wire_log(&cfg.log, cfg.mode).map_err(|e| BootError::Logging(format!("{e:#}")))?;
    let instance_config = cfg
        .instance_config()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let content = ContentHandle::new(content);
    let snapshot = content.snapshot();
    // Before anything serves (Phase 5 Task 12b): a broken script file stops the boot with its line.
    let quest_scripts = crate::quest_scripts::load_quest_scripts_with(
        cfg.quest_scripts_dir.clone(),
        Arc::clone(&snapshot),
        Arc::clone(&clock),
        cfg.quest_script_limits.limits(),
    )
    .await?;
    let loaded = quest_scripts.report();
    tracing::info!(
        target: subsystem::BOOT,
        files = loaded.files,
        quests = loaded.quests,
        special_quests = loaded.special_quests,
        "quest scripts checked"
    );
    step(steps, BootStep::QuestScripts);
    // Before anything serves (Phase 7 Task 6): a broken script file stops the boot with its line.
    let (event_desk, event_scripts) =
        load_event_scripts(cfg.event_scripts_dir.clone(), &snapshot, Arc::clone(&clock))
            .await
            .map_err(BootError::EventScripts)?;
    // Its start items' and its mount or pet entries' ends follow the server's clock (P9-326).
    let characters = Arc::new(PgCharacterRepo::with_clock(
        pool.clone(),
        Arc::clone(&clock),
    ));
    // The key of the web shop's order tokens (Phase 4 Task 28): drawn now, shared read-only by the
    // shop and every instance; a restart makes the open pages' tokens stale (the page reads them
    // again).
    let shop_key = {
        let mut bytes = [0u8; ro_game::cash_shop::token::KEY_BYTES];
        csprng()?.fill_bytes(&mut bytes);
        ro_game::cash_shop::token::ShopKey::new(bytes)
    };
    let cash_shop = Arc::new(ro_db::PgCashShop::new(pool.clone()));
    // K55: the developer test shop (list 1000) is open unless `game.server_settings` says
    // `test_shop_open = false` (npc_shop_item.md 2d.4: a missing row means the default, open), and
    // only where `[items] test_shop_open` allows it at all (final review B m-6: closed in
    // production). The admin command `setting` changes it in the running server.
    let test_shop_open = cfg.items.test_shop_open(
        PgServerSettings::new(pool.clone())
            .get_bool(crate::setting_command::TEST_SHOP_OPEN)
            .await?,
    );

    // Character saves and item transactions share the writer and its per-character order
    // (spec 11.4).
    // Its connections are its own, so no other caller makes a save wait (area review I-2).
    // So do the payments to clans and market (Phase 6 Task 4).
    let social_repositories = social_services::repositories(&pools.writer);
    let (persist, writer_task) = spawn_writer_with(
        Arc::new(PgCharacterRepo::with_clock(
            pools.writer.clone(),
            Arc::clone(&clock),
        )),
        Arc::new(PgItemRepo::new(pools.writer.clone())),
        social_repositories.commits(),
        cfg.persistence,
        Arc::clone(&clock),
    );
    step(steps, BootStep::Persistence);

    // No room outlives its server: the ones of the last run are ended and their players released before
    // anybody can log in (Phase 7 Task 4a, D7). Who had paid and never arrived gets its entry or key back
    // (Task 10).
    let dungeon_rules = DungeonRules::of(&snapshot.event_settings);
    let charges = ro_db::DungeonCharges::new(dungeon_prices(&snapshot, &dungeon_rules));
    let room_ledger: Arc<dyn RoomLedger> = Arc::new(PgRoomLedger::new(pool.clone(), charges));
    let released = release_rooms_of_last_run(&*room_ledger, &*clock).await?;
    if released != ReleasedRooms::default() {
        tracing::warn!(
            target: subsystem::BOOT,
            ?released,
            "rooms of the last run ended; their players are back at their old places"
        );
    }
    let (spawned, room_notices) = spawn_world_with_rooms(
        cfg.world,
        WorldDeps {
            clock: Arc::clone(&clock),
            rng: csprng()?,
            characters: Arc::clone(&characters),
        },
        // The party rules of the settings (`[party]`, P9-294).
        cfg.party.rules(),
        RoomDeps {
            limits: RoomLimits::of(&snapshot.event_settings),
            ledger: Arc::clone(&room_ledger),
        },
    );
    let world = spawned.handle;
    step(steps, BootStep::World);

    let server_zone = cfg
        .server_zone()
        .map_err(|e| BootError::Config(e.to_string()))?;
    // The market tells the tax of its sales to the event service: the castle owner's share (P9-491).
    let (taxes, taxes_heard) = tokio::sync::mpsc::unbounded_channel();
    // The clans tell their disbands to the event service: a running castle war frees a disbanded owner's castle
    // (K425 (b)).
    let (disbands, disbands_heard) = tokio::sync::mpsc::unbounded_channel();
    // The ranking service publishes the book of the king's titles to the market (K412 (8)); nobody holds a title
    // until the service is booted below.
    let (kings, kings_read) = tokio::sync::watch::channel(Arc::default());
    let mut services = social_services::start(social_services::Parts {
        repositories: social_repositories,
        world: &world,
        content: content.clone(),
        serials: Box::new(CsprngSerials::new(csprng()?)),
        bank_serials: Box::new(CsprngSerials::new(csprng()?)),
        clock: Arc::clone(&clock),
        not_ordered: marketplace::not_ordered(&cfg.market_not_ordered_file)
            .map_err(|error| BootError::Config(format!("market_not_ordered_file: {error}")))?,
        server_zone,
        clan_rename_delay: cfg.social.clan_rename_delay(),
        taxes,
        disbands,
        kings: kings_read,
    })
    .await?;

    let plans = plan_instances(cfg, network, &snapshot)?;
    // The zones whose channels open and close by load (Phase 8 Task 25, K113 Q3): their rows are the pool.
    let channel_rows = ChannelRows::new(cfg, network, &snapshot)?;
    let channel_pools = channel_rows.pools();

    // Every listener, before anything serves.
    let ZoneListeners {
        addrs: zone_addrs,
        endpoints,
        announced,
    } = bind_zone_endpoints(network)?;
    let mut addrs = BoundAddrs {
        zone: zone_addrs,
        ..BoundAddrs::default()
    };
    let directory = Arc::new(SessionDirectory::new(
        world.clone(),
        Arc::clone(&characters),
    ));
    // K418 (2), RE 93b1b391c: the chat handshake's GUID, RND and TKN are per-connect values that prove nothing, so no
    // identity token is ever checked: a set RO_CHAT_IDENTITY_KEY is ignored (it would bind nobody).
    if cfg.chat.identity_key().is_some() {
        tracing::warn!(target: subsystem::SOCIAL, "RO_CHAT_IDENTITY_KEY is ignored: the chat handshake carries no identity token (K418 (2)); leave it empty");
    }
    tracing::info!(target: subsystem::SOCIAL, "chat sockets are bound by address; a clan-verified chat socket keeps its character while it is connected (K128, K418 (2))");
    // P11-100 (RE 195fdbf56): the lines of the castle war's room go without a name.
    let (nameless_tx, nameless_rx) = tokio::sync::watch::channel(std::collections::BTreeSet::new());
    drop(crate::nameless_chat::spawn_nameless_watch(
        world.clone(),
        crate::nameless_chat::war_zones(&snapshot),
        nameless_tx,
    ));
    let chat = PeerChatDirectory::new(world.clone(), None).with_nameless(nameless_rx);
    let chat = Arc::new(chat.with_groups(services.groups.clone()));
    let social = SocialServer::bind_with_wire(
        &network.social,
        &cfg.social_tls,
        directory,
        chat,
        wire.clone(),
    )
    .await
    .map_err(social_error)?;
    // The item windows of the clan socket (K319): read when a window asks, a buy goes to the buyer's instance;
    // a lost item is reclaimed by the same buy on its recovery row's terms (K341 (3)). The list is of the month
    // of now (F 31073), counted with the daily reset minute and the zone of the settings.
    social.open_recovery(Arc::new(crate::item_recovery::RecoveryDesk::new(
        Arc::new(world.clone()),
        Arc::new(PgItemRepo::new(pool.clone())),
        content.clone(),
        Arc::clone(&clock),
        ro_game::item_recovery::RecoveryCalendar {
            reset_minute_utc: cfg.daily_reset_minute_utc,
            zone: server_zone,
        },
    )));
    // The in-game ticket window of the clan socket (K301 (3), P9-224): the support tickets of the web window,
    // read and written when the window asks (K171); the GMs answer them in the content editor.
    let ticket_store: Arc<dyn ro_login::support::TicketStore> =
        Arc::new(ro_db::support_ticket::PgSupportTickets::new(pool.clone()));
    social.open_tickets(Arc::new(crate::ticket_desk::SupportTicketDesk::new(
        ticket_store,
        Arc::clone(&clock),
    )));
    // The skill bar profiles of the H menu's Save/Load window (F 20690, RE-3.1): written when the window asks (K171);
    // a load comes once in 10 minutes per character.
    social.open_skill_bars(Arc::new(crate::skill_bar_desk::SkillBarProfiles::new(
        Arc::new(ro_db::skillbar_profile::PgSkillBarProfiles::new(
            pool.clone(),
        )),
        Arc::clone(&clock),
    )));
    // The stat presets of the same window (K415 (3)): written when the window asks (K171), no load limit known.
    social.open_stat_presets(Arc::new(crate::stat_preset_desk::StatPresets::new(
        Arc::new(ro_db::stat_preset::PgStatPresets::new(pool.clone())),
    )));
    for service in Service::ALL {
        for addr in social.local_addrs(service) {
            addrs.social.push((service, addr));
        }
    }
    let social_ports = social_ports(&social, &network.clan_host)?;
    let clan_sockets = social.clans();
    let companions = services.connect(social_services::Sockets {
        world: &world,
        social: &social,
        characters: Arc::clone(&characters),
        pool,
        content: &snapshot,
        clock: Arc::clone(&clock),
        rng: csprng()?,
    });
    let login_config = login_config(cfg, network)?;
    let login = LoginListeners::bind(&login_config)
        .await
        .map_err(login_error)?;
    addrs.login = Some(bound(
        || "login API".to_owned(),
        login_config.bind,
        login.local_addr(),
    )?);
    if let (Some(configured), Some(addr)) = (login_config.dev_bind, login.dev_local_addr()) {
        addrs.login_dev = Some(bound(|| "login API (dev)".to_owned(), configured, addr)?);
    }
    let panel = crate::account_panel::bind(cfg, network, &login_config.limits).await?;
    let editor = crate::content_editor::bind(cfg, &login_config.limits).await?;
    if let Some((listener, _)) = &panel {
        let configured = network.panel.map_or(login_config.bind, |(addr, _)| addr);
        addrs.panel = Some(bound(
            || "account panel".to_owned(),
            configured,
            listener.local_addr(),
        )?);
    }
    step(steps, BootStep::Listeners);

    // A gate into another zone and a GM teleport into another zone ask World (Phase 2 Tasks 27 and
    // 29); the zones this server opens channels of are the ones it serves (K122 G4).
    let world_transfers = Arc::new(
        WorldTransfers::new(world.clone(), plans.iter().map(|plan| plan.def.zone))
            .with_social(services.ports.clone())
            .with_companions(companions)
            // Phase 6 Task 19: the players' reports about chat; the task ends with the instances.
            .with_reports(spawn_reports(PgReportStore::new(pool.clone())).0),
    );
    // The event service answers from the end of its boot on (Phase 7 Task 5); a command that comes earlier
    // waits.
    let (event_commands, event_inbox) = EventDirectorHandle::channel();
    let (rankings, ranking_inbox) = RankingHandle::channel();
    // The GM commands of both carriers (Phase 2 Task 29): the admin API's and the GM panel's go
    // through one context.
    let gm_notices = spawn_gm_notices(social.notices());
    let gm_audit = spawn_gm_audit(PgAccountEvents::new(pool.clone()), Arc::clone(&clock));
    // P9-620: a GM's authority changed straight in the database ends its session within a short while.
    drop(crate::gm_authority::spawn_authority_watch(
        world.clone(),
        PgAccountRepo::new(pool.clone()),
    ));
    let gm = GmContext {
        world: world.clone(),
        transfer: world_transfers.clone(),
        development: cfg.mode == Mode::Development,
        // A global notice (the panel's and the admin API's) goes to every verified clan socket.
        notices: Some(gm_notices.clone()),
        clock: Arc::clone(&clock),
        audit: Some(gm_audit.clone()),
        events: Some(event_commands.clone()),
    };
    let content_desk = ContentDesk::new(pool.clone(), content.clone());
    let registry = admin_registry(RegistryParts {
        cfg,
        network,
        latch,
        pool,
        world: &world,
        admin: &admin,
        clock: &clock,
        gm: &gm,
        content_desk: &content_desk,
        event_commands: &event_commands,
        rankings: &rankings,
        event_desk,
        cash_shop: &cash_shop,
        quest_scripts: &quest_scripts,
    })?;
    let admin = spawn_admin(
        admin.config,
        registry,
        admin.events,
        admin.metrics,
        admin.log_tail,
    )
    .map_err(admin_error)?;
    step(steps, BootStep::Admin);

    // Every generator before the first instance, so nothing below can fail but the instances.
    let endpoint_deps = endpoint_deps(endpoints.len(), cfg, &clock, &wire)?;
    let login_rng = csprng()?;
    let panel_rng = csprng()?;
    let editor_rng = csprng()?;

    let movement = cfg
        .movement
        .config()
        .map_err(|e| BootError::Config(e.to_string()))?;
    let transfers: Arc<dyn TransferPort> = world_transfers;
    let server = server_number(network)?;
    let session = tcp_session_deps(
        Arc::clone(&snapshot),
        social_ports,
        cfg.speed_check,
        movement,
        wire,
        transfers,
        server_zone,
        server,
    );
    let save_interval = Duration::from_secs(cfg.persistence.save_interval_s.get());
    let jail = crate::jail::Jail::new(ro_db::jail::PgJail::new(pool.clone()), content.clone())
        .in_zone(server_zone);
    let serves_island = plans
        .iter()
        .any(|plan| plan.def.zone == ro_game::jail::JAIL_ZONE);
    report_island(&jail, serves_island).await;
    let gm_forward = crate::gm_panel::spawn_gm_forward(
        gm.clone(),
        Arc::new(PgAccountRepo::new(pool.clone())),
        crate::gm_panel::Desks {
            content: Some(content_desk.clone()),
            jail: Some(jail.clone()),
            // The typed punishments (G-P8-56) through the one way in of Phase 6.
            moderation: Some(Moderation::new(
                PgModeration::new(pool.clone()),
                world.clone(),
                Arc::clone(&clock),
            )),
        },
    );
    let jail_desk = crate::jail::spawn_jail_desk(gm.clone(), jail);
    // One desk for every channel: the count of wrong protection passwords is the account's (Phase 4
    // Task 11c). Its own two permits keep a flood of them away from the logins' hashing. It reads the
    // accounts' 2FA itself (K412 (2)); without RO_TOTP_KEY an account that has it on cannot lock or unlock.
    let totp_key = cfg
        .totp_key()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    if totp_key.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the account web panel offers no 2fa for the item lock: RO_TOTP_KEY is not set"
        );
    }
    let totp = TotpSource {
        lookup: Arc::new(PgAccountPanel::new(pool.clone())),
        key: totp_key.clone(),
    };
    let (seal_desk, seal_changes) =
        spawn_seal_desk_with_totp(PasswordHasher::new(SEAL_PERMITS), Arc::clone(&clock), totp);
    // Reads what waits for the players, off the ticks (Phase 7 Task 7).
    let rewards = spawn_reward_desk(Arc::new(ro_db::PgPendingRewardRepo::new(pool.clone())));
    // Reads the New Year pool of broken items for the present boxes, off the ticks (K412 (3)).
    let broken_pool =
        ro_game::broken_pool::desk::spawn_pool_desk(Arc::new(PgItemRepo::new(pool.clone())));
    let mut instances: Vec<InstanceHandle> = Vec::new();
    let mut violation_policy =
        crate::violation_config::policy(cfg.violation.as_ref(), cfg.violation_rule.as_deref())
            .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let events = PgAccountEvents::new(pool.clone());
    let past = past_kicks(&events, &*clock, &violation_policy.rules).await?;
    // G-P8-53: the GMs' list of kicks reads them as the rules do.
    let kick_review = ro_login::kicks::KickReview {
        window: violation_policy.rules.review_window(),
        kicks: violation_policy.rules.review_kicks(),
    };
    let ledgers = past_ledgers(&past, clock.now(), &violation_policy.rules);
    world
        .restore_ledgers(ledgers)
        .await
        .map_err(BootError::World)?;
    violation_policy.kicks = Some(spawn_kick_log(events, Arc::clone(&clock)));
    spawn_daily_purges(cfg, pool, &clock);
    // The accepts and abandons of quests, written off the ticks (K388).
    let quest_history = crate::quest_log::spawn_quest_log(ro_db::PgQuestLog::new(pool.clone()));
    violation_policy.world = Some(world.clone());
    let play_log =
        crate::play_log::spawn_play_log(PgAccountEvents::new(pool.clone()), Arc::clone(&clock));
    let hardware = hardware_log(cfg, pool, &clock, &world)?;
    // Phase 8 Task 18: the navmeshes of the levels, read off the async threads.
    let navmeshes = Arc::new(crate::boot::load_navmeshes(cfg).await);
    // The one place that starts instances (Phase 7 Task 4a): the channels below and the rooms of events
    // and dungeons later, each with the links of Phase 8.
    let factory = Arc::new(InstanceFactory {
        config: instance_config,
        clock: Arc::clone(&clock),
        closed: spawned.instance_closed.clone(),
        session,
        persist: persist.clone(),
        save_interval,
        gold_carry_cap: snapshot.mechanics.gold_carry_cap(),
        // A leaving player never outwaits the stop of its instance (Phase 8 Task 11).
        pending_deadline: leave_wait(Duration::from_secs(cfg.persistence.drain_deadline_s.get())),
        test_shop_open,
        helper_every_channel: cfg.items.helper_every_channel,
        permissive_equip: cfg.items.permissive_equip,
        seal_desk: seal_desk.clone(),
        shop_key: shop_key.clone(),
        rewards,
        broken_pool,
        interest: cfg.interest.clone(),
        gm_forward,
        gm_notices: gm_notices.clone(),
        npc: cfg.npc,
        quest_scripts,
        // The quest rules of the settings (`[quest]`, P9-294; `[quest_wheel]` and `daily_reset_minute_utc`,
        // P9-355).
        quest: cfg.quest_settings(),
        // What a running server connects an instance with (Phase 8, `InstanceLinks`).
        links: InstanceLinks {
            content: Some(content.clone()),
            policy: Some(violation_policy),
            gm_audit: Some(gm_audit.clone()),
            hardware,
            play_log: Some(play_log),
            quest_history: Some(quest_history),
            jail: Some(jail_desk),
            // `[items] announce_rare_drops` (K308 (5)).
            announce_rare_drops: cfg.items.announce_rare_drops,
            // `[items] upgrade_captcha_every` (K324).
            upgrade_captcha_every: Some(cfg.items.upgrade_captcha_every),
            // The check of the keys after a stretch of play (K363, P9-450; guessed).
            random_captcha_every: Some(ro_game::captcha::RANDOM_EVERY),
            // `[items] macro_captchas_off` (K401 (3), development only).
            macro_captchas_off: cfg.items.macro_captchas_off,
        },
        navmeshes,
    });
    // Rooms and channels opened by load are numbered after every planned channel, opened at the boot or not.
    let numbers = Arc::new(InstanceNumbers::after(
        plans
            .iter()
            .map(|plan| plan.id)
            .max()
            .unwrap_or(InstanceId(0)),
    ));
    // A pooled zone starts with its first channel; World opens the others by load.
    open_boot_channels(
        boot_channels(plans, &channel_pools),
        &factory,
        &announced,
        &world,
        &mut instances,
    )
    .await?;
    // The rooms of events and dungeons (Phase 7 Task 4a): opened while the server runs, at the endpoints
    // of their zones.
    let room_zones_here = room_zones(&snapshot);
    let room_endpoints = room_endpoints(network, &room_zones_here);
    let room_channels = room_channels(network, &room_zones_here);
    // An attached event needs a channel of its zone (K399 (1)): the zones of the rows this server opens.
    let channel_zones: BTreeSet<ZoneId> = channel_rows.rows().iter().map(|row| row.zone).collect();
    let mut closed = BTreeSet::new();
    for (event, why) in closed_events(&snapshot, &room_endpoints, &channel_zones) {
        closed.insert(event.id);
        tracing::warn!(
            target: subsystem::BOOT,
            event_id = event.id.0,
            event = %event.code,
            "the event stays off: {}",
            why.as_str()
        );
    }
    let dungeon_desk = Arc::new(OnceLock::new());
    let rooms = RoomKeeper::new(
        world.clone(),
        room_ledger,
        Arc::new(
            ServerRooms::new(
                Arc::clone(&factory),
                Arc::clone(&snapshot),
                room_endpoints,
                announced.clone(),
                (cfg.instance.npc_actor_ids, cfg.instance.spawned_actor_ids),
                Arc::clone(&numbers),
                Arc::clone(&dungeon_desk),
            )
            .with_channels(room_channels),
        ),
        Arc::clone(&clock),
    );
    let rooms_task = tokio::spawn(Arc::clone(&rooms).serve(room_notices));
    // The dungeons (Phase 7 Task 10).
    start_dungeons(DungeonParts {
        pool,
        world: &world,
        snapshot: &snapshot,
        clock: &clock,
        rooms: &rooms,
        rules: dungeon_rules,
        services: &mut services,
        clan_sockets: clan_sockets.clone(),
        instances: &instances,
        dungeon_desk: &dungeon_desk,
    })
    .await?;
    // Channels by load (Phase 8 Task 25, G-P8-17): from here on World opens the next channel of a pooled zone
    // when every open one is at its limit and closes one that stayed empty; the desk above is set, so a
    // channel opened by load is connected with it like the boot's. The same starter opens a channel of any
    // zone again after its instance panicked (K274 (3), G-P8-24), so World gets it also without a pool.
    let starter = ServerChannels::new(
        factory,
        Arc::clone(&snapshot),
        channel_rows,
        announced.clone(),
        Arc::clone(&numbers),
        Arc::clone(&dungeon_desk),
    );
    let has_pools = !channel_pools.is_empty();
    world
        .manage_channels(ChannelPools {
            zones: channel_pools,
            starter: Arc::new(starter),
        })
        .await
        .map_err(|error| {
            stop_instances(&instances);
            BootError::World(error)
        })?;
    if has_pools {
        // Wakes World without another message, so an empty channel closes in time; ends with World.
        drop(spawn_channel_review(world.clone(), REVIEW_EVERY));
    }
    start_games_events_and_rankings(PlayParts {
        pool,
        world: &world,
        snapshot: &snapshot,
        clock: &clock,
        clan_sockets,
        rankings: &rankings,
        clans: services.clans(),
        rooms: &rooms,
        event_scripts,
        closed,
        event_inbox,
        events: event_commands.clone(),
        ranking_inbox,
        instances: &instances,
        server_zone,
        taxes: taxes_heard,
        disbands: disbands_heard,
        boxes: services.boxes(),
        kings,
    })
    .await?;
    step(steps, BootStep::Instances);

    let mut endpoint_tasks = Vec::new();
    for ((tcp, udp), (tcp_deps, udp_deps)) in endpoints.into_iter().zip(endpoint_deps) {
        for task in [
            tokio::spawn(tcp.run(world.clone(), tcp_deps)),
            tokio::spawn(udp.run(world.clone(), udp_deps)),
        ] {
            endpoint_tasks.push(WatchedTask::new(GameTask::ZoneEndpoint, task));
        }
    }
    step(steps, BootStep::ZoneEndpoints);

    let (stop_accepting, stop_rx) = watch::channel(false);
    let social_task = start_side_services(&world, social, &clock, &stop_rx);
    step(steps, BootStep::SideServices);

    // K234 (3): a long database outage closes the logins, then moves the players out.
    let (outage_tx, outage) = watch::channel(OutagePhase::Open);
    tokio::spawn(watch_outage(
        persist.clone(),
        cfg.outage.unwrap_or_default(),
        gm,
        outage_tx,
        stopped(stop_rx.clone()),
    ));

    let login_task = start_login(LoginParts {
        cfg,
        pool,
        world: &world,
        login,
        login_config: &login_config,
        characters,
        cash_shop: &cash_shop,
        content,
        shop_key,
        clock,
        announced,
        outage: &outage,
        login_rng,
        panel_rng,
        editor_rng,
        gm_notices: &gm_notices,
        gm_audit: &gm_audit,
        panel,
        editor,
        seal: (seal_desk, seal_changes),
        totp: totp_key,
        content_desk,
        kick_review,
        stop_rx,
    })?;
    step(steps, BootStep::Login);

    Ok(Game {
        world,
        world_task: WatchedTask::new(GameTask::World, spawned.task),
        writer_task: WatchedTask::new(GameTask::PersistenceWriter, writer_task),
        persist,
        instances,
        rooms,
        events: event_commands,
        rooms_task,
        endpoint_tasks,
        services,
        social_task,
        login_task,
        stop_accepting,
        admin,
        addrs,
        outage,
        drain_deadline: Duration::from_secs(cfg.persistence.drain_deadline_s.get()),
    })
}
