//! Premium (plan Phase 4 Task 14; G-P4-23, D-9, K142, G-P3-61; `docs/phase-4/premium-research.md`,
//! `docs/phase-4/re-premium.md`).
//!
//! **State.** An account owns premiums ([`PremiumEntry`], Rise `PREMIUM_MAININFO`): a kind, the one
//! game server it works on (0 = every server) and its end. One of them is active, and only the active
//! one changes anything ([`modifiers`]; the free resets read every entry, as the client's bodies do).
//! The state lives in memory ([`Premiums`] on the player) and is written with the character save
//! once it changed (K171); the table belongs to the account, and World lets one character of an
//! account into the game at a time.
//!
//! **The end of a premium** takes effect in the tick it passes ([`Premiums::refresh`], the port of
//! `HasActivePremium` `0x14568C440`): the first entry that works here and has not ended becomes
//! active, or none. An ended entry stays in the list until the next entry, as in the body, so a
//! switch to it is answered with `PremiumHasExpired` and the positions the client holds stay right.
//!
//! **An entry** is every zone TCP login: the login, a zone change and a channel change. The client
//! builds its list anew from s2c 0x31 each time, so the server does too ([`Premiums::from_stored`]):
//! ended premiums leave the list, and with them the free resets they kept (K189 (4)). When no
//! unexpired premium is active, the first one that works here becomes active.
//!
//! **The switch** (`Server_SwitchPremiumType`, [`switch`]) names an entry by its position in the list
//! the client holds: a premium given during a stay is appended, so no position moves; only a removal
//! moves the ones behind it. "Complete" is no kind of its own (`EPremiumType` has none): it is the three
//! entries Farm, XP and Battle ([`COMPLETE`]), of which one is active (guessed, registered: what the
//! official server grants for it was not observed).
//!
//! Ends are whole seconds: `m_iPremiumTime` is an `i32` of Unix seconds.

pub mod modifiers;
pub mod records;
pub mod switch;

use jiff::Timestamp;
use ro_content::{PremiumKind, PremiumTable};
use ro_db::{AccountPremium, AccountPremiumSave, PremiumKey};
use ro_protocol::enums::EPremiumType;

use crate::server_number::ServerNumber;

pub use modifiers::{PremiumModifiers, discounted, raised, raised_by};
pub use records::PremiumCall;
pub use switch::{SwitchCheck, check as check_switch, usable};

/// `ActiveServer` of a premium that works on every game server (`0x14568C440`).
pub const EVERY_SERVER: u8 = 0;

/// The premium that leaves gathering as slow as it is without one.
const ELITE: PremiumKind = PremiumKind(EPremiumType::ElitePremium as u8);

/// The kinds a "Complete" premium grants: "You can switch between Farm, Battle and XP Premium" (the
/// official shop text); that they are three entries is inferred (registered).
pub const COMPLETE: [PremiumKind; 3] = [
    PremiumKind(EPremiumType::FarmPremium as u8),
    PremiumKind(EPremiumType::XpPremium as u8),
    PremiumKind(EPremiumType::BattlePremium as u8),
];

/// The latest end a premium may have: the last second the wire's `i32` holds.
const LATEST_END_S: i64 = i32::MAX as i64;

/// A premium the account owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PremiumEntry {
    /// The kind.
    pub kind: PremiumKind,
    /// The number of the only game server it works on, or [`EVERY_SERVER`].
    pub server: u8,
    /// When it ends, Unix seconds; at most `i32::MAX`.
    ends_at_s: i32,
}

impl PremiumEntry {
    /// When it ends, Unix seconds.
    pub const fn ends_at_s(&self) -> i32 {
        self.ends_at_s
    }

    /// Whether it works on the game server `here` (`None`: a server no premium can name, where only
    /// the premiums of every server work): `ActiveServer` is 0 or `here`'s number
    /// ([`ServerNumber::premium_server`], G-P4-55).
    pub fn works_on(&self, here: Option<ServerNumber>) -> bool {
        self.server == EVERY_SERVER
            || here.and_then(ServerNumber::premium_server) == Some(self.server)
    }

