//! Login sessions and the presence of accounts in the game (spec 8, single active session).
//!
//! An account has at most one login session (the newest `/login` replaces the older one) and at most
//! one character in the game. World owns these records; nothing else reads or writes them
//! (R-ARCH-3).
//!
//! Inspiration (HDKO, not evidence): `docs/server/AccountSession.md` §1–2 runs the duplicate check at
//! login and again at the zone and drops the old session before the new one is admitted; here the
//! newest login replaces the session record at once, and the zone admission waits for the old
//! player's final save (the handover barrier, `World::resolve_tcp_login`).

use super::AdmissionId;
use crate::instance::InstanceId;
use ro_db::AccountRow;
use ro_protocol::enums::AuthorityTypes;
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// What World keeps of an account for the length of a login session: what the zone login compares
/// (`MyUserId`, `MyAccountName`, K94 P6) and the authority the player carries (K94 P4). Taken from
/// the account row at `/login`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionAccount {
    /// The account id (`MyUserId` of the zone login).
    pub id: AccountId,
    /// The login name (`MyAccountName` of the zone login).
    pub login_name: String,
    /// `game.account.authority` (`AuthorityTypes`).
    pub authority: i32,
}

/// The identity a zone login states beside its credential. World compares it with the credential's
/// account before the credential is used up and before anything else happens (K94 P6, G-P8-15 (b)): a
/// login that names somebody else changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedIdentity {
    /// `MyUserId`.
    pub account: AccountId,
    /// `MyAccountName`; `None` in the logins that carry none (after a zone transfer, and over UDP).
    pub account_name: Option<String>,
}

impl ClaimedIdentity {
    /// Whether it names `account`. The account lookup ignores ASCII case (ro-db), so this does too.
    pub(super) fn names(&self, account: &SessionAccount) -> bool {
        self.account == account.id
            && self
                .account_name
                .as_ref()
                .is_none_or(|name| name.eq_ignore_ascii_case(&account.login_name))
    }
}

impl SessionAccount {
    /// A full or a limited GM (`AuthorityTypes`), whose session is bound to the address of its login
    /// (P9-288).
    pub(super) fn is_gm(&self) -> bool {
        self.authority == i32::from(u8::from(AuthorityTypes::AuthorityGameMaster))
            || self.authority == i32::from(u8::from(AuthorityTypes::AuthorityLimitedGameMaster))
    }
}

impl From<&AccountRow> for SessionAccount {
    fn from(row: &AccountRow) -> Self {
        Self {
            id: row.id,
            login_name: row.login_name.clone(),
            authority: row.authority,
        }
    }
}

/// A session held for its login's 2FA code ([`Sessions::hold`]).
#[derive(Debug)]
struct Held {
    account: SessionAccount,
    /// The login's address, as [`Sessions::open`] keeps it: canonical, and `None` for the server's own machine.
    home: Option<IpAddr>,
    /// When it was held; its lifetime counts from there, as a session's.
    since: Instant,
}

