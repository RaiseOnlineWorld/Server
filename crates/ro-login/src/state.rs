//! [`LoginState`]: what every handler of the login API shares. The repositories and the World
//! gateway are generic traits with `impl Future` methods; the state erases their types once, so the
//! router is not generic.
//!
//! Shared mutable state is limited to the RNG (token2/token3, new characters), the per-account
//! selection limiter, the login's limits ([`Throttle`]) and the times of its refusals' log lines
//! ([`RepeatedLines`]), each behind its own short lock that is never held across an `await`.

use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use rand::CryptoRng;
use ro_content::ContentHandle;
use ro_db::{
    AccountRepo, AccountRow, CharacterRepo, CharacterRow, CreateAccountError, CreateCharacterError,
    DbError, EquippedItemRow, NewCharacter, PasswordHash, PasswordHasher, ServerSettingsRepo,
};
use ro_protocol::facts;
use ro_util::credential::SessionKey;
use ro_util::source_limit::AllowedNetworks;
use ro_util::source_places::RepeatedLines;
use ro_util::{AccountId, CharacterId, Clock, ZoneId};

use crate::config::{
    ListedServer, LoginConfig, REFUSED_LOG_INTERVAL, SELECT_MIN_INTERVAL, SELECT_TRACKED_ACCOUNTS,
};
use crate::error::LoginError;
use crate::gateway::{GatewayError, WorldGateway, ZoneTicket};
use crate::jwt::{TOKEN_SECRET_BYTES, TokenKeys};
use crate::password_changes::PasswordChanges;
use crate::throttle::Throttle;

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub(crate) trait Accounts: Send + Sync {
    fn find_by_login<'a>(
        &'a self,
        login: &'a str,
    ) -> BoxFuture<'a, Result<Option<AccountRow>, DbError>>;
    fn create<'a>(
        &'a self,
        login: &'a str,
        hash: &'a PasswordHash,
    ) -> BoxFuture<'a, Result<AccountRow, CreateAccountError>>;
    fn touch_login(&self, id: AccountId, at: jiff::Timestamp)
    -> BoxFuture<'_, Result<(), DbError>>;
}

impl<T: AccountRepo> Accounts for T {
    fn find_by_login<'a>(
        &'a self,
        login: &'a str,
    ) -> BoxFuture<'a, Result<Option<AccountRow>, DbError>> {
        Box::pin(AccountRepo::find_by_login(self, login))
    }
    fn create<'a>(
        &'a self,
        login: &'a str,
        hash: &'a PasswordHash,
    ) -> BoxFuture<'a, Result<AccountRow, CreateAccountError>> {
        Box::pin(AccountRepo::create(self, login, hash))
    }
    fn touch_login(
        &self,
        id: AccountId,
        at: jiff::Timestamp,
    ) -> BoxFuture<'_, Result<(), DbError>> {
        Box::pin(AccountRepo::touch_login(self, id, at))
    }
}

pub(crate) trait Characters: Send + Sync {
    fn list(&self, account: AccountId) -> BoxFuture<'_, Result<Vec<CharacterRow>, DbError>>;
    fn equipped_items(
        &self,
        account: AccountId,
    ) -> BoxFuture<'_, Result<Vec<EquippedItemRow>, DbError>>;
    fn create<'a>(
        &'a self,
        new: &'a NewCharacter,
    ) -> BoxFuture<'a, Result<CharacterRow, CreateCharacterError>>;
    fn world_route<'a>(
        &'a self,
        id: CharacterId,
        fresh: &'a str,
    ) -> BoxFuture<'a, Result<String, DbError>>;
}

impl<T: CharacterRepo> Characters for T {
    fn list(&self, account: AccountId) -> BoxFuture<'_, Result<Vec<CharacterRow>, DbError>> {
        Box::pin(CharacterRepo::list(self, account))
    }
    fn equipped_items(
        &self,
        account: AccountId,
    ) -> BoxFuture<'_, Result<Vec<EquippedItemRow>, DbError>> {
        Box::pin(CharacterRepo::equipped_items(self, account))
    }
    fn create<'a>(
        &'a self,
        new: &'a NewCharacter,
    ) -> BoxFuture<'a, Result<CharacterRow, CreateCharacterError>> {
        Box::pin(CharacterRepo::create(self, new))
    }
    fn world_route<'a>(
        &'a self,
        id: CharacterId,
        fresh: &'a str,
    ) -> BoxFuture<'a, Result<String, DbError>> {
        Box::pin(CharacterRepo::world_route(self, id, fresh))
    }
}