    /// Whether it has ended at `now_s` (Unix seconds): from its last second on (`0x14568C440`:
    /// `m_iPremiumTime <= now`).
    pub fn has_ended(&self, now_s: i64) -> bool {
        i64::from(self.ends_at_s) <= now_s
    }

    fn key(&self) -> PremiumKey {
        (i16::from(self.kind.0), i16::from(self.server))
    }
}

/// Why a premium could not be given; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GiveError {
    /// The content has no such kind, or it is 0 (none).
    #[error("premium kind {0} does not exist")]
    UnknownKind(u8),
    /// The duration is not above 0, or the premium would end after the last second the wire
    /// carries (19 January 2038).
    #[error("the premium would end outside the range the client holds")]
    OutOfRange,
}

/// The premiums of a player's account and which one is active (module documentation).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Premiums {
    /// The order the client gets, which its switch request indexes: by kind and server at the entry,
    /// what is given later behind them.
    entries: Vec<PremiumEntry>,
    /// The active premium (`m_bPremiumType`, `m_iPremiumTime`), a copy of its entry.
    active: Option<PremiumEntry>,
    /// The state differs from the stored one: every save of this entry carries it.
    changed: bool,
    /// The premiums removed in this stay whose deletion is not known to be committed, each with the
    /// number of its removal.
    removed: Vec<(PremiumKey, u64)>,
    /// How many removals this stay has seen.
    removals: u64,
    /// The game server the player is on ([`Self::from_stored`]); `None` in a list built without one,
    /// where only the premiums of every server work.
    here: Option<ServerNumber>,
}

impl Premiums {
    /// The premiums stored for the account, at `now_s` (Unix seconds): ended ones are left out (their
    /// rows stay). Without an unexpired active one, the first that works here becomes active, whether
    /// the active one ended or a premium was bought while the owner was away (guessed, registered).
    /// A row the wire cannot carry is left out with an `error` line (the table's checks refuse one).
    /// `here` is the game server the player entered (G-P4-55): a premium of another server stays in
    /// the list but never becomes active, also when the account marked it active there.
    pub fn from_stored(rows: &[AccountPremium], now_s: i64, here: ServerNumber) -> Self {
        let mut out = Self {
            here: Some(here),
            ..Self::default()
        };
        for row in rows {
            let (Ok(kind), Ok(server), Ok(ends_at_s)) = (
                u8::try_from(row.premium_type),
                u8::try_from(row.active_server),
                i32::try_from(row.expires_at.as_second()),
            ) else {
                tracing::error!(
                    premium_type = row.premium_type,
                    active_server = row.active_server,
                    "stored premium outside the range of the wire left out"
                );
                continue;
            };
            let entry = PremiumEntry {
                kind: PremiumKind(kind),
                server,
                ends_at_s,
            };
            // A premium marked active on another server is not active here (G-P4-55; guessed,
            // registered: the client keeps a marked premium until it ends, but a premium bound to one
            // server never works on another).
            if row.is_active && entry.works_on(out.here) {
                out.active = Some(entry);
            }
            if !entry.has_ended(now_s) {
                out.entries.push(entry);
            }
        }
        out.entries.sort_by_key(PremiumEntry::key);
        if out.active.is_none_or(|active| active.has_ended(now_s)) {
            out.active = out.next(now_s);
            out.changed = out.active.is_some();
        }
        out
    }

    /// Every premium of the account, in the order the client holds them; ended ones stay until the
    /// next entry.
    pub fn entries(&self) -> &[PremiumEntry] {
        &self.entries
    }

    /// The active premium, as of the last [`Self::refresh`].
    pub const fn active(&self) -> Option<PremiumEntry> {
        self.active
    }

    /// The port of `HasActivePremium` (`0x14568C440`) at `now_s` (Unix seconds): an active premium
    /// that has ended gives its place to the first entry that works on this server and has not
    /// ended, or to none. A player without an active premium keeps none, whatever it owns. Whether
    /// the active premium changed.
    pub fn refresh(&mut self, now_s: i64) -> bool {
        if !self.active.is_some_and(|active| active.has_ended(now_s)) {
            return false;
        }
        self.active = self.next(now_s);
        // The next entry ignores the mark of an ended premium, so only a new active one is worth a
        // write.
        self.changed |= self.active.is_some();
        true
    }