/// The live login sessions, one per account. A session ends at logout, at the next login of the
/// account, or `ttl` after its lifetime began: when it was opened, or later, the last moment its
/// account was in the game ([`Sessions::keep_alive`]; Phase 2 Task 27 review C-1 and R1-I-1). What
/// "in the game" means is World's to judge, from its own records (`World::keep_in_game_sessions`);
/// this store keeps no in-game state of its own.
///
/// A session also keeps the last channel change of each of its account's characters (Phase 2 Task
/// 28): when World issued it. The cooldown of [`super::channel_change`] spans the change itself (the
/// player leaves its instance and is admitted again on the new channel), so it lives with the
/// login session, not with an admission; it ends with the session. So does the account's last premium
/// switch (Phase 4 Task 14, `PremiumSwitchCooldownMs`), which its leave report brings.
#[derive(Debug)]
pub(super) struct Sessions {
    ttl: Duration,
    /// Each session's account and the moment its lifetime counts from.
    by_key: HashMap<SessionKey, (SessionAccount, Instant)>,
    /// The address each session was opened from, when the login API knew it and it is not the server's own
    /// machine. A GM's key is refused from any other address at every door (P9-288, [`Self::is_elsewhere`]); a
    /// player's only at the web shop (K407 (3), [`Self::is_away`]).
    homes: HashMap<SessionKey, IpAddr>,
    by_account: HashMap<AccountId, SessionKey>,
    /// The sessions whose login waits for its 2FA code (K414 (4), r2-gm-auth-1; [`Self::hold`]): no session yet.
    held: HashMap<SessionKey, Held>,
    /// The last channel change of each character of an account with a session (review M-2: per
    /// character, so a switch to another character of the account keeps the first one's).
    channel_changes: HashMap<(AccountId, CharacterId), Instant>,
    /// The last premium switch of each account with a session (the premiums are the account's).
    premium_switches: HashMap<AccountId, Instant>,
    /// The last job change of each character (Phase 4 Task 34). Kept past the session, so a new login
    /// does not end the wait (K208, review M-1); one time per character that changed its job since the
    /// server started.
    job_changes: HashMap<CharacterId, Instant>,
    /// The upgrade attempts of each character since its last solved upgrade captcha (K324,
    /// [`crate::upgrade::tally`]). Kept past the session like the job changes, so a new login does not
    /// clear an owed captcha; lost at a restart (K328). A character at 0 has no entry.
    upgrades: HashMap<CharacterId, u32>,
    /// The materials each character gathered since its last gathering captcha (official guide F 17072). Kept past
    /// the session like the upgrades, so neither a zone change nor a new login starts the count again (review
    /// r2-client-input-2); lost at a restart. A character at 0 has no entry.
    gathered: HashMap<CharacterId, u32>,
    /// The captcha each character owes: open when its last stay ended (G-P8-60). Kept past the session like the
    /// upgrades, so neither a channel change nor a new login forgets it; lost at a restart. A character that owes
    /// none has no entry.
    captchas: HashMap<CharacterId, ro_protocol::enums::ECaptchaType>,
}

