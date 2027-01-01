//! The social services of the server in one place: the owners of the clans and of the market, and the
//! friends with the party board (Phase 6). [`crate::wiring`] starts them in the order the boot needs:
//!
//! 1. [`repositories`] before the persistence writer, which commits the payments;
//! 2. [`start`] after World and before the side services: the chat asks for clans from its first line on;
//! 3. [`SocialServices::connect`] once the clan sockets are bound and before the first instance;
//! 4. [`SocialServices::stop`] after the side services and **before** the instances and the writer, which a
//!    running payment still needs (K94).

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::Arc;

use rand::CryptoRng;
use ro_content::{Content, ContentHandle};
use ro_db::{CharacterRepo, DbError, PgClanRepo, PgFriendRepo, PgMarketRepo, PgPool};
use ro_game::item::SerialSource;
use ro_game::server_zone::ServerZone;
use ro_game::social::actor::{self, ActorDeps};
use ro_game::social::clan::{CLAN_SWEEP_CLOCK, ClanNews, ClanRules, Clans, spawn_clan_sweep};
use ro_game::social::companions::Companions;
use ro_game::social::market::{Market, MarketRules, SWEEP_CLOCK, spawn_sweep};
use ro_game::social::{
    ActorPorts, ClanHandle, Groups, MarketHandle, SocialCommit, SocialRepos, spawn_item_shows,
};
use ro_game::world::WorldHandle;
use ro_social::SocialServer;
use ro_util::{Clock, ItemId};
use tokio::sync::broadcast;

use crate::clan_yard::ClanLook;
use crate::clans::{ClanDesk, tell_sockets};
use crate::companions::{self, CompanionParts};
use crate::marketplace::MarketWindow;

/// The messages that wait for each service (ours): one login sends a handful.
const QUEUE: NonZeroUsize = match NonZeroUsize::new(1024) {
    Some(queue) => queue,
    None => NonZeroUsize::MIN,
};

/// The repositories of clans and market.
pub struct Repositories {
    clans: Arc<PgClanRepo>,
    market: Arc<PgMarketRepo>,
}

impl Repositories {
    /// Where the records of the services are committed: by the writer and by the owners alike.
    pub fn commits(&self) -> Arc<dyn SocialCommit> {
        Arc::new(SocialRepos::new(
            Arc::clone(&self.clans),
            Arc::clone(&self.market),
        ))
    }
}

/// The repositories on the connections of the persistence writer.
pub fn repositories(writer: &PgPool) -> Repositories {
    Repositories {
        clans: Arc::new(PgClanRepo::new(writer.clone())),
        market: Arc::new(PgMarketRepo::new(writer.clone())),
    }
}

/// What [`start`] needs.
pub struct Parts<'a> {
    /// The repositories.
    pub repositories: Repositories,
    /// World, the way to the instances.
    pub world: &'a WorldHandle,
    /// The content, followed through reloads (Phase 8 Task 22): the owners of clans and market take a new one
    /// before their next message, the clan sockets and the marketplace's window with their next request.
    pub content: ContentHandle,
    /// The serials of the goods the market makes.
    pub serials: Box<dyn SerialSource>,
    /// The serials of the parts of stacks in the Clan Banks.
    pub bank_serials: Box<dyn SerialSource>,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// The items nobody may order in the marketplace.
    pub not_ordered: BTreeSet<ItemId>,
    /// The server's local time, in which the marketplace's goods name the end of a timed item.
    pub server_zone: ServerZone,
    /// How long a clan's bought name waits before it shows (the setting `social.clan_rename_delay_s`, K392).
    pub clan_rename_delay: jiff::SignedDuration,
    /// Where the market tells the tax of its committed sales: the event service's share of the castle owner
    /// (Phase 7 Task 23b, P9-491).
    pub taxes: tokio::sync::mpsc::UnboundedSender<ro_game::event::castle_war::tax::CollectedTax>,
    /// Where the clans tell every disband: the event service frees the castle of a running war (K425 (b)).
    pub disbands: tokio::sync::mpsc::UnboundedSender<ro_util::ClanId>,
    /// Who holds which king's title, as the ranking service publishes it: the market spares the Trader its tax
    /// (K412 (8)).
    pub kings: tokio::sync::watch::Receiver<Arc<ro_game::world::ranking::title::KingTitles>>,
}

/// The running services.
#[derive(Debug)]
pub struct SocialServices {
    clans: ClanHandle,
    diaries: Arc<PgClanRepo>,
    market: MarketHandle,
    /// The market for the auction sockets.
    window: Arc<MarketWindow>,
    /// Parties, clans and alliances for the chat.
    pub groups: Groups,
    /// The ways of the instances to clans, market and shown items.
    pub ports: ActorPorts,
    news: Option<broadcast::Receiver<ClanNews>>,
    changes: Option<broadcast::Receiver<ClanNews>>,
    look: ClanLook,
    companions: Option<Companions>,
}

