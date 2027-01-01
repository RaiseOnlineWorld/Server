//! The dungeons, the games, the events and the rankings at the start of the game (P9-411: moved from the start in
//! `wiring.rs`): the dungeon desk and the boss of the clans, the lucky draw and the spin board on the clan sockets, the event service and the ranking
//! service, each ending or resuming what the last run left before anybody plays.

use ro_game::event::dungeon::port::DungeonDesk;
use ro_game::social::ClanHandle;
use ro_game::world::event::service::EventCommands;
use ro_game::world::ranking::service::RankingCommands;
use ro_script::event::LuaEventSource;
use ro_social::ClanSockets;
use ro_util::EventId;

use super::*;

/// What the games, the events and the rankings start with.
pub(super) struct PlayParts<'a> {
    pub(super) pool: &'a PgPool,
    pub(super) world: &'a WorldHandle,
    pub(super) snapshot: &'a Arc<Content>,
    pub(super) clock: &'a Arc<dyn Clock>,
    pub(super) clan_sockets: ClanSockets,
    pub(super) rankings: &'a RankingHandle,
    /// The clans' owner (a handle: a borrow of the services would be held across the awaits).
    pub(super) clans: ClanHandle,
    pub(super) rooms: &'a Arc<RoomKeeper>,
    pub(super) event_scripts: Arc<LuaEventSource>,
    pub(super) closed: BTreeSet<EventId>,
    pub(super) event_inbox: EventCommands,
    /// The address of the event service, for the castle tax window (P11-104).
    pub(super) events: ro_game::world::event::service::EventDirectorHandle,
    pub(super) ranking_inbox: RankingCommands,
    pub(super) instances: &'a [InstanceHandle],
    pub(super) server_zone: ServerZone,
    /// The tax of the market's sales, for the castle owner's share (P9-491).
    pub(super) taxes:
        tokio::sync::mpsc::UnboundedReceiver<ro_game::event::castle_war::tax::CollectedTax>,
    /// The clans that were disbanded, for a running castle war (K425 (b)).
    pub(super) disbands: tokio::sync::mpsc::UnboundedReceiver<ro_util::ClanId>,
    /// The market's owner of the My Orders boxes: a lucky draw pays into them (K409 (9)).
    pub(super) boxes: Arc<dyn ro_game::social::clan::BoxKeeper>,
    /// Where the ranking service publishes the book of the king's titles for the market (K412 (8)).
    pub(super) kings: tokio::sync::watch::Sender<Arc<ro_game::world::ranking::title::KingTitles>>,
}

/// Starts the games, the events and the rankings; a failure asks the started instances to stop.
pub(super) async fn start_games_events_and_rankings(parts: PlayParts<'_>) -> Result<(), BootError> {
    let PlayParts {
        pool,
        world,
        snapshot,
        clock,
        clan_sockets,
        rankings,
        clans,
        rooms,
        event_scripts,
        closed,
        event_inbox,
        events,
        ranking_inbox,
        instances,
        server_zone,
        taxes,
        disbands,
        boxes,
        kings,
    } = parts;
    // The lucky draw and the spin board on the clan sockets (Phase 7 Tasks 28 and 30b).
    let games = Arc::new(Games::new(
        world.clone(),
        Arc::clone(snapshot),
        pool,
        Arc::clone(clock),
        csprng()?,
    ));
    let (lucky_news, lucky_heard) = tokio::sync::mpsc::unbounded_channel();
    clan_sockets.open_games(Arc::new(GamesDesk(Arc::clone(&games))));
    clan_sockets.open_kings(Arc::new(Kings(rankings.clone())));
    // The events (Phase 7 Task 5): what the last run of the server left is ended or goes on here, before the
    // endpoints and the login API serve anybody.
    let zone = event_zone(pool).await?;
    // The castle tax window (P11-104): the clans say who asks, the event service knows the castle; its history shows
    // the event zone's times (K418 (1)).
    clan_sockets.open_castle_tax(Arc::new(crate::castle_tax::CastleTaxes {
        clans: clans.clone(),
        events,
        zone,
    }));
    tokio::spawn(crate::games::spread(games, clan_sockets, lucky_heard));
    // The clans hear whether a war of the castles runs (P9-415).
    let (castle_war_news, mut castle_war_heard) = tokio::sync::mpsc::unbounded_channel();
    let war_clans = clans.clone();
    tokio::spawn(async move {
        while let Some(running) = castle_war_heard.recv().await {
            let told = war_clans
                .ask(
                    ro_util::CharacterId(0),
                    ro_game::social::ClanCommand::CastleWar { running },
                )
                .await;
            if let Err(refusal) = told {
                tracing::warn!(%refusal, running, "the clans did not hear of the castle war");
            }
        }
    });
    let events = EventService::boot(
        EventDeps {
            world: world.clone(),
            rooms: Arc::clone(rooms),
            runs: Arc::new(PgRunLedger::new(pool.clone())),
            content: Arc::clone(snapshot),
            clock: Arc::clone(clock),
            rng: csprng()?,
            lucky: Arc::new(LuckyDrawRepo::new(pool.clone())),
            hunts: Arc::new(HuntingRaceRepo::new(pool.clone())),
            races: Arc::new(ro_db::CollectionRaceRepo::new(pool.clone())),
            lucky_news: Some(lucky_news),
            castle_war_news: Some(castle_war_news),
            taxes: Some(taxes),
            disbands: Some(disbands),
            seeds: csprng()?,
            boxes: Some(Arc::clone(&boxes)),
            scripts: event_scripts,
            zone,
            closed,
        },
        event_inbox,
    )
    .await
    .inspect_err(|_| stop_instances(instances))?;
    let events_task = tokio::spawn(events.run());
    tokio::spawn(async move {
        // The players go on without events; the operator has to know.
        if let Err(error) = events_task.await {
            tracing::error!(target: subsystem::BOOT, %error, "event service failed: no event starts or ends until a restart");
        }
    });
    // The rankings (Phase 7 Task 25): a season whose end passed is closed here, before anybody plays. A season
    // ends with the month of the action points (K247 (4)): on the day of `SeasonResetDayOfMonth` at the daily reset.
    let ranking_service = RankingService::boot(
        RankingDeps {
            halls: Arc::new(world.clone()),
            ledger: Arc::new(PgRankingLedger::new(pool.clone())),
            clans: Arc::new(clans),
            content: Arc::clone(snapshot),
            clock: Arc::clone(clock),
            rule: Some(season_rule(zone, &snapshot.mechanics, server_zone)?),
            boxes: Some(boxes),
        },
        ranking_inbox,
    )
    .await
    .inspect_err(|_| stop_instances(instances))?
    .publishing_titles(kings);
    let ranking_task = tokio::spawn(ranking_service.run());
    tokio::spawn(async move {
        // The players go on without titles; the operator has to know.
        if let Err(error) = ranking_task.await {
            tracing::error!(target: subsystem::BOOT, %error, "ranking service failed: no titles change until a restart");
        }
    });
    Ok(())
}

