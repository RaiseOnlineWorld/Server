//! The zone credentials World issues and checks (spec 8 "Network routing"): their formats, their
//! generation from the injected RNG (R-ARCH-8), and a store that makes each one single-use and
//! time-limited.
//!
//! - **Session key** (`ro_util::credential::SessionKey`): issued at `/login`, sent back by the client
//!   as the `SessionKey` option of the first zone TCP login (`tcp.login.first_login_credential_option`).
//!   As a login-session id it lives until logout or the next login of the account; as a zone
//!   credential it is usable once per selection: the selection binds it to `(account, character,
//!   instance)` in a ticket that the zone TCP login consumes.
//! - **GuidHash** (`ro_util::credential::GuidHash`): issued with the zone TCP admission (sent in s2c
//!   0x01, `udp.token.issued_by_tcp_opcode`), bound to the same triple, consumed by the UDP NMT_Login.
//! - **TeleportHash** (`ro_util::credential::TeleportHash`, Phase 2 Task 27): issued by a zone
//!   transfer (sent by the old zone in `BeaconTeleportUser.TeleportGuid`), bound to `(account,
//!   character, destination instance)`, consumed by the c2s 0x01 with `LoginType=2` at the
//!   destination. A login that comes while the old zone still holds the player is refused with
//!   "Teleport Wait" and does not use it up (`tcp.teleport_token.survives_refused_login`).
//!
//! Single use and a lifetime of `WorldConfig::credential_ttl_ms` are our design (K91 (5), 60 s,
//! guessed: the official server's lifetime is not observable, docs/phase-1/guessed-values.md). A
//! credential value never reaches a log: only the redacting `Debug`/`Display` of the newtypes and
//! the [`CredentialKind`] do (R-SEC-1).

use super::AdmissionId;
use super::session::SessionAccount;
use crate::instance::InstanceId;
use rand::CryptoRng;
use ro_protocol::facts;
use ro_util::credential::{GuidHash, SessionKey, TeleportHash};
use ro_util::{AccountId, CharacterId};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::Hash;
use std::time::{Duration, Instant};

/// Which credential a check refused. The only detail of a refusal that is reported or logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialKind {
    /// The session key of a login (zone TCP login, `/select-character`).
    SessionKey,
    /// The GuidHash of a zone admission (UDP NMT_Login).
    GuidHash,
    /// The TeleportHash of a zone transfer (zone TCP login with `LoginType=2`, Phase 2 Task 27).
    TeleportHash,
}

impl CredentialKind {
    /// The log value of the kind.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionKey => "session_key",
            Self::GuidHash => "guid_hash",
            Self::TeleportHash => "teleport_hash",
        }
    }
}

/// `true` if the two strings are equal; usable in `const` assertions on catalog facts.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The form [`new_guid_hash`] writes. The UDP token and the TCP teleport token share it.
const FGUID_UNIQUE_OBJECT_GUID: &str = "fguid-unique-object-guid";
const _: () = assert!(
    same(facts::UDP_TOKEN_FORMAT, FGUID_UNIQUE_OBJECT_GUID),
    "the GuidHash is an FGuid in its unique-object form"
);
const _: () = assert!(
    same(facts::TCP_TELEPORT_TOKEN_FORMAT, FGUID_UNIQUE_OBJECT_GUID),
    "the teleport token (Phase 2) has the same form"
);

/// Random bytes of a session key, written as 20 lowercase hexadecimal characters. Source: the
/// official `/login` reply cached by the prototype (`login-cache/`, one sample: `sessionkey` has 20
/// characters, all lowercase hex; checked by length and character class only, the value was never
/// printed) and the prototype `server/components/login-http-api.js:461` (10 random bytes as hex);
/// Task 7's catalog entry `http_object` field `session_key` records the same form.
const SESSION_KEY_BYTES: usize = 10;

/// `FGuid::ToString(EGuidFormats::UniqueObjectGuid)` = `"%08X-%08X-%08X-%08X"` (`udp.token.format`):
/// four `u32` words, each 8 uppercase hex digits, joined by `-`.
const FGUID_WORDS: usize = 4;
/// Hex digits of one `u32` word.
const FGUID_WORD_DIGITS: usize = 8;
/// Length of the text: the words and the separators between them (35).
const FGUID_TEXT_LEN: usize = FGUID_WORDS * FGUID_WORD_DIGITS + (FGUID_WORDS - 1);