    /// The first entry that works on this server and has not ended.
    fn next(&self, now_s: i64) -> Option<PremiumEntry> {
        self.entries
            .iter()
            .find(|entry| self.works_here(entry) && !entry.has_ended(now_s))
            .copied()
    }

    /// Whether `entry` works on the game server the player is on ([`PremiumEntry::works_on`]).
    pub fn works_here(&self, entry: &PremiumEntry) -> bool {
        entry.works_on(self.here)
    }

    /// Makes `entry`, one of [`Self::entries`], the active premium.
    pub(crate) fn activate(&mut self, entry: PremiumEntry) {
        self.active = Some(entry);
        self.changed = true;
    }

    /// Gives the account `seconds` more of the premium `kind`, usable on every server: a premium it
    /// owns already ends that much later (guessed, registered), a new or ended one starts at
    /// `now_s`. It becomes active when none is.
    ///
    /// # Errors
    /// [`GiveError`]; nothing changed.
    pub fn give(
        &mut self,
        kind: PremiumKind,
        seconds: i64,
        now_s: i64,
        table: &PremiumTable,
    ) -> Result<(), GiveError> {
        if kind.0 == EPremiumType::None as u8 || table.row(kind).is_none() {
            return Err(GiveError::UnknownKind(kind.0));
        }
        if seconds <= 0 {
            return Err(GiveError::OutOfRange);
        }
        let held = self
            .entries
            .iter()
            .position(|e| e.kind == kind && e.server == EVERY_SERVER);
        let from = held
            .and_then(|index| self.entries.get(index))
            .map_or(now_s, |entry| i64::from(entry.ends_at_s).max(now_s));
        let ends_at_s = from
            .checked_add(seconds)
            .filter(|end| *end <= LATEST_END_S)
            .and_then(|end| i32::try_from(end).ok())
            .ok_or(GiveError::OutOfRange)?;
        let entry = PremiumEntry {
            kind,
            server: EVERY_SERVER,
            ends_at_s,
        };
        match held.and_then(|index| self.entries.get_mut(index)) {
            Some(slot) => *slot = entry,
            // Behind the others: the positions the client holds stay right.
            None => self.entries.push(entry),
        }
        self.removed.retain(|(key, _)| *key != entry.key());
        if self.active.is_none_or(|active| active.key() == entry.key()) {
            self.active = Some(entry);
        }
        self.changed = true;
        Ok(())
    }

    /// A coupon of the premium `kind` is used (WP-6.2; official premium cards F 20749, 2026-07-17): a new kind
    /// ends every other premium of the account, the running one included, whose time is lost; the kind it already
    /// holds unexpired gets `seconds` more ([`Self::give`]). That the held but inactive ones (a Complete's other two)
    /// end with it is ours (guessed, registered).
    ///
    /// # Errors
    /// [`GiveError`]; nothing changed.
    pub fn use_coupon(
        &mut self,
        kind: PremiumKind,
        seconds: i64,
        now_s: i64,
        table: &PremiumTable,
    ) -> Result<(), GiveError> {
        let is_held = self
            .entries
            .iter()
            .any(|entry| entry.kind == kind && !entry.has_ended(now_s));
        let mut after = self.clone();
        if !is_held {
            let mut others: Vec<PremiumKind> = after
                .entries
                .iter()
                .map(|entry| entry.kind)
                .filter(|other| *other != kind)
                .collect();
            others.sort_unstable();
            others.dedup();
            for other in others {
                after.remove(other, now_s);
            }
        }
        after.give(kind, seconds, now_s, table)?;
        *self = after;
        Ok(())
    }