pub(crate) trait Settings: Send + Sync {
    fn get_bool<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<bool>, DbError>>;
}

impl<T: ServerSettingsRepo + Send> Settings for T {
    fn get_bool<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<bool>, DbError>> {
        Box::pin(ServerSettingsRepo::get_bool(self, key))
    }
}

pub(crate) trait Gateway: Send + Sync {
    fn session<'a>(
        &'a self,
        session: &'a SessionKey,
    ) -> BoxFuture<'a, Result<AccountId, GatewayError>>;
    fn open_session_from<'a>(
        &'a self,
        account: &'a AccountRow,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<SessionKey, GatewayError>>;
    fn session_from<'a>(
        &'a self,
        session: &'a SessionKey,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<AccountId, GatewayError>>;
    fn hold_session_from<'a>(
        &'a self,
        account: &'a AccountRow,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<SessionKey, GatewayError>>;
    fn release_session<'a>(
        &'a self,
        session: &'a SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> BoxFuture<'a, Result<(), GatewayError>>;
    fn select<'a>(
        &'a self,
        account: AccountId,
        session: &'a SessionKey,
        character: CharacterId,
    ) -> BoxFuture<'a, Result<ZoneTicket, GatewayError>>;
    fn open_channels(&self) -> BoxFuture<'_, Result<Vec<(ZoneId, u16)>, GatewayError>>;
    fn logout<'a>(&'a self, session: &'a SessionKey) -> BoxFuture<'a, Result<(), GatewayError>>;
    fn logged_in(&self, account: AccountId, from: std::net::IpAddr) -> BoxFuture<'_, ()>;
}

impl<T: WorldGateway> Gateway for T {
    fn logged_in(&self, account: AccountId, from: std::net::IpAddr) -> BoxFuture<'_, ()> {
        Box::pin(WorldGateway::logged_in(self, account, from))
    }
    fn session<'a>(
        &'a self,
        session: &'a SessionKey,
    ) -> BoxFuture<'a, Result<AccountId, GatewayError>> {
        Box::pin(WorldGateway::session(self, session))
    }
    fn open_session_from<'a>(
        &'a self,
        account: &'a AccountRow,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<SessionKey, GatewayError>> {
        Box::pin(WorldGateway::open_session_from(self, account, from))
    }
    fn session_from<'a>(
        &'a self,
        session: &'a SessionKey,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<AccountId, GatewayError>> {
        Box::pin(WorldGateway::session_from(self, session, from))
    }
    fn hold_session_from<'a>(
        &'a self,
        account: &'a AccountRow,
        from: std::net::IpAddr,
    ) -> BoxFuture<'a, Result<SessionKey, GatewayError>> {
        Box::pin(WorldGateway::hold_session_from(self, account, from))
    }
    fn release_session<'a>(
        &'a self,
        session: &'a SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> BoxFuture<'a, Result<(), GatewayError>> {
        Box::pin(WorldGateway::release_session(self, session, from))
    }
    fn select<'a>(
        &'a self,
        account: AccountId,
        session: &'a SessionKey,
        character: CharacterId,
    ) -> BoxFuture<'a, Result<ZoneTicket, GatewayError>> {
        Box::pin(WorldGateway::select(self, account, session, character))
    }
    fn open_channels(&self) -> BoxFuture<'_, Result<Vec<(ZoneId, u16)>, GatewayError>> {
        Box::pin(WorldGateway::open_channels(self))
    }
    fn logout<'a>(&'a self, session: &'a SessionKey) -> BoxFuture<'a, Result<(), GatewayError>> {
        Box::pin(WorldGateway::logout(self, session))
    }
}

/// What the login API is built from (R-ARCH-8: clock and RNG are injected).
pub struct LoginDeps<A, C, S, G> {
    /// `game.account`.
    pub accounts: Arc<A>,
    /// `game.character`.
    pub characters: Arc<C>,
    /// `game.server_settings` (`auto_register`, K21).
    pub settings: Arc<S>,
    /// World.
    pub gateway: Arc<G>,
    /// Argon2id hashing, bounded (Task 12).
    pub passwords: PasswordHasher,
    /// Static content (zone names of the character list).
    pub content: ContentHandle,
    /// Token times and the account's `last_login_at`.
    pub clock: Arc<dyn Clock>,
    /// token2/token3, the token secret (K123) and world routes. A cryptographically secure
    /// generator: the tokens are secrets.
    pub rng: Box<dyn CryptoRng + Send>,
}

