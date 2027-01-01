//! The account web panel's server side (Phase 8 Task 12): [`PanelBridge`] implements
//! `ro_login::panel::PanelGateway` over the database, World and the game's protection-password desk, and
//! [`tell_of_resets`] warns the owner in the game while a reset of that password runs (K233 (3)).
//!
//! **The old protection password** is judged by the game's own desk (`ro_game::item::service::desk`),
//! whether a character plays or not: one count of wrong ones for both (K198 (1)). The desk learns the new
//! one as soon as the database holds it.
//!
//! **One password at a time.** The writes of a protection password and the word to the desk run one after
//! the other ([`PanelBridge`]'s `seal_writes`): two changes at once from two sessions, or a change beside the
//! end of a reset, reach the desk in the order the database took them, so the desk never keeps a hash the
//! database has replaced. A change whose old password another session replaced after it was read is not
//! written: its page tells it so ([`PanelFailure::SealChangedMeanwhile`]) and its session stays (K374
//! (3)).
//!
//! **The two-factor authentication** (K412 (2), [`two_factor`]): set up and switched on in the panel, its
//! code judged by the same desk when it is switched off.

mod two_factor;

pub use two_factor::{GmTwoFactorBridge, LoginTwoFactorBridge};

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_db::account_email::{EmailAdding, RegisterError};
use ro_db::character_export::{
    ExportCode, ExportError, ExportRefusal, OpenExport, OwnCharacter, PgCharacterExport,
};
use ro_db::{
    AccountEventKind, AccountEventRow, AccountEventSource, CashShopError, DbError, GiftRefusal,
    NewAccountEvent, PanelAccount, PanelError, PasswordHash, PgAccountEvents, PgAccountPanel,
    PgCashShop, PgPool, ReasonCode, SealReset, TwoFactor,
};
use ro_game::gm::{GmAction, GmNotice, GmNoticeScope, GmOrder, GmReply};
use ro_game::instance::InstanceInput;
use ro_game::item::service::{
    SealChanged, SealChanges, SealCheck, SealDesk, SealPassword, SealPurpose, SealVerdict,
};
use ro_game::world::{Presence, WorldHandle};
use ro_login::panel::{
    FileMail, LogOnlyMail, MailSender, OrderPage, PanelFailure, PanelFuture, PanelGateway,
    PanelOrigin, Registration, SmtpMail,
};
use ro_login::{LoginError, LoginLimits, PanelConfig, PanelListener};
use ro_protocol::enums::{CashShopCurrency, EconomyCounterpartKind, ServerEconomyReason};
use ro_util::{AccountId, CharacterId, Clock};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinSet;

use crate::boot::BootError;
use crate::config::{Config, PanelMail};
use crate::logging::subsystem;
use crate::network::Network;

/// Lines of the history the panel shows (its page says so).
const HISTORY_LINES: i64 = 100;

/// The warning in the game's chat (our own text, `guessed`). It names no address of the panel: a line
/// with a link is what a thief would send.
const RESET_WARNING: &str = "WARNING: somebody asked to reset the item protection password of your \
    account. If it was not you, log in to the account web page now, stop the reset there and change \
    your account password.";

/// How often the warning is tried after an entry, and how long apart: the client needs a while until its
/// world and its chat are there (guessed). A client that is not in the world after that left again.
const WARNING_TRIES: u32 = 20;
const WARNING_PAUSE: Duration = Duration::from_secs(6);
/// Accounts that wait for [`tell_of_resets`] after a request (guessed).
pub const ASKED_QUEUE: usize = 64;