    /// Takes every premium of the kind `kind` from the account; an active one gives its place as an
    /// ended one does. Whether the account had one.
    pub fn remove(&mut self, kind: PremiumKind, now_s: i64) -> bool {
        let removal = self.removals.saturating_add(1);
        let gone: Vec<(PremiumKey, u64)> = self
            .entries
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| (e.key(), removal))
            .collect();
        if gone.is_empty() {
            return false;
        }
        self.removals = removal;
        self.entries.retain(|e| e.kind != kind);
        self.removed.extend(gone);
        if self.active.is_some_and(|active| active.kind == kind) {
            self.active = self.next(now_s);
        }
        self.changed = true;
        true
    }

    /// What a save writes: `None` while the stored rows are right. Once the state changed, every save
    /// of this entry carries it whole, so a coalesced or dropped save loses nothing.
    pub fn save(&self) -> Option<AccountPremiumSave> {
        self.changed.then(|| AccountPremiumSave {
            rows: self
                .entries
                .iter()
                .filter_map(|entry| {
                    let (premium_type, active_server) = entry.key();
                    Some(AccountPremium {
                        premium_type,
                        active_server,
                        expires_at: Timestamp::from_second(i64::from(entry.ends_at_s)).ok()?,
                        is_active: self.active == Some(*entry),
                    })
                })
                .collect(),
            removed: self.removed.iter().map(|(key, _)| *key).collect(),
        })
    }

    /// The last removal a save taken now deletes rows for; `None` when it deletes none.
    pub(crate) fn unconfirmed_removal(&self) -> Option<u64> {
        self.removed.iter().map(|(_, removal)| *removal).max()
    }

    /// A save taken when the last removal was `removal` has committed: its rows are gone, and no
    /// later save deletes them again, so a row inserted from now on stays.
    pub(crate) fn removals_committed(&mut self, removal: u64) {
        self.removed.retain(|(_, number)| *number > removal);
    }

    /// Whether gathering takes its plain time: any premium but Elite. Without one, and with Elite, it goes
    /// at half the speed (patch notes 9.2.0 item 10; seen on 2026-12-22, `docs/phase-5/re-gathering.md`
    /// section 1d).
    pub fn gathers_at_full_speed(&self) -> bool {
        self.active.is_some_and(|active| active.kind != ELITE)
    }

    /// What the active premium changes now ([`PremiumModifiers`]; nothing without one).
    pub fn modifiers<'c>(&self, table: &'c PremiumTable) -> PremiumModifiers<'c> {
        PremiumModifiers::new(self.active.map(|active| active.kind), table)
    }

    /// Whether the stat reset is free (`0x1457CAE90`): the active premium or any premium in the list
    /// grants it.
    pub fn free_stat_reset(&self, table: &PremiumTable) -> bool {
        self.any_row(table, |row| row.free_stat_redistribution)
    }

    /// Whether the skill reset is free (`0x1457CAA90`): as [`Self::free_stat_reset`].
    pub fn free_skill_reset(&self, table: &PremiumTable) -> bool {
        self.any_row(table, |row| row.free_skill_redistribution)
    }

    /// Whether `grants` holds for the row of the active premium or of any entry of the list. The
    /// bodies do not look at an entry's end and the client shows the cost by the same rule, so an ended
    /// premium keeps the free reset until the next entry, a zone or channel change included (decided,
    /// K189; module documentation).
    fn any_row(
        &self,
        table: &PremiumTable,
        grants: impl Fn(&ro_content::PremiumRow) -> bool,
    ) -> bool {
        self.active
            .iter()
            .chain(&self.entries)
            .any(|entry| table.row(entry.kind).is_some_and(&grants))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A removal made after the save that commits is not confirmed by it.
    #[test]
    fn a_commit_confirms_only_the_removals_its_save_carried() {
        const FARM: PremiumKind = PremiumKind(3);
        let entry = PremiumEntry {
            kind: FARM,
            server: EVERY_SERVER,
            ends_at_s: 100,
        };
        let mut p = Premiums {
            entries: vec![entry],
            ..Premiums::default()
        };
        assert_eq!(p.unconfirmed_removal(), None);
        assert!(p.remove(FARM, 0));
        let carried = p.unconfirmed_removal().unwrap_or_default();
        // Given and removed again before the writer's word on the first save.
        p.removed.clear();
        p.entries.push(entry);
        assert!(p.remove(FARM, 0));
        p.removals_committed(carried);
        assert_eq!(p.save().map(|s| s.removed), Some(vec![(3, 0)]));
        p.removals_committed(p.unconfirmed_removal().unwrap_or_default());
        assert_eq!(p.save().map(|s| s.removed), Some(vec![]));
    }
}