pub(crate) struct Inner {
    pub server_id: i32,
    pub servers: Vec<ListedServer>,
    pub session_ttl_s: u64,
    pub accounts: Arc<dyn Accounts>,
    pub characters: Arc<dyn Characters>,
    pub settings: Arc<dyn Settings>,
    pub gateway: Arc<dyn Gateway>,
    pub passwords: PasswordHasher,
    pub content: ContentHandle,
    pub clock: Arc<dyn Clock>,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    /// The signing keys of the three token kinds, derived from one secret drawn at start (K123).
    pub keys: TokenKeys,
    /// `game.game_server.lan_public_ip`: the `ip` claim of a token asked from inside the LAN.
    pub lan_public_ip: Option<IpAddr>,
    selects: Mutex<SelectLimiter>,
    /// The limits of `/login`.
    pub throttle: Arc<Throttle>,
    refusal_lines: RepeatedLines,
    /// The passwords the account web panel changed a moment ago.
    pub password_changes: PasswordChanges,
    /// From where a GM may log in.
    pub gm_networks: AllowedNetworks,
    /// What checks the `secret` of `/pre-login`.
    pub pre_login_salt: Option<crate::PreLoginSalt>,
    /// The 2FA of the login and the sessions that wait for their code (K414 (4)).
    pub two_factor: crate::two_factor::TwoFactorGate,
}

/// The shared state of the login API's handlers. Cheap to clone.
#[derive(Clone)]
pub struct LoginState(pub(crate) Arc<Inner>);

impl std::fmt::Debug for LoginState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginState")
            .field("server_id", &self.0.server_id)
            .finish_non_exhaustive()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock means a panic while it was held; the data (an RNG, a map of instants) is
    // still usable.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LoginState {
    /// The state of a login API configured by `cfg`. Draws the token secret from `deps.rng` and
    /// derives the per-kind keys from it (K123); only the keys are kept in the state (the secret is a
    /// local of this function; neither is wiped from memory).
    ///
    /// # Errors
    /// [`LoginError::TokenKeys`] when the keys cannot be derived (HKDF refuses no 32-byte key, so
    /// this does not happen in practice).
    pub fn new<A, C, S, G>(
        cfg: &LoginConfig,
        deps: LoginDeps<A, C, S, G>,
    ) -> Result<Self, LoginError>
    where
        A: AccountRepo + 'static,
        C: CharacterRepo + 'static,
        S: ServerSettingsRepo + Send + Sync + 'static,
        G: WorldGateway,
    {
        crate::gm_networks::register();
        crate::pre_login_secret::register();
        let mut rng = deps.rng;
        let mut secret = [0u8; TOKEN_SECRET_BYTES];
        rng.fill_bytes(&mut secret);
        let keys = TokenKeys::derive(&secret).map_err(LoginError::TokenKeys)?;
        Ok(Self(Arc::new(Inner {
            server_id: cfg.server_id,
            servers: cfg.servers.clone(),
            session_ttl_s: cfg.session_ttl_s,
            accounts: deps.accounts,
            characters: deps.characters,
            settings: deps.settings,
            gateway: deps.gateway,
            passwords: deps.passwords,
            content: deps.content,
            throttle: Arc::new(Throttle::new(&cfg.limits, deps.clock.now())),
            clock: deps.clock,
            rng: Mutex::new(rng),
            keys,
            lan_public_ip: cfg.lan_public_ip,
            selects: Mutex::new(SelectLimiter::default()),
            refusal_lines: RepeatedLines::new(REFUSED_LOG_INTERVAL),
            password_changes: PasswordChanges::default(),
            gm_networks: cfg.gm_networks.clone(),
            pre_login_salt: cfg.pre_login_salt.clone(),
            two_factor: crate::two_factor::TwoFactorGate::default(),
        })))
    }

    /// The login that asks the 2FA code of the accounts that have it on, judged by `desk` (K414 (4)). Without it
    /// no login asks a code. A second desk is ignored.
    #[must_use]
    pub fn with_two_factor(self, desk: Arc<dyn crate::two_factor::LoginTwoFactor>) -> Self {
        if !self.0.two_factor.set_desk(desk) {
            tracing::warn!("a second 2fa desk of the login was ignored");
        }
        self
    }

    /// The token signing keys of this process. For tests that issue or read tokens as the server
    /// does; never log or send them (R-SEC-1).
    pub fn token_keys(&self) -> &TokenKeys {
        &self.0.keys
    }

    pub(crate) fn inner(&self) -> &Inner {
        &self.0
    }

    /// Whether `account` may select a character now: at most one selection per
    /// [`SELECT_MIN_INTERVAL`]. Records the selection when it is admitted.
    pub(crate) fn admit_select(&self, account: AccountId) -> bool {
        let now = self.0.clock.now();
        locked(&self.0.selects).admit(account, now)
    }
}