/// Loads clans and market and starts their owners.
///
/// # Errors
/// The database failed.
pub async fn start(parts: Parts<'_>) -> Result<SocialServices, DbError> {
    let commits = parts.repositories.commits();
    let Repositories {
        clans: clan_repo,
        market: market_repo,
    } = parts.repositories;
    let deps = ActorDeps {
        route: Arc::new(parts.world.clone()),
        commits,
        clock: parts.clock,
        queue: QUEUE,
    };
    // One copy of the market's rules: its owner and every instance judge by the same (P9-293).
    // K351: from the mechanic settings, today's values as their defaults.
    let market_rules = MarketRules::from_mechanics(&parts.content.snapshot().mechanics);
    let market = Market::load(
        market_repo,
        parts.content.snapshot(),
        market_rules,
        parts.serials,
    )
    .await?
    .following(parts.content.clone())
    .refusing_orders_for(parts.not_ordered.iter().copied())
    .reporting_tax(parts.taxes)
    .sparing_tax_by_title(parts.kings);
    // Before the owner's task takes it: the instances look at its merchants once a tick.
    let merchants = market.merchants();
    let window = MarketWindow::new(
        merchants.clone(),
        parts.content.clone(),
        &parts.not_ordered,
        parts.server_zone,
    );
    let (market, _) = actor::spawn(market, deps.clone());
    spawn_sweep(market.clone(), SWEEP_CLOCK);
    let rules = ClanRules::from_mechanics(&parts.content.snapshot().mechanics)
        .in_zone(parts.server_zone)
        .with_rename_delay(parts.clan_rename_delay);
    let look = ClanLook {
        rules,
        content: parts.content.clone(),
        clock: Arc::clone(&deps.clock),
    };
    let diaries = Arc::clone(&clan_repo);
    let clans = Clans::load(clan_repo, parts.content.snapshot(), rules)
        .await?
        .following(parts.content.clone())
        .with_boxes(Arc::new(market.clone()))
        .with_serials(parts.bank_serials)
        .reporting_disbands(parts.disbands);
    let news = clans.news();
    // K298 (3): World places a player beside its clan. Before the owner's task starts, so every projection
    // that passes World later is newer than this roster.
    if let Err(error) = parts.world.clan_roster(clans.roster()).await {
        tracing::warn!(%error, "the clan roster did not reach World");
    }
    let (clans, _) = actor::spawn(clans, deps);
    // The first look ends what was finished while the server was down.
    spawn_clan_sweep(clans.clone(), CLAN_SWEEP_CLOCK);
    let groups = Groups::new(parts.world.clone(), clans.clone());
    let route = Arc::new(parts.world.clone());
    let (shows, _) = spawn_item_shows(Arc::new(groups.clone()), route, QUEUE);
    Ok(SocialServices {
        ports: ActorPorts {
            clan: Arc::new(clans.clone()),
            shows: Arc::new(shows),
            market: Arc::new(market.clone()),
            merchants,
            rules: market_rules,
        },
        clans,
        diaries,
        market,
        window: Arc::new(window),
        groups,
        changes: Some(news.resubscribe()),
        news: Some(news),
        look,
        companions: None,
    })
}

/// What [`SocialServices::connect`] needs.
pub struct Sockets<'a, R> {
    /// World.
    pub world: &'a WorldHandle,
    /// The bound side services.
    pub social: &'a SocialServer,
    /// The characters.
    pub characters: Arc<R>,
    /// The connections for the friend lists.
    pub pool: &'a PgPool,
    /// The content.
    pub content: &'a Content,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// Draws the names of friend invitations.
    pub rng: Box<dyn CryptoRng + Send>,
}

impl SocialServices {
    /// The news of the clans for the dungeon desk; `None` = taken.
    pub fn take_clan_changes(&mut self) -> Option<broadcast::Receiver<ClanNews>> {
        self.changes.take()
    }

    /// The clans' owner.
    pub fn clans(&self) -> ClanHandle {
        self.clans.clone()
    }

    /// The market as the keeper of the My Orders boxes: another service that writes an entry tells it (K409 (9)).
    pub fn boxes(&self) -> Arc<dyn ro_game::social::clan::BoxKeeper> {
        Arc::new(self.market.clone())
    }

    /// Lets the clan sockets reach the clans and the auction sockets the market, starts the friends and the party board, and gives the way of
    /// the instances to them.
    pub fn connect<R: CharacterRepo + 'static>(&mut self, parts: Sockets<'_, R>) -> Companions {
        parts
            .social
            .market()
            .open(Arc::<MarketWindow>::clone(&self.window));
        let sockets = parts.social.clans();
        sockets.open(Arc::new(ClanDesk::new(
            self.clans.clone(),
            Arc::clone(&self.diaries),
            parts.world.clone(),
            parts.characters,
            self.look.clone(),
        )));
        if let Some(news) = self.news.take() {
            tokio::spawn(tell_sockets(news, sockets, self.look.clone()));
        }
        let companions = companions::start(CompanionParts {
            world: parts.world,
            sockets: parts.social.companions(),
            friends: Arc::new(PgFriendRepo::new(parts.pool.clone())),
            zones: &parts.content.zones,
            clock: parts.clock,
            rng: parts.rng,
            queue: QUEUE,
        });
        self.companions = Some(companions.clone());
        companions
    }

    /// Refuses new requests and waits for the running ones. It waits as long as the database does not
    /// answer: the caller sets the limit.
    pub async fn stop(&self) {
        // A kick makes the market read a box again, so the clans end first.
        self.clans.stop().await;
        self.market.stop().await;
        if let Some(companions) = &self.companions {
            companions.friends.stop().await;
        }
    }
}