/// What the panel's listener runs with; `None` when the game server has no enabled `account_panel` row.
/// Binds nothing: the closed state asks it too, while a deployment can still go back
/// ([`crate::maintenance`]).
///
/// # Errors
/// [`BootError::Config`]: the row and the section `[panel]` do not fit each other.
pub(crate) fn listener_config(
    cfg: &Config,
    network: &Network,
    limits: &LoginLimits,
) -> Result<Option<(PanelConfig, PanelOrigin)>, BootError> {
    let Some((addr, is_tls)) = network.panel else {
        return Ok(None);
    };
    let Some(section) = &cfg.panel else {
        return Err(BootError::Config(
            "an account_panel listener is enabled, but the configuration has no [panel] section"
                .to_owned(),
        ));
    };
    if is_tls != section.tls.is_some() {
        return Err(BootError::Config(format!(
            "the account_panel listener has tls = {is_tls}, but [panel.tls] is {}",
            if section.tls.is_some() {
                "set"
            } else {
                "missing"
            }
        )));
    }
    let origin = section
        .origin()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let config = PanelConfig {
        bind: addr,
        tls: section.tls.clone(),
        limits: limits.for_panel(section.connections.get()),
        trusted_proxy: section.trusted_proxy.clone(),
    };
    Ok(Some((config, origin)))
}

/// Binds the panel's listener; `None` when it is off ([`listener_config`]).
///
/// # Errors
/// [`BootError`]: as [`listener_config`], the certificate cannot be read, or the address is taken.
pub(crate) async fn bind(
    cfg: &Config,
    network: &Network,
    limits: &LoginLimits,
) -> Result<Option<(PanelListener, PanelOrigin)>, BootError> {
    let Some((config, origin)) = listener_config(cfg, network, limits)? else {
        tracing::info!(
            target: subsystem::BOOT,
            "the account panel is off: no enabled account_panel listener (docs/phase-8/web-panel.md)"
        );
        return Ok(None);
    };
    let listener = PanelListener::bind(&config)
        .await
        .map_err(|error| match error {
            LoginError::Bind { addr, source } => BootError::Listen {
                service: "account panel".to_owned(),
                addr,
                source,
            },
            other => BootError::Login(other),
        })?;
    Ok(Some((listener, origin)))
}

/// Whether the panel's registration page is open (K300 (4)) and what sends its mails (K308 (7), K309 (3)),
/// by the section `[panel]`; [`Config::validate`] refused the senders that may not run here.
///
/// # Errors
/// [`BootError::Config`]: the SMTP sender cannot be made of the environment's values.
pub(crate) fn registration_and_mail(
    cfg: &Config,
    clock: Arc<dyn Clock>,
) -> Result<(bool, Arc<dyn MailSender>), BootError> {
    let Some(section) = &cfg.panel else {
        return Ok((false, Arc::new(LogOnlyMail)));
    };
    let mail: Arc<dyn MailSender> = match section.mail {
        PanelMail::Files => {
            tracing::warn!(
                target: subsystem::BOOT,
                dir = %section.mail_dir.display(),
                "the account panel writes its mails into a folder (development)"
            );
            Arc::new(FileMail::new(section.mail_dir.clone(), clock))
        }
        PanelMail::Smtp | PanelMail::SmtpStartTls => {
            let config = |error: String| BootError::Config(format!("panel.mail: {error}"));
            let tls = section
                .mail
                .smtp_tls()
                .ok_or_else(|| config("no SMTP protection".to_owned()))?;
            let settings = cfg.mail.smtp(tls).map_err(|e| config(format!("{e:#}")))?;
            let sender = SmtpMail::new(settings, clock).map_err(|e| config(e.to_string()))?;
            // Neither the server nor the sender address: both come from the environment's secrets.
            tracing::info!(target: subsystem::BOOT, ?tls, "the account panel sends its mails by SMTP");
            Arc::new(sender)
        }
        PanelMail::Log => {
            tracing::warn!(
                target: subsystem::BOOT,
                "the account panel sends no mails: [panel] mail = \"log\" (docs/phase-8/web-panel.md)"
            );
            Arc::new(LogOnlyMail)
        }
    };
    Ok((section.registration, mail))
}

/// Tells the players in the game of a running reset.
#[derive(Clone)]
pub struct ResetWarnings {
    world: WorldHandle,
    panel: PgAccountPanel,
    /// The clan-socket banner, beside the chat line.
    banners: mpsc::Sender<GmNotice>,
    clock: Arc<dyn Clock>,
}