/// The last selection of each account, bounded to [`SELECT_TRACKED_ACCOUNTS`] entries plus those
/// still inside their interval.
#[derive(Debug, Default)]
struct SelectLimiter {
    last: HashMap<AccountId, Instant>,
}

impl SelectLimiter {
    fn admit(&mut self, account: AccountId, now: Instant) -> bool {
        if let Some(last) = self.last.get(&account)
            && now.saturating_duration_since(*last) < SELECT_MIN_INTERVAL
        {
            return false;
        }
        if self.last.len() >= SELECT_TRACKED_ACCOUNTS {
            self.last
                .retain(|_, last| now.saturating_duration_since(*last) < SELECT_MIN_INTERVAL);
        }
        self.last.insert(account, now);
        true
    }
}

impl Inner {
    /// Whether a refusal for `reason` that a stranger can repeat gets its log line now: the number of
    /// the same refusals since the last line, `None` when this one is only counted
    /// ([`RepeatedLines`]).
    pub fn refusal_line(&self, reason: &'static str) -> Option<u64> {
        self.refusal_lines.due(reason, self.clock.now())
    }

    /// The current Unix time in seconds, from the injected clock.
    pub fn now_s(&self) -> i64 {
        self.clock.unix_millis().div_euclid(1000)
    }

    /// Two distinct random 32-hex strings (token2, token3; catalog `LoginResponse.token2`).
    pub fn token_pair(&self) -> (String, String) {
        let mut rng = locked(&self.rng);
        let first = random_hex(rng.as_mut());
        let mut second = random_hex(rng.as_mut());
        while second == first {
            second = random_hex(rng.as_mut());
        }
        (first, second)
    }

    /// A fresh world route (`world_route` claim, K123): `http.token.world_route_bytes` random bytes
    /// as lower-case hexadecimal. `None` if the fact is not a byte count.
    pub fn fresh_world_route(&self) -> Option<String> {
        let count = usize::try_from(facts::HTTP_TOKEN_WORLD_ROUTE_BYTES).ok()?;
        let mut rng = locked(&self.rng);
        Some(hex_of(rng.as_mut(), count))
    }

    /// Runs `f` with the injected CSPRNG (item serials and the start point of a new character,
    /// K58). The lock is held only for `f`, which must not block.
    pub fn with_rng<T>(&self, f: impl FnOnce(&mut Box<dyn CryptoRng + Send>) -> T) -> T {
        f(&mut locked(&self.rng))
    }
}

/// Random bytes of token2/token3: 16 bytes as 32 hexadecimal characters (catalog range).
const TOKEN_BYTES: usize = 16;

fn random_hex(rng: &mut dyn CryptoRng) -> String {
    hex_of(rng, TOKEN_BYTES)
}

/// `count` random bytes as lower-case hexadecimal.
fn hex_of(rng: &mut dyn CryptoRng, count: usize) -> String {
    use std::fmt::Write as _;
    let mut bytes = vec![0u8; count];
    rng.fill_bytes(&mut bytes);
    let mut text = String::with_capacity(count * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn tokens_are_32_hex() {
        let mut rng = StdRng::seed_from_u64(1);
        let a = random_hex(&mut rng);
        let b = random_hex(&mut rng);
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn one_selection_per_interval_and_account() {
        let mut limiter = SelectLimiter::default();
        let t0 = Instant::now();
        let (ali, kaan) = (AccountId(1), AccountId(2));
        assert!(limiter.admit(ali, t0));
        assert!(!limiter.admit(ali, t0 + SELECT_MIN_INTERVAL / 2));
        assert!(limiter.admit(kaan, t0 + SELECT_MIN_INTERVAL / 2));
        assert!(limiter.admit(ali, t0 + SELECT_MIN_INTERVAL));
    }

    #[test]
    fn the_limiter_forgets_old_entries_when_full() {
        let mut limiter = SelectLimiter::default();
        let t0 = Instant::now();
        for id in 0..SELECT_TRACKED_ACCOUNTS {
            assert!(limiter.admit(AccountId(i64::try_from(id).unwrap()), t0));
        }
        assert!(limiter.admit(AccountId(-1), t0 + SELECT_MIN_INTERVAL));
        assert_eq!(limiter.last.len(), 1);
    }
}