/// A new session key from the RNG.
pub(super) fn new_session_key(rng: &mut dyn CryptoRng) -> SessionKey {
    let mut bytes = [0u8; SESSION_KEY_BYTES];
    rng.fill_bytes(&mut bytes);
    let mut text = String::with_capacity(SESSION_KEY_BYTES * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    SessionKey::new(text)
}

/// A new GuidHash from the RNG.
pub(super) fn new_guid_hash(rng: &mut dyn CryptoRng) -> GuidHash {
    GuidHash::new(fguid_text(rng))
}

/// A new TeleportHash from the RNG: the same FGuid form (`tcp.teleport_token.format`).
pub(super) fn new_teleport_hash(rng: &mut dyn CryptoRng) -> TeleportHash {
    TeleportHash::new(fguid_text(rng))
}

/// `"%08X-%08X-%08X-%08X"` of four random words.
fn fguid_text(rng: &mut dyn CryptoRng) -> String {
    let mut text = String::with_capacity(FGUID_TEXT_LEN);
    for word in 0..FGUID_WORDS {
        if word > 0 {
            text.push('-');
        }
        let _ = write!(text, "{:08X}", rng.next_u32());
    }
    text
}

/// What a credential admits: one character of one account into one instance.
#[derive(Debug, Clone)]
pub(super) struct Ticket {
    /// The account, with what the zone login checks (K94 P4, P6).
    pub account: SessionAccount,
    /// The character the credential admits.
    pub character: CharacterId,
    /// The instance the credential routes to.
    pub instance: InstanceId,
    /// The zone TCP admission a GuidHash was issued with; `None` for a selection ticket.
    pub admission: Option<AdmissionId>,
    /// The character comes from the character list, not from another zone or channel.
    pub is_fresh_entry: bool,
}

/// Credentials of one kind that are still valid, each usable once until its lifetime ends.
///
/// Expiry is checked against the injected clock on every access, and [`CredentialStore::purge`]
/// drops the expired ones, so no timer runs. A credential is valid while less than `ttl` has passed
/// since it was issued.
pub(super) struct CredentialStore<K> {
    ttl: Duration,
    entries: HashMap<K, (Ticket, Instant)>,
}

impl<K: Hash + Eq> CredentialStore<K> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: HashMap::new(),
        }
    }

    fn alive(&self, issued: Instant, now: Instant) -> bool {
        now.saturating_duration_since(issued) < self.ttl
    }

    /// Drops every expired credential.
    pub fn purge(&mut self, now: Instant) {
        let ttl = self.ttl;
        self.entries
            .retain(|_, (_, issued)| now.saturating_duration_since(*issued) < ttl);
    }

    /// The account of every credential still stored, with the last moment it holds at `now`: `now`
    /// while it is live, the end of its lifetime once it has expired (until the purge drops it).
    pub fn holders(&self, now: Instant) -> impl Iterator<Item = (AccountId, Instant)> + '_ {
        self.entries.values().map(move |(ticket, issued)| {
            let end = issued.checked_add(self.ttl).unwrap_or(now);
            (ticket.account.id, end.min(now))
        })
    }

    /// Stores a credential issued at `now`; replaces an older one with the same key.
    pub fn insert(&mut self, key: K, ticket: Ticket, now: Instant) {
        self.entries.insert(key, (ticket, now));
    }

    /// Whether a live credential has this key (for drawing a fresh, unused value).
    pub fn contains(&self, key: &K, now: Instant) -> bool {
        self.peek(key, now).is_some()
    }

    /// The ticket of a live credential, without using it up.
    pub fn peek(&self, key: &K, now: Instant) -> Option<&Ticket> {
        self.entries
            .get(key)
            .filter(|(_, issued)| self.alive(*issued, now))
            .map(|(ticket, _)| ticket)
    }

    /// Uses a live credential up and returns its ticket.
    pub fn take(&mut self, key: &K, now: Instant) -> Option<Ticket> {
        let (ticket, issued) = self.entries.remove(key)?;
        self.alive(issued, now).then_some(ticket)
    }

    /// Withdraws a credential (logout, replaced session).
    pub fn remove(&mut self, key: &K) {
        self.entries.remove(key);
    }

    /// Withdraws every credential bound to an instance (the instance is gone).
    pub fn remove_instance(&mut self, instance: InstanceId) {
        self.entries
            .retain(|_, (ticket, _)| ticket.instance != instance);
    }

    /// Withdraws every credential of an account (its admission ended).
    pub fn remove_account(&mut self, account: AccountId) {
        self.entries
            .retain(|_, (ticket, _)| ticket.account.id != account);
    }

    /// Whether the account holds a live credential for any instance.
    pub fn holds_account(&self, account: AccountId, now: Instant) -> bool {
        self.live_of(account, now).next().is_some()
    }

    /// Whether the account holds a live credential for `instance`.
    pub fn holds(&self, account: AccountId, instance: InstanceId, now: Instant) -> bool {
        self.live_of(account, now).any(|t| t.instance == instance)
    }

    /// Whether the account holds a live credential for another instance than `instance`.
    pub fn holds_elsewhere(&self, account: AccountId, instance: InstanceId, now: Instant) -> bool {
        self.live_of(account, now).any(|t| t.instance != instance)
    }

    fn live_of(&self, account: AccountId, now: Instant) -> impl Iterator<Item = &Ticket> {
        self.entries
            .values()
            .filter(move |(ticket, issued)| {
                ticket.account.id == account && self.alive(*issued, now)
            })
            .map(|(ticket, _)| ticket)
    }

    /// The tickets of every live credential.
    pub fn live(&self, now: Instant) -> impl Iterator<Item = &Ticket> {
        self.entries
            .values()
            .filter(move |(_, issued)| self.alive(*issued, now))
            .map(|(ticket, _)| ticket)
    }

    /// Withdraws the credentials of an account for one instance.
    pub fn withdraw(&mut self, account: AccountId, instance: InstanceId) {
        self.entries
            .retain(|_, (ticket, _)| ticket.account.id != account || ticket.instance != instance);
    }

    /// Number of live credentials bound to an instance: each holds a reserved seat there.
    pub fn count_for(&self, instance: InstanceId, now: Instant) -> usize {
        self.entries
            .values()
            .filter(|(ticket, issued)| ticket.instance == instance && self.alive(*issued, now))
            .count()
    }
}