/// What the dungeons and the boss of the clans start with.
pub(super) struct DungeonParts<'a> {
    pub(super) pool: &'a PgPool,
    pub(super) world: &'a WorldHandle,
    pub(super) snapshot: &'a Arc<Content>,
    pub(super) clock: &'a Arc<dyn Clock>,
    pub(super) rooms: &'a Arc<RoomKeeper>,
    pub(super) rules: DungeonRules,
    pub(super) services: &'a mut SocialServices,
    pub(super) clan_sockets: ClanSockets,
    pub(super) instances: &'a [InstanceHandle],
    pub(super) dungeon_desk: &'a Arc<OnceLock<DungeonDesk>>,
}

/// The dungeons (Phase 7 Task 10) and the boss of the clans (Task 11c): the desk, connected with every
/// instance started so far and set for the rooms and the channels opened later.
///
/// # Errors
/// [`BootError::Rng`] when the operating system's generator fails.
pub(super) async fn start_dungeons(parts: DungeonParts<'_>) -> Result<(), BootError> {
    let DungeonParts {
        pool,
        world,
        snapshot,
        clock,
        rooms,
        rules: dungeon_rules,
        services,
        clan_sockets,
        instances,
        dungeon_desk,
    } = parts;
    let (clan_rooms, shown_rooms) = tokio::sync::watch::channel(ClanRooms::new());
    let desk = spawn_dungeon_desk(DungeonDeps {
        world: world.clone(),
        keeper: Arc::clone(rooms),
        content: Arc::clone(snapshot),
        entries: Arc::new(ro_db::DungeonEntryRepo::new(pool.clone())),
        groups: Arc::new(WorldParties(world.clone())),
        clock: Arc::clone(clock),
        rng: csprng()?,
        rules: dungeon_rules,
        clan_rooms,
    });
    // The boss of the clans (Task 11c).
    let bosses = ClanBosses {
        clans: services.clans(),
        world: world.clone(),
        desk: desk.clone(),
        rooms: shown_rooms,
        top_level_points: snapshot
            .mechanics
            .count(ro_content::CountKey::ClanBossTopLevelActionPoints),
    };
    clan_sockets.open_bosses(Arc::new(bosses.clone()));
    // The Sevenfold gate window's travel (BATCH18-G).
    clan_sockets.open_sevenfold(Arc::new(crate::sevenfold_gate::SevenfoldGate {
        world: world.clone(),
    }));
    if let Some(changes) = services.take_clan_changes() {
        tokio::spawn(bosses.follow(clan_sockets.clone(), changes));
    }
    for instance in instances {
        let connect = InstanceInput::Dungeon(Box::new(DungeonInput::Connect(desk.clone())));
        if instance.tx.send(connect).await.is_err() {
            tracing::warn!(
                instance_id = instance.id.0,
                "instance ended before the dungeon desk began"
            );
        }
    }
    // Ends with World.
    spawn_party_watch(world, desk.clone());
    // A room is opened by the desk itself, so it is there before the first one.
    let _ = dungeon_desk.set(desk);
    Ok(())
}