/// The server's time.
fn now(clock: &dyn Clock) -> Timestamp {
    Timestamp::from_millisecond(clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
}

impl ResetWarnings {
    /// The warnings through `world` and `banners`.
    pub fn new(
        world: WorldHandle,
        panel: PgAccountPanel,
        banners: mpsc::Sender<GmNotice>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            world,
            panel,
            banners,
            clock,
        }
    }

    /// Warns `character` if a reset of its account runs, once its client is in the world.
    async fn warn(self, character: CharacterId) {
        for _ in 0..WARNING_TRIES {
            tokio::time::sleep(WARNING_PAUSE).await;
            // Asked again each time: the owner may have stopped it meanwhile.
            match self
                .panel
                .seal_reset_of_character(character, now(self.clock.as_ref()))
                .await
            {
                Ok(reset) if reset.is_running() => {}
                Ok(_) => return,
                Err(error) => {
                    tracing::warn!(target: subsystem::LOGIN, character_id = character.0, %error, "reset warning: the database did not answer");
                    continue;
                }
            }
            if self.line(character).await == GmReply::Done {
                let banner = GmNotice {
                    to: GmNoticeScope::Characters(vec![character]),
                    text: RESET_WARNING.to_owned(),
                    top: true,
                    shout: None,
                };
                // The chat line was written; a full queue costs only the banner.
                let _ = self.banners.try_send(banner);
                tracing::info!(target: subsystem::LOGIN, character_id = character.0, "player warned of a running reset of its protection password");
                return;
            }
        }
    }

    /// The warning in the chat of `character`; anything but [`GmReply::Done`]: not there yet.
    async fn line(&self, character: CharacterId) -> GmReply {
        let Ok(Some(instance)) = self.world.instance_of(character).await else {
            return GmReply::NotHere;
        };
        let (reply, answer) = oneshot::channel();
        let order = GmOrder {
            action: GmAction::Line {
                character,
                text: RESET_WARNING.to_owned(),
            },
            reply,
        };
        if instance
            .tx
            .send(InstanceInput::Gm(Box::new(order)))
            .await
            .is_err()
        {
            return GmReply::NotHere;
        }
        answer.await.unwrap_or(GmReply::NotHere)
    }

    /// Warns the player of `account`, if one is in the game.
    async fn warn_account(self, account: AccountId) {
        match self.world.players().await {
            Ok(players) => {
                if let Some(player) = players.iter().find(|p| p.account == account) {
                    self.warn(player.character).await;
                }
            }
            Err(error) => {
                tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "reset warning: world did not answer");
            }
        }
    }
}