impl Sessions {
    /// The account and the authority of every GM's session (full or limited), as it began (P9-620): the
    /// server compares them with the stored ones, so a change written straight into the database ends the
    /// session.
    pub(super) fn gm_accounts(&self) -> Vec<(AccountId, i32)> {
        self.by_key
            .values()
            .filter(|(account, _)| account.is_gm())
            .map(|(account, _)| (account.id, account.authority))
            .collect()
    }

    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            by_key: HashMap::new(),
            homes: HashMap::new(),
            by_account: HashMap::new(),
            held: HashMap::new(),
            channel_changes: HashMap::new(),
            premium_switches: HashMap::new(),
            job_changes: HashMap::new(),
            upgrades: HashMap::new(),
            gathered: HashMap::new(),
            captchas: HashMap::new(),
        }
    }

    /// Whether a session whose lifetime counts from `since` is alive at `now`.
    fn alive(&self, since: Instant, now: Instant) -> bool {
        now.saturating_duration_since(since) < self.ttl
    }

    /// The account was in the game at `at`: its session's lifetime counts from `at` unless it
    /// already counts from a later moment.
    pub fn keep_alive(&mut self, account: AccountId, at: Instant) {
        if let Some(key) = self.by_account.get(&account)
            && let Some((_, since)) = self.by_key.get_mut(key)
        {
            *since = (*since).max(at);
        }
    }

    /// Opens a session for the account at `now`, logged in from `from` when the login API knows it;
    /// returns the key of the session it replaces, if any. The session is bound to `from`: a GM's at every
    /// door ([`Self::is_elsewhere`]), a player's at the web shop ([`Self::is_away`], K407 (3)).
    pub fn open(
        &mut self,
        account: SessionAccount,
        key: SessionKey,
        from: Option<IpAddr>,
        now: Instant,
    ) -> Option<SessionKey> {
        let old = self.by_account.insert(account.id, key.clone());
        if let Some(old) = &old {
            self.by_key.remove(old);
            self.homes.remove(old);
        }
        if let Some(from) = from.map(|from| from.to_canonical())
            && !from.is_loopback()
        {
            self.homes.insert(key.clone(), from);
        }
        self.channel_changes.retain(|(a, _), _| *a != account.id);
        self.premium_switches.remove(&account.id);
        self.by_key.insert(key, (account, now));
        old
    }

    /// Holds the session `key` of `account`, whose login from `from` waits for its 2FA code (K414 (4),
    /// r2-gm-auth-1). The key is taken ([`Self::contains`]) but it is no session yet: it names no account at any
    /// door ([`Self::account`], [`Self::holder`]), it replaces no session of the account and no stay keeps it alive.
    /// [`Self::release`] opens it once the code was taken. It ends as a session does: at [`Self::close`], after
    /// its lifetime ([`Self::purge`]) and with its account's sessions ([`Self::drop_held_of`]).
    pub fn hold(
        &mut self,
        account: SessionAccount,
        key: SessionKey,
        from: Option<IpAddr>,
        now: Instant,
    ) {
        let home = from
            .map(|from| from.to_canonical())
            .filter(|from| !from.is_loopback());
        self.held.insert(
            key,
            Held {
                account,
                home,
                since: now,
            },
        );
    }

    /// Opens the held session `key` at `now`, asked from `from` ([`Self::open`] with its login's address): its
    /// account and the key of the session it replaces, if any. `None` when no held session has that key, when its
    /// lifetime is over, or when it is a GM's and `from` is not its login's address (P9-288, as
    /// [`Self::is_elsewhere`]); such a held session ends.
    pub fn release(
        &mut self,
        key: &SessionKey,
        from: Option<IpAddr>,
        now: Instant,
    ) -> Option<(AccountId, Option<SessionKey>)> {
        let held = self.held.remove(key)?;
        let is_elsewhere = held.account.is_gm()
            && from.is_some_and(|from| {
                let from = from.to_canonical();
                !from.is_loopback() && held.home.is_some_and(|home| home != from)
            });
        if is_elsewhere || !self.alive(held.since, now) {
            return None;
        }
        let account = held.account.id;
        Some((
            account,
            self.open(held.account, key.clone(), held.home, now),
        ))
    }

    /// Ends every held session of `account` (its sessions end: a ban, a password change); how many there were.
    pub fn drop_held_of(&mut self, account: AccountId) -> usize {
        let before = self.held.len();
        self.held.retain(|_, held| held.account.id != account);
        before.saturating_sub(self.held.len())
    }

    /// Ends every session whose lifetime is over; returns their keys. A held session whose lifetime is over
    /// ends too, unnamed: nothing was issued for it.
    pub fn purge(&mut self, now: Instant) -> Vec<SessionKey> {
        let ttl = self.ttl;
        self.held
            .retain(|_, held| now.saturating_duration_since(held.since) < ttl);
        let expired: Vec<SessionKey> = self
            .by_key
            .iter()
            .filter(|(_, (_, since))| !self.alive(*since, now))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &expired {
            self.close(key);
        }
        expired
    }

    /// Whether `key` is a GM's session and `from` is not the address of its login (P9-288): somebody else
    /// has the key. An IPv4 address written as IPv6 (`::ffff:a.b.c.d`) is the same address. The server's own
    /// machine is never elsewhere: a client on it may reach the login API over loopback and the zone over
    /// the LAN address, or the other way round (development), and whoever sends from there is in already.
    pub fn is_elsewhere(&self, key: &SessionKey, from: IpAddr) -> bool {
        let is_gm = self
            .by_key
            .get(key)
            .is_some_and(|(account, _)| account.is_gm());
        is_gm && self.is_away(key, from)
    }

    /// Whether `from` is not the address the session `key` was opened from, whoever holds it (K407 (3): a
    /// player's web shop session answers only at its login's address). The same rules as
    /// [`Self::is_elsewhere`]: an IPv4 address written as IPv6 is the same, the server's own machine is never
    /// away, and a session opened without a known address is never away.
    pub fn is_away(&self, key: &SessionKey, from: IpAddr) -> bool {
        let from = from.to_canonical();
        !from.is_loopback() && self.homes.get(key).is_some_and(|home| *home != from)
    }

    /// The account of the session `key`, live or not yet purged (K309 (6): the session a refused attempt
    /// from elsewhere ends).
    pub fn holder(&self, key: &SessionKey) -> Option<AccountId> {
        self.by_key.get(key).map(|(account, _)| account.id)
    }

    /// Whether the key is a session key in use (live, held or not yet purged), so a fresh key never
    /// repeats it.
    pub fn contains(&self, key: &SessionKey) -> bool {
        self.by_key.contains_key(key) || self.held.contains_key(key)
    }

    /// The account of a live session.
    pub fn account(&self, key: &SessionKey, now: Instant) -> Option<&SessionAccount> {
        self.by_key
            .get(key)
            .filter(|(_, since)| self.alive(*since, now))
            .map(|(account, _)| account)
    }

    /// The live session of an account, with its key (a zone transfer binds its TeleportHash to it,
    /// Phase 2 Task 27).
    pub fn of_account(&self, account: AccountId, now: Instant) -> Option<&SessionAccount> {
        let key = self.by_account.get(&account)?;
        self.account(key, now)
    }

    /// The key of the account's session, live or not yet purged.
    pub fn key_of(&self, account: AccountId) -> Option<&SessionKey> {
        self.by_account.get(&account)
    }

    /// The accounts of every live session, in account order (the admin view).
    pub fn live_accounts(&self, now: Instant) -> Vec<&SessionAccount> {
        let mut live: Vec<&SessionAccount> = self
            .by_key
            .values()
            .filter(|(_, since)| self.alive(*since, now))
            .map(|(account, _)| account)
            .collect();
        live.sort_by_key(|a| a.id);
        live
    }

    /// Closes a session, live or held; `false` if the key is not a session key.
    pub fn close(&mut self, key: &SessionKey) -> bool {
        if self.held.remove(key).is_some() {
            return true;
        }
        self.homes.remove(key);
        match self.by_key.remove(key) {
            Some((account, _)) => {
                self.by_account.remove(&account.id);
                self.channel_changes.retain(|(a, _), _| *a != account.id);
                self.premium_switches.remove(&account.id);
                true
            }
            None => false,
        }
    }

    /// When `character` of `account` last changed channel in the account's session.
    pub fn last_channel_change(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> Option<Instant> {
        self.channel_changes.get(&(account, character)).copied()
    }

    /// `character` of `account` changed channel at `at` (World issued the change); nothing is kept
    /// for an account without a session.
    pub fn record_channel_change(
        &mut self,
        account: AccountId,
        character: CharacterId,
        at: Instant,
    ) {
        if self.by_account.contains_key(&account) {
            self.channel_changes.insert((account, character), at);
        }
    }

    /// When `account` last switched its premium in its session.
    pub fn last_premium_switch(&self, account: AccountId) -> Option<Instant> {
        self.premium_switches.get(&account).copied()
    }

    /// `account` switched its premium at `at`; nothing is kept for an account without a session.
    pub fn record_premium_switch(&mut self, account: AccountId, at: Instant) {
        if self.by_account.contains_key(&account) {
            self.premium_switches.insert(account, at);
        }
    }

    /// When `character` last changed its job since the server started.
    pub fn last_job_change(&self, character: CharacterId) -> Option<Instant> {
        self.job_changes.get(&character).copied()
    }

    /// `character` changed its job at `at`.
    pub fn record_job_change(&mut self, character: CharacterId, at: Instant) {
        self.job_changes.insert(character, at);
    }

    /// The upgrade attempts of `character` since its last solved upgrade captcha (K324).
    pub fn upgrades_counted(&self, character: CharacterId) -> u32 {
        self.upgrades.get(&character).copied().unwrap_or(0)
    }

    /// `character` has `count` upgrade attempts since its last solved upgrade captcha.
    pub fn record_upgrades(&mut self, character: CharacterId, count: u32) {
        if count == 0 {
            self.upgrades.remove(&character);
        } else {
            self.upgrades.insert(character, count);
        }
    }

    /// The materials `character` gathered since its last gathering captcha (F 17072).
    pub fn gathered_counted(&self, character: CharacterId) -> u32 {
        self.gathered.get(&character).copied().unwrap_or(0)
    }

    /// `character` gathered `count` materials since its last gathering captcha.
    pub fn record_gathered(&mut self, character: CharacterId, count: u32) {
        if count == 0 {
            self.gathered.remove(&character);
        } else {
            self.gathered.insert(character, count);
        }
    }

    /// The captcha `character` owes from its last stay (G-P8-60).
    pub fn captcha_owed(&self, character: CharacterId) -> Option<ro_protocol::enums::ECaptchaType> {
        self.captchas.get(&character).copied()
    }

    /// `character` owes `kind` as its stay ends, or nothing.
    pub fn record_captcha(
        &mut self,
        character: CharacterId,
        kind: Option<ro_protocol::enums::ECaptchaType>,
    ) {
        match kind {
            Some(kind) => {
                self.captchas.insert(character, kind);
            }
            None => {
                self.captchas.remove(&character);
            }
        }
    }
}

