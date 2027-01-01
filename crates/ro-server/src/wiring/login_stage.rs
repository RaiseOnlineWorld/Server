//! The login API and its web windows at the end of the start of the game (P9-411: moved from the start in
//! `wiring.rs`): the web shop on the login listener, the login state, the reset warnings, the account panel
//! and the content editor.

use ro_game::cash_shop::token::ShopKey;
use ro_game::gm::{GmAudit, GmNotice};
use ro_login::PanelListener;
use ro_login::kicks::KickReview;
use ro_login::panel::PanelOrigin;
use tokio::sync::mpsc;

use crate::account_panel::SealDeskEnds;

use super::*;

/// What the login API and its windows start with.
pub(super) struct LoginParts<'a> {
    pub(super) cfg: &'a Config,
    pub(super) pool: &'a PgPool,
    pub(super) world: &'a WorldHandle,
    pub(super) login: LoginListeners,
    pub(super) login_config: &'a LoginConfig,
    pub(super) characters: Arc<PgCharacterRepo>,
    pub(super) cash_shop: &'a Arc<ro_db::PgCashShop>,
    pub(super) content: ContentHandle,
    pub(super) shop_key: ShopKey,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) announced: HashMap<EndpointId, SocketAddr>,
    pub(super) outage: &'a watch::Receiver<OutagePhase>,
    pub(super) login_rng: Box<dyn CryptoRng + Send>,
    pub(super) panel_rng: Box<dyn CryptoRng + Send>,
    pub(super) editor_rng: Box<dyn CryptoRng + Send>,
    pub(super) gm_notices: &'a mpsc::Sender<GmNotice>,
    pub(super) gm_audit: &'a mpsc::Sender<GmAudit>,
    pub(super) panel: Option<(PanelListener, PanelOrigin)>,
    pub(super) editor: Option<(PanelListener, PanelOrigin)>,
    pub(super) seal: SealDeskEnds,
    /// The key of the 2FA secrets (K412 (2)); `None`: the panel offers no 2FA.
    pub(super) totp: Option<ro_db::totp::TotpKey>,
    pub(super) content_desk: ContentDesk,
    pub(super) kick_review: KickReview,
    pub(super) stop_rx: watch::Receiver<bool>,
}

/// Starts the login API with its web shop, the reset warnings, the account panel and the content editor.
///
/// # Errors
/// [`BootError`] for a setting that does not parse or a login state that cannot be made.
pub(super) fn start_login(parts: LoginParts<'_>) -> Result<WatchedTask, BootError> {
    let LoginParts {
        cfg,
        pool,
        world,
        login,
        login_config,
        characters,
        cash_shop,
        content,
        shop_key,
        clock,
        announced,
        outage,
        login_rng,
        panel_rng,
        editor_rng,
        gm_notices,
        gm_audit,
        panel,
        editor,
        seal,
        totp,
        content_desk,
        kick_review,
        stop_rx,
    } = parts;
    // K308 (6): the support tickets, written by the players beside the shop and answered by the GMs in the
    // content editor; both are web requests, so they reach the database directly (K171).
    let support_tickets: Arc<dyn ro_login::support::TicketStore> =
        Arc::new(ro_db::support_ticket::PgSupportTickets::new(pool.clone()));
    // Phase 4 Task 28: the web shop on the login listener, for its host, once its folder is set.
    let login = if cfg.web_shop_dir.as_os_str().is_empty() {
        tracing::warn!(
            target: subsystem::BOOT,
            "the web shop is off: web_shop_dir names no folder (docs/phase-4/web-shop.md section 3)"
        );
        login
    } else {
        let shop_bridge = crate::web_shop::ShopBridge::new(
            Arc::new(world.clone()),
            Arc::clone(&characters),
            Arc::clone(cash_shop),
            content.snapshot(),
            shop_key,
            Arc::clone(&clock),
        )
        // P9-527: a GM's edit of a product reaches the shop with the reload.
        .following(content.clone());
        let shop = ro_login::webshop::ShopState::new(
            cfg.web_shop_host.clone(),
            Arc::new(shop_bridge),
            content.snapshot(),
            ro_login::webshop::ShopAssets::load(cfg.web_shop_dir.clone()),
            csprng()?,
            Arc::clone(&clock),
        );
        let place = cfg
            .support_ticket_place()
            .map_err(|e| BootError::Config(format!("{e:#}")))?;
        let shop = shop
            .with_limits(&login_config.limits)
            .with_tickets(place, Arc::clone(&support_tickets))
            .following(content.clone());
        login.with_shop(Arc::new(shop))
    };
    let state = LoginState::new(
        login_config,
        LoginDeps {
            accounts: Arc::new(PgAccountRepo::new(pool.clone())),
            characters,
            settings: Arc::new(PgServerSettings::new(pool.clone())),
            gateway: Arc::new(
                LoginGateway::new(world.clone(), announced)
                    .closed_by(outage.clone())
                    .with_history(PgAccountEvents::new(pool.clone()), Arc::clone(&clock)),
            ),
            passwords: PasswordHasher::new(password_permits()),
            content,
            clock: Arc::clone(&clock),
            rng: login_rng,
        },
    )
    .map_err(login_error)?
    // K414 (4): the login asks the 2FA code of the accounts that have it on, judged by the game's desk.
    .with_two_factor(Arc::new(crate::account_panel::LoginTwoFactorBridge::new(
        pool,
        seal.0.clone(),
    )));
    // Phase 8 Task 12. The warnings run without the panel too: a reset may have been asked for before
    // the panel was switched off.
    let warnings = ResetWarnings::new(
        world.clone(),
        PgAccountPanel::new(pool.clone()),
        gm_notices.clone(),
        Arc::clone(&clock),
    );
    let (reset_asked, asked) = tokio::sync::mpsc::channel(ASKED_QUEUE);
    tokio::spawn(tell_of_resets(warnings, asked, stopped(stop_rx.clone())));
    if let Some((listener, origin)) = panel {
        let (registration, mail) =
            crate::account_panel::registration_and_mail(cfg, Arc::clone(&clock))?;
        let bridge = PanelBridge::new(pool, world.clone(), seal, reset_asked, clock);
        let panel = PanelState::new(PanelDeps {
            login: state.clone(),
            gateway: Arc::new(bridge),
            passwords: PasswordHasher::new(PANEL_PERMITS),
            rng: panel_rng,
            origin,
            registration,
            mail,
            totp,
        });
        // Not a task the game needs: without it the players play on.
        tokio::spawn(listener.serve(Arc::new(panel), stopped(stop_rx.clone())));
    }
    if let Some((listener, origin)) = editor {
        let editor = EditorState::new(EditorDeps {
            login: state.clone(),
            gateway: Arc::new(EditorBridge::new(content_desk, Some(gm_audit.clone()))),
            passwords: PasswordHasher::new(PANEL_PERMITS),
            rng: editor_rng,
            origin,
        })
        .with_tickets(support_tickets)
        .with_kicks(Arc::new(PgAccountEvents::new(pool.clone())), kick_review)
        // K414 (3): a full GM switches a player's 2FA off after a lost phone.
        .with_two_factor(Arc::new(crate::account_panel::GmTwoFactorBridge::new(
            pool,
            world.clone(),
        )));
        // As the panel: the players play on without it.
        tokio::spawn(listener.serve_editor(Arc::new(editor), stopped(stop_rx.clone())));
    }
    Ok(WatchedTask::new(
        GameTask::Login,
        tokio::spawn(login.serve(state, stopped(stop_rx))),
    ))
}