/// Warns every player that enters the game (a login, a zone or channel change) while a reset of its
/// account's protection password runs, and the player of every account in `asked` (a reset was just
/// asked for), until `stop` resolves or World is gone. The warnings under way end with it, so none of
/// them holds World at a shutdown.
pub async fn tell_of_resets(
    warnings: ResetWarnings,
    mut asked: mpsc::Receiver<AccountId>,
    stop: impl Future<Output = ()>,
) {
    let mut updates = warnings.world.subscribe_presence();
    let mut under_way = JoinSet::new();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            Some(ended) = under_way.join_next() => {
                if let Err(error) = ended {
                    tracing::error!(target: subsystem::LOGIN, %error, "a reset warning did not end");
                }
            }
            Some(account) = asked.recv() => {
                under_way.spawn(warnings.clone().warn_account(account));
            }
            update = updates.recv() => match update {
                Ok(update) => {
                    if matches!(update.presence, Presence::Online { .. }) {
                        under_way.spawn(warnings.clone().warn(update.character));
                    }
                }
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    tracing::warn!(target: subsystem::LOGIN, lost, "presence updates lost; every player is checked for a running reset");
                    for player in warnings.world.players().await.unwrap_or_default() {
                        under_way.spawn(warnings.clone().warn(player.character));
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// The panel's server side.
pub struct PanelBridge {
    panel: PgAccountPanel,
    events: PgAccountEvents,
    shop: PgCashShop,
    transfers: PgCharacterExport,
    world: WorldHandle,
    desk: SealDesk,
    changes: SealChanges,
    /// Accounts a reset was just asked for ([`tell_of_resets`]).
    asked: mpsc::Sender<AccountId>,
    clock: Arc<dyn Clock>,
    /// Held from the write of a protection password until the desk took it: the desk hears the changes in
    /// the order of their commits. The old password is judged before, so a slow check holds nobody up.
    seal_writes: tokio::sync::Mutex<()>,
}

/// The two addresses of the game's protection-password desk.
pub type SealDeskEnds = (SealDesk, SealChanges);

impl PanelBridge {
    /// The bridge over the database `pool`, World, the game's desk and the warnings' queue `asked`.
    pub fn new(
        pool: &PgPool,
        world: WorldHandle,
        (desk, changes): SealDeskEnds,
        asked: mpsc::Sender<AccountId>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            panel: PgAccountPanel::new(pool.clone()),
            events: PgAccountEvents::new(pool.clone()),
            shop: PgCashShop::new(pool.clone()),
            transfers: PgCharacterExport::new(pool.clone()),
            world,
            desk,
            changes,
            asked,
            clock,
            seal_writes: tokio::sync::Mutex::new(()),
        }
    }

    fn now(&self) -> Timestamp {
        now(self.clock.as_ref())
    }

    /// # Errors
    /// [`ExportRefusal::InTheGame`] while World knows `character` as a player.
    async fn not_in_game(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> Result<(), PanelFailure> {
        let playing = self
            .world
            .playing_character(character)
            .await
            .map_err(|error| unavailable(account, "a character in the game", &error))?;
        match playing {
            Some(_) => Err(PanelFailure::Transfer(ExportRefusal::InTheGame)),
            None => Ok(()),
        }
    }

    /// The desk's word on the old protection password.
    async fn judge(
        &self,
        account: AccountId,
        typed: &str,
        stored: PasswordHash,
    ) -> Result<(), PanelFailure> {
        // The page checked the digits: anything else cannot be the password.
        let password = SealPassword::from_text(typed)
            .ok_or(PanelFailure::WrongSealPassword(Duration::ZERO))?;
        let (reply, answer) = oneshot::channel();
        let check = SealCheck {
            account,
            password,
            stored: Some(stored),
            // Never the 2FA code: the change of the seal password asks the old seal password.
            purpose: SealPurpose::SealPassword,
            reply,
        };
        self.desk.try_send(check).map_err(|error| {
            tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "protection password check of the panel not queued");
            PanelFailure::Unavailable
        })?;
        match answer.await {
            Ok(SealVerdict::Correct) => Ok(()),
            Ok(SealVerdict::Wrong(wait)) => Err(PanelFailure::WrongSealPassword(wait)),
            Ok(SealVerdict::Wait(left)) => Err(PanelFailure::SealWait(left)),
            Ok(
                SealVerdict::New(_)
                | SealVerdict::Unavailable
                | SealVerdict::CodeCorrect
                | SealVerdict::WrongCode(_)
                | SealVerdict::NoPassword,
            )
            | Err(_) => Err(PanelFailure::Unavailable),
        }
    }

    /// Tells the desk which protection password the database holds now, after a change that came to
    /// `written`; after an unconfirmed one the database is asked.
    async fn tell_desk(
        &self,
        account: AccountId,
        new: PasswordHash,
        written: &Result<(), PanelError>,
    ) {
        let stored = match written {
            Ok(()) => new,
            Err(PanelError::Db(DbError::CommitUnknown(_))) => {
                match self.panel.seal_password(account).await {
                    Ok(Some(stored)) => stored,
                    Ok(None) => return,
                    Err(error) => {
                        tracing::error!(target: subsystem::LOGIN, account_id = account.0, %error, "the protection password after an unconfirmed change is not known; the game may take the old one until the next entry");
                        return;
                    }
                }
            }
            Err(_) => return,
        };
        let (taken, done) = oneshot::channel();
        let changed = SealChanged {
            account,
            stored,
            taken,
        };
        if self.changes.send(changed).await.is_err() || done.await.is_err() {
            tracing::error!(target: subsystem::LOGIN, account_id = account.0, "the protection password desk is gone; the game may take the old password until the next entry");
        }
    }

    async fn change_seal(
        &self,
        account: AccountId,
        old: &str,
        new: PasswordHash,
    ) -> Result<(), PanelFailure> {
        let stored = self
            .panel
            .seal_password(account)
            .await
            .map_err(|error| unavailable(account, "the protection password", &error))?
            .ok_or(PanelFailure::NoSealPassword)?;
        self.judge(account, old, stored.clone()).await?;
        let _in_order = self.seal_writes.lock().await;
        let written = self
            .panel
            .change_seal_password(account, &stored, &new, self.now())
            .await;
        self.tell_desk(account, new, &written).await;
        finished(account, "the protection password", written)
    }
}

/// The answer to an error that is no refusal: the page says that the panel is unavailable, the operator
/// reads `error` and what was asked.
fn unavailable(
    account: AccountId,
    asked: &'static str,
    error: &dyn std::fmt::Display,
) -> PanelFailure {
    tracing::warn!(target: subsystem::LOGIN, account_id = account.0, asked, %error, "account panel request failed");
    PanelFailure::Unavailable
}

/// What the page is told of a change that came to `written`.
fn finished(
    account: AccountId,
    asked: &'static str,
    written: Result<(), PanelError>,
) -> Result<(), PanelFailure> {
    written.map_err(|error| failure(account, asked, error))
}

/// What the page is told of a change that failed with `error`.
fn failure(account: AccountId, asked: &'static str, error: PanelError) -> PanelFailure {
    match error {
        PanelError::Stale => PanelFailure::AccountGone,
        // K374 (3): told, and the session stays.
        PanelError::SealChangedMeanwhile => PanelFailure::SealChangedMeanwhile,
        PanelError::NoSealPassword => PanelFailure::NoSealPassword,
        PanelError::Reset(_) => PanelFailure::Reset,
        PanelError::TwoFactorChanged => PanelFailure::TwoFactorChanged,
        PanelError::Db(DbError::CommitUnknown(error)) => {
            tracing::error!(target: subsystem::LOGIN, account_id = account.0, asked, %error, "account panel change not confirmed, it may have been carried out");
            PanelFailure::OutcomeUnknown
        }
        PanelError::Db(error) => unavailable(account, asked, &error),
    }
}

impl PanelGateway for PanelBridge {
    fn account(&self, account: AccountId) -> PanelFuture<'_, PanelAccount> {
        Box::pin(async move {
            self.panel
                .account(account)
                .await
                .map_err(|error| unavailable(account, "the account", &error))?
                .filter(|found| found.is_active)
                .ok_or(PanelFailure::AccountGone)
        })
    }

    fn reset(&self, account: AccountId) -> PanelFuture<'_, SealReset> {
        Box::pin(async move {
            self.panel
                .seal_reset(account, self.now())
                .await
                .map_err(|error| unavailable(account, "the reset", &error))
        })
    }

    fn orders(&self, account: AccountId, page: u16) -> PanelFuture<'_, OrderPage> {
        Box::pin(async move {
            self.panel
                .orders(account, page)
                .await
                .map_err(|error| unavailable(account, "the orders", &error))
        })
    }

    fn gifts(&self, account: AccountId) -> PanelFuture<'_, OrderPage> {
        Box::pin(async move {
            self.panel
                .waiting_gifts(account)
                .await
                .map_err(|error| unavailable(account, "the gifts", &error))
        })
    }

    fn history(&self, account: AccountId) -> PanelFuture<'_, Vec<AccountEventRow>> {
        Box::pin(async move {
            self.events
                .for_owner(account, HISTORY_LINES)
                .await
                .map_err(|error| unavailable(account, "the history", &error))
        })
    }

    fn logged_in(&self, account: AccountId, from: std::net::IpAddr) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let event = NewAccountEvent {
                account,
                kind: AccountEventKind::PanelLogin,
                source: AccountEventSource::Panel,
                at: self.now(),
            };
            self.events
                .record_login(&event, from)
                .await
                .map_err(|error| unavailable(account, "the login's history line", &error))
        })
    }

    fn register(
        &self,
        login_name: String,
        password: PasswordHash,
        email: String,
    ) -> PanelFuture<'_, Registration> {
        Box::pin(async move {
            match self.panel.register(&login_name, &password, &email).await {
                Ok(id) => Ok(Registration::Created(id)),
                Err(RegisterError::NameTaken) => Ok(Registration::NameTaken),
                Err(RegisterError::EmailTaken) => Ok(Registration::EmailTaken),
                // The panel checked the name by the table's own rule.
                Err(error) => {
                    tracing::error!(target: subsystem::LOGIN, %error, "account panel registration failed");
                    Err(PanelFailure::Unavailable)
                }
            }
        })
    }

    fn email_in_use(&self, email: String) -> PanelFuture<'_, bool> {
        Box::pin(async move {
            // No account is named: the address is personal data and the lookup is of every account.
            self.panel.email_in_use(&email).await.map_err(|error| {
                tracing::warn!(target: subsystem::LOGIN, %error, "account panel request failed: the e-mail address lookup");
                PanelFailure::Unavailable
            })
        })
    }

    fn add_email(&self, account: AccountId, email: String) -> PanelFuture<'_, EmailAdding> {
        Box::pin(async move {
            let added = self
                .panel
                .add_email(account, &email)
                .await
                .map_err(|error| failure(account, "the e-mail address", error))?;
            if added == EmailAdding::Added {
                tracing::info!(target: subsystem::LOGIN, account_id = account.0, "e-mail address added in the panel");
            }
            Ok(added)
        })
    }

    fn store_password(
        &self,
        account: AccountId,
        old: PasswordHash,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let written = self
                .panel
                .change_password(account, &old, &new, self.now())
                .await;
            finished(account, "the account password", written)
        })
    }

    fn end_game_sessions(&self, account: AccountId) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            self.world
                .end_account(account)
                .await
                .map_err(|error| unavailable(account, "the end of the sessions", &error))
        })
    }

    fn change_seal_password(
        &self,
        account: AccountId,
        old: String,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()> {
        Box::pin(async move { self.change_seal(account, &old, new).await })
    }

    fn request_reset(&self, account: AccountId) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let written = self.panel.request_seal_reset(account, self.now()).await;
            finished(account, "the request of a reset", written)?;
            tracing::info!(target: subsystem::LOGIN, account_id = account.0, "reset of the protection password requested");
            // The owner may be playing right now. A full queue: it is told at its next entry.
            let _ = self.asked.try_send(account);
            Ok(())
        })
    }

    fn stop_reset(&self, account: AccountId) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let written = self.panel.stop_seal_reset(account, self.now()).await;
            finished(account, "the stop of a reset", written)
        })
    }

    fn finish_reset(&self, account: AccountId, new: PasswordHash) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let in_order = self.seal_writes.lock().await;
            let written = self
                .panel
                .finish_seal_reset(account, &new, self.now())
                .await;
            self.tell_desk(account, new, &written).await;
            drop(in_order);
            finished(account, "the end of a reset", written)?;
            tracing::info!(target: subsystem::LOGIN, account_id = account.0, "protection password set after a reset");
            Ok(())
        })
    }

    fn refuse_gift(&self, account: AccountId, order: i64) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let refusal = gift_refusal(account, order, AccountEventSource::Panel, self.now())
                .ok_or_else(|| unavailable(account, "a refusal", &"no reason code"))?;
            self.shop
                .refuse_gift(&refusal)
                .await
                .map_err(|error| match error {
                    CashShopError::NotWaiting => PanelFailure::GiftGone,
                    // The panel ends the session of a closed or banned account (P9-586).
                    CashShopError::AccountClosed => PanelFailure::AccountGone,
                    CashShopError::Db(DbError::CommitUnknown(error)) => {
                        tracing::error!(target: subsystem::LOGIN, account_id = account.0, order, %error, "refusal of a gift not confirmed, it may have been carried out");
                        PanelFailure::OutcomeUnknown
                    }
                    error => unavailable(account, "the refusal of a gift", &error),
                })?;
            tracing::info!(target: subsystem::LOGIN, account_id = account.0, order, "gift refused");
            Ok(())
        })
    }

    fn transfers(
        &self,
        account: AccountId,
    ) -> PanelFuture<'_, (Vec<OwnCharacter>, Vec<OpenExport>)> {
        Box::pin(async move {
            self.transfers
                .of_account(account, self.now())
                .await
                .map_err(|error| unavailable(account, "the transfers", &error))
        })
    }

    fn give_character(
        &self,
        account: AccountId,
        character: CharacterId,
        code: ExportCode,
    ) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            self.not_in_game(account, character).await?;
            let given = self
                .transfers
                .give(account, character, &code, self.now())
                .await;
            // Whoever entered between the look and the commit is out again and cannot come back; after an
            // unconfirmed commit too.
            if matches!(
                given,
                Ok(_) | Err(ExportError::Db(DbError::CommitUnknown(_)))
            ) {
                self.world
                    .end_account(account)
                    .await
                    .map_err(|error| unavailable(account, "the end of the sessions", &error))?;
            }
            transferred(account, "the gift of a character", given).map(|_| ())
        })
    }

    fn take_back_character(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let taken = self
                .transfers
                .take_back(account, character, self.now())
                .await;
            transferred(account, "the return of a character", taken)
        })
    }

    fn two_factor(&self, account: AccountId) -> PanelFuture<'_, TwoFactor> {
        Box::pin(self.two_factor_of(account))
    }

    fn start_two_factor(&self, account: AccountId, sealed: Vec<u8>) -> PanelFuture<'_, ()> {
        Box::pin(async move { self.start_two_factor_of(account, &sealed).await })
    }

    fn enable_two_factor(&self, account: AccountId, verified: Vec<u8>) -> PanelFuture<'_, ()> {
        Box::pin(async move { self.enable_two_factor_of(account, &verified).await })
    }

    fn disable_two_factor(&self, account: AccountId, code: String) -> PanelFuture<'_, ()> {
        Box::pin(async move { self.disable_two_factor_of(account, &code).await })
    }

    fn take_character(&self, account: AccountId, code: ExportCode) -> PanelFuture<'_, ()> {
        Box::pin(async move {
            let character = self
                .transfers
                .under(&code, self.now())
                .await
                .map_err(|error| unavailable(account, "a transfer code", &error))?
                .ok_or(PanelFailure::Transfer(ExportRefusal::NoSuchCode))?;
            // World knows a player until its last save is written.
            self.not_in_game(account, character).await?;
            let reason = ReasonCode::new(u16::from(ServerEconomyReason::CharacterService))
                .ok_or_else(|| unavailable(account, "a transfer", &"no reason code"))?;
            let taken = self
                .transfers
                .take(account, &code, self.now(), reason)
                .await;
            transferred(account, "the transfer of a character", taken).map(|_name| ())
        })
    }
}

/// What the page is told of a transfer that came to `result`.
fn transferred<T>(
    account: AccountId,
    asked: &'static str,
    result: Result<T, ExportError>,
) -> Result<T, PanelFailure> {
    result.map_err(|error| match error {
        ExportError::Refused(refusal) => PanelFailure::Transfer(refusal),
        ExportError::Db(DbError::CommitUnknown(error)) => {
            tracing::error!(target: subsystem::LOGIN, account_id = account.0, asked, %error, "a transfer is not confirmed, it may have been carried out");
            PanelFailure::OutcomeUnknown
        }
        ExportError::Db(error) => unavailable(account, asked, &error),
    })
}

/// The refusal of the gift `order` by `account`; `None` only if the reason had no code.
pub fn gift_refusal(
    account: AccountId,
    order: i64,
    source: AccountEventSource,
    at: Timestamp,
) -> Option<GiftRefusal> {
    Some(GiftRefusal {
        account,
        order,
        currency: i16::from(u8::from(CashShopCurrency::RiseCash)),
        reason: ReasonCode::new(u16::from(ServerEconomyReason::CashShopGift))?,
        counterpart_kind: u8::from(EconomyCounterpartKind::CashShopOrder),
        source,
        at,
    })
}