/// A character of an account that has been admitted to an instance and whose leave World has not
/// been told of yet. Not `Copy`: it holds its session key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InGame {
    /// The admission that put it there; only a leave report of this admission removes the record.
    pub admission: AdmissionId,
    /// The admitted character.
    pub character: CharacterId,
    /// The instance it was admitted to. It may have ended without a panic: then the record stays
    /// until the instance's shutdown reports the final save.
    pub instance: InstanceId,
    /// The login session the admission came with: a kick ends this one only, never a newer login of the
    /// account (Phase 8 Task 19).
    pub session: SessionKey,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K324: World keeps a character's upgrade attempts past its stay; 0 leaves no entry.
    #[test]
    fn the_upgrade_count_is_kept_per_character_until_it_is_solved() {
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let (one, two) = (CharacterId(1), CharacterId(2));
        assert_eq!(sessions.upgrades_counted(one), 0);
        sessions.record_upgrades(one, 50);
        sessions.record_upgrades(two, 12);
        assert_eq!(
            (
                sessions.upgrades_counted(one),
                sessions.upgrades_counted(two)
            ),
            (50, 12)
        );
        sessions.record_upgrades(one, 0);
        assert_eq!(sessions.upgrades_counted(one), 0);
        assert_eq!(
            sessions.upgrades.len(),
            1,
            "vacuum guard: only the other one is kept"
        );
    }

    /// Review r2-client-input-2 (F 17072): World keeps a character's gathered materials since its last gathering
    /// captcha past its stay, like the upgrades; 0 leaves no entry.
    #[test]
    fn the_gathered_count_is_kept_per_character_until_the_captcha() {
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let (one, two) = (CharacterId(1), CharacterId(2));
        assert_eq!(sessions.gathered_counted(one), 0);
        sessions.record_gathered(one, 49);
        sessions.record_gathered(two, 3);
        assert_eq!(
            (
                sessions.gathered_counted(one),
                sessions.gathered_counted(two)
            ),
            (49, 3)
        );
        sessions.record_gathered(one, 0);
        assert_eq!(sessions.gathered_counted(one), 0);
        assert_eq!(
            sessions.gathered.len(),
            1,
            "vacuum guard: only the other one is kept"
        );
    }

    fn account(id: i64, authority: AuthorityTypes) -> SessionAccount {
        SessionAccount {
            id: AccountId(id),
            login_name: format!("account{id}"),
            authority: i32::from(u8::from(authority)),
        }
    }

    /// K407 (3): every session keeps its login's address. A player's session is away from any other (the web
    /// shop refuses it there), but not elsewhere (no other door does); a GM's is both. A session opened from the
    /// server's own machine, or without an address, is never away, and an IPv4 address written as IPv6 is the
    /// same address.
    #[test]
    fn every_session_is_bound_to_its_login_address_and_only_a_gms_everywhere() {
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let now = Instant::now();
        let home: IpAddr = IpAddr::from([198, 51, 100, 7]);
        let mapped = IpAddr::V6(std::net::Ipv4Addr::new(198, 51, 100, 7).to_ipv6_mapped());
        let elsewhere: IpAddr = IpAddr::from([203, 0, 113, 9]);
        let loopback: IpAddr = IpAddr::from([127, 0, 0, 1]);
        let (player, gm, local, unknown) = (
            SessionKey::new("player".to_owned()),
            SessionKey::new("gm".to_owned()),
            SessionKey::new("local".to_owned()),
            SessionKey::new("unknown".to_owned()),
        );
        sessions.open(
            account(1, AuthorityTypes::AuthorityPlayer),
            player.clone(),
            Some(home),
            now,
        );
        sessions.open(
            account(2, AuthorityTypes::AuthorityGameMaster),
            gm.clone(),
            Some(home),
            now,
        );
        sessions.open(
            account(3, AuthorityTypes::AuthorityPlayer),
            local.clone(),
            Some(loopback),
            now,
        );
        sessions.open(
            account(4, AuthorityTypes::AuthorityPlayer),
            unknown.clone(),
            None,
            now,
        );
        // vacuum guard: at home nobody is away
        for key in [&player, &gm] {
            assert!(!sessions.is_away(key, home) && !sessions.is_away(key, mapped));
        }
        assert!(sessions.is_away(&player, elsewhere));
        assert!(!sessions.is_elsewhere(&player, elsewhere));
        assert!(sessions.is_away(&gm, elsewhere) && sessions.is_elsewhere(&gm, elsewhere));
        assert!(
            !sessions.is_away(&player, loopback),
            "the server's own machine"
        );
        for key in [&local, &unknown] {
            assert!(!sessions.is_away(key, elsewhere));
        }
        // A new login from the new address replaces the session and binds the new one there.
        let moved = SessionKey::new("moved".to_owned());
        sessions.open(
            account(1, AuthorityTypes::AuthorityPlayer),
            moved.clone(),
            Some(elsewhere),
            now,
        );
        assert!(!sessions.is_away(&moved, elsewhere) && sessions.is_away(&moved, home));
        assert!(
            !sessions.is_away(&player, elsewhere),
            "the old key keeps no address"
        );
    }

    /// r2-gm-auth-1 (K414 (4)): a session held for its login's 2FA code is no session yet. Its key is taken, but
    /// it names no account, replaces no session of the account and is not kept alive by the account's stay; the
    /// release opens it and only then does it replace the account's session.
    #[test]
    fn a_held_session_names_nobody_and_replaces_nothing_until_it_is_released() {
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let now = Instant::now();
        let home: IpAddr = IpAddr::from([198, 51, 100, 7]);
        let (live, held) = (
            SessionKey::new("live".to_owned()),
            SessionKey::new("held".to_owned()),
        );
        let ali = account(1, AuthorityTypes::AuthorityPlayer);
        assert_eq!(
            sessions.open(ali.clone(), live.clone(), Some(home), now),
            None
        );
        sessions.hold(ali.clone(), held.clone(), Some(home), now);
        assert!(sessions.contains(&held), "its key is not drawn again");
        assert_eq!(sessions.account(&held, now), None, "it names nobody");
        assert_eq!(sessions.holder(&held), None);
        assert_eq!(sessions.key_of(ali.id), Some(&live), "the live one stays");
        assert_eq!(sessions.account(&live, now), Some(&ali));
        let later = now + Duration::from_secs(30);
        assert_eq!(
            sessions.release(&held, Some(home), later),
            Some((ali.id, Some(live.clone()))),
            "released, it replaces the live one"
        );
        assert_eq!(sessions.account(&held, later), Some(&ali));
        assert_eq!(sessions.account(&live, later), None);
        assert!(
            !sessions.is_away(&held, home),
            "bound to its login's address"
        );
        assert_eq!(
            sessions.release(&held, Some(home), later),
            None,
            "released once"
        );
    }

    /// r2-gm-auth-1: a held session ends as a session does: at a logout, after its lifetime, with its account's
    /// sessions; and a GM's is not released from another address than its login's (P9-288).
    #[test]
    fn a_held_session_ends_like_a_session_and_a_gms_only_at_home() {
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let now = Instant::now();
        let home: IpAddr = IpAddr::from([198, 51, 100, 7]);
        let elsewhere: IpAddr = IpAddr::from([203, 0, 113, 9]);
        let key = |name: &str| SessionKey::new(name.to_owned());
        let ali = account(1, AuthorityTypes::AuthorityPlayer);
        let gm = account(2, AuthorityTypes::AuthorityGameMaster);

        sessions.hold(ali.clone(), key("logout"), Some(home), now);
        assert!(sessions.close(&key("logout")));
        assert_eq!(sessions.release(&key("logout"), None, now), None);

        sessions.hold(ali.clone(), key("old"), Some(home), now);
        assert!(sessions.purge(now + Duration::from_secs(60)).is_empty());
        assert!(!sessions.contains(&key("old")), "purged with its lifetime");

        sessions.hold(ali.clone(), key("a1"), Some(home), now);
        sessions.hold(ali.clone(), key("a2"), Some(home), now);
        sessions.hold(gm.clone(), key("gm"), Some(home), now);
        assert_eq!(sessions.drop_held_of(ali.id), 2);
        assert!(!sessions.contains(&key("a1")) && !sessions.contains(&key("a2")));

        assert_eq!(
            sessions.release(&key("gm"), Some(elsewhere), now),
            None,
            "a GM's from elsewhere"
        );
        assert!(!sessions.contains(&key("gm")), "and it is gone");
        sessions.hold(gm.clone(), key("gm2"), Some(home), now);
        assert_eq!(
            sessions.release(&key("gm2"), Some(home), now),
            Some((gm.id, None)),
            "vacuum guard: at home it is released"
        );
        let player = key("player");
        sessions.hold(ali.clone(), player.clone(), Some(home), now);
        assert_eq!(
            sessions.release(&player, Some(elsewhere), now),
            Some((ali.id, None)),
            "a player's is bound at the web shop only"
        );
    }

    /// G-P8-60: an open captcha is kept per character past its stay and its session; a stay that ends owing none
    /// clears it.
    #[test]
    fn an_owed_captcha_is_kept_per_character_until_a_stay_ends_without_it() {
        use ro_protocol::enums::ECaptchaType;
        let mut sessions = Sessions::new(Duration::from_secs(60));
        let (one, two) = (CharacterId(1), CharacterId(2));
        assert_eq!(sessions.captcha_owed(one), None);
        sessions.record_captcha(one, Some(ECaptchaType::UpgradeCount));
        sessions.record_captcha(two, Some(ECaptchaType::MacroReporting));
        assert_eq!(
            (sessions.captcha_owed(one), sessions.captcha_owed(two)),
            (
                Some(ECaptchaType::UpgradeCount),
                Some(ECaptchaType::MacroReporting)
            )
        );
        sessions.record_captcha(one, None);
        assert_eq!(sessions.captcha_owed(one), None);
        assert_eq!(
            sessions.captchas.len(),
            1,
            "vacuum guard: only the other one is kept"
        );
    }
}
