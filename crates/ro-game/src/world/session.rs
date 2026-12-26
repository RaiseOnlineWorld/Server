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
    /// The address a GM's session was opened from (P9-288): its key is refused from any other. Only GMs'
    /// sessions have one; a player's key works from wherever the player is.
    homes: HashMap<SessionKey, IpAddr>,
    by_account: HashMap<AccountId, SessionKey>,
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
}

impl Sessions {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            by_key: HashMap::new(),
            homes: HashMap::new(),
            by_account: HashMap::new(),
            channel_changes: HashMap::new(),
            premium_switches: HashMap::new(),
            job_changes: HashMap::new(),
            upgrades: HashMap::new(),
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
    /// returns the key of the session it replaces, if any. A GM's session is bound to `from`
    /// ([`Self::is_elsewhere`]).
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
        if account.is_gm()
            && let Some(from) = from.map(|from| from.to_canonical())
            && !from.is_loopback()
        {
            self.homes.insert(key.clone(), from);
        }
        self.channel_changes.retain(|(a, _), _| *a != account.id);
        self.premium_switches.remove(&account.id);
        self.by_key.insert(key, (account, now));
        old
    }

    /// Ends every session whose lifetime is over; returns their keys.
    pub fn purge(&mut self, now: Instant) -> Vec<SessionKey> {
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
        let from = from.to_canonical();
        !from.is_loopback() && self.homes.get(key).is_some_and(|home| *home != from)
    }

    /// The account of the session `key`, live or not yet purged (K309 (6): the session a refused attempt
    /// from elsewhere ends).
    pub fn holder(&self, key: &SessionKey) -> Option<AccountId> {
        self.by_key.get(key).map(|(account, _)| account.id)
    }

    /// Whether the key is a session key in use (live or not yet purged), so a fresh key never
    /// repeats it.
    pub fn contains(&self, key: &SessionKey) -> bool {
        self.by_key.contains_key(key)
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

    /// Closes a session; `false` if the key is not a session key.
    pub fn close(&mut self, key: &SessionKey) -> bool {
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
}
