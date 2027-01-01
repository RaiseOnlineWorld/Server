//! Saved buffs (plan Phase 3 Task 28, K158; study S24, `magst` §4.4; `game.character_saved_skill`,
//! `docs/data/tables/character_saved_skill.md`; the client side: `docs/phase-3/task-28-buffs.md`).
//!
//! - **What is kept (K158).** The final save (a logout, a disconnect, a zone or channel change)
//!   keeps only the buffs gained by using an item ([`item_buff`]: a type-4 buff of a skill that uses
//!   up an item, is no class skill and is not cast at an enemy), never a stun or a freeze; ordinary
//!   skill buffs end with the entry. "Not a debuff" is the skill's moral here, not
//!   [`super::is_debuff`]: that rule calls every type without a column set a debuff (2369's
//!   default), which would drop Rise's own item buffs (food, the gathering scrolls, `Mystic
//!   Leviathan`; review N-1), while the item debuffs (`Slow`, `Massive Slow`, `Thunderstruck`,
//!   `Freezing Bolt`) all have enemy morals. `guessed (HDKO)`: 2369's `InsertSavedMagic` callers keep a type-4 buff of the
//!   item-scroll skill space (skill numbers above 500000) and every type-6 transform
//!   (`Unit.h:1392`, `MagicUnit.h:134`); Rise's skill numbers have no such space, so the item column
//!   (`UseItem`) outside the class pages stands for it (registered). Transformations (type 6) are
//!   kept the same way once they are built. The Rise client applies no filter of its own: it stores
//!   whatever saved set the server sends (`task-28-buffs.md`).
//! - **The offline clock pauses (K158).** A kept buff keeps its remaining time. A row's
//!   `expires_at` is the logout instant plus that time, and the same save writes the logout instant
//!   (`game.character.logged_out_at`), so the entry reads the time left as their difference, however
//!   long the player was away (HDKO stores the remaining seconds, `Character.h:188`). The replay's
//!   s2c 0x23 carries the time left, so the client's end is the entry's now plus it.
//! - **Pending buffs.** The loaded buffs wait as [`Pending`] until the client is ready; a final save
//!   before that keeps them with their time left (review I-2), and the HP the entry's clamp took
//!   off goes back with them ([`crate::player::Player::restore_health`], review I-3).
//! - **The restore.** Once the client of the entering player is ready (and the player lives), each
//!   pending buff is replayed through its type-4 row with the time it has left, without validation,
//!   cost or cooldown (taken, `magst` §4.4), and without the landing's heal. Its s2c 0x23 comes
//!   after the login burst, whose stat record shows the unbuffed values (6 of 6 official logins,
//!   `official-session-mining.md` §1).
//! - **No saved list goes to the client** (G-P3-110, P11-045; RE 115262544,
//!   `docs/phase-11/re-p11-045-saved-magic-recast.md` on phase-4-item): the client's saved set (a map
//!   `magicId:i32 -> DateTime` ticks, entries `{magicId @0, endTime @8 (i64)}`) is loaded from its own local
//!   database into `DbLoadSavedMagic` and written by its own native helper; no server call pushes it. The
//!   recast call `Server_RecastSavedMagic(strPlayerName, BuffType)` (0 = all) carries no time and reads like an
//!   operator command: it is decoded and answered with nothing (`gm::not_offered`), since the
//!   server's own replay above re-applies each buff with its time left. Whether the official server answers it
//!   stays a recording.

use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::{MagicBase, MagicId};
use ro_db::SavedSkill;

use super::BuffSet;

/// K158: whether a buff of the skill `base` is gained by using an item: the skill uses up an item
/// (`UseItem`), is no class skill and is not cast at an enemy (`guessed (HDKO)`, module
/// documentation). `Aarvad's Myth` uses up an item too, but on its class page, so it is a skill
/// buff; the item `Slow` is an enemy's debuff.
pub fn item_buff(base: &MagicBase) -> bool {
    base.required_item.is_some()
        && base.class.is_none()
        && !crate::magic::cast::is_offensive(base.target)
}

/// A buff kept by a save: the skill and the wall-clock instant it ends, counted from the logout
/// instant of the same save (K158).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedBuff {
    /// The skill.
    pub magic: MagicId,
    /// When it ends.
    pub expires_at: Timestamp,
}

impl SavedBuff {
    /// The stored row.
    pub fn row(&self) -> SavedSkill {
        SavedSkill {
            magic_id: self.magic.0,
            expires_at: self.expires_at,
        }
    }

    /// The kept buff of a stored row.
    pub fn of(row: &SavedSkill) -> Self {
        Self {
            magic: MagicId(row.magic_id),
            expires_at: row.expires_at,
        }
    }

    /// The time it has left, counted from `logged_out_at`, the logout instant the same save wrote
    /// (K158: the clock pauses while the player is away); `None` when nothing is left.
    pub fn remaining(&self, logged_out_at: Timestamp) -> Option<Duration> {
        let left = self
            .expires_at
            .as_millisecond()
            .checked_sub(logged_out_at.as_millisecond())?;
        u64::try_from(left)
            .ok()
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis)
    }
}

/// A loaded buff waiting for its replay (module documentation): the skill and the time it has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    /// The skill.
    pub magic: MagicId,
    /// The time it has left.
    pub left: Duration,
}

/// The pending buffs of the stored `rows`, each with its time left counted from the logout instant
/// `logged_out_at` the same save wrote (K158). Without a logout instant the rows cannot be read and
/// nothing is pending (logged); a row with nothing left is dropped.
pub fn pending(rows: &[SavedSkill], logged_out_at: Option<Timestamp>) -> Vec<Pending> {
    if rows.is_empty() {
        return Vec::new();
    }
    let Some(logged_out_at) = logged_out_at else {
        tracing::warn!(
            rows = rows.len(),
            "saved buffs without a logout instant: not replayed"
        );
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let saved = SavedBuff::of(row);
            saved.remaining(logged_out_at).map(|left| Pending {
                magic: saved.magic,
                left,
            })
        })
        .collect()
}

/// The buffs a final save at the tick's `now`, which is the wall-clock instant `wall_now`, keeps
/// (module documentation, K158): the entries of `set` that `item` names as item buffs, that are no
/// stun or freeze and have time left, and the `pending` buffs not replayed yet; each with the
/// wall-clock instant it ends (`wall_now` plus its time left). One row per skill (the table's key):
/// of two of one skill the later end is kept.
pub fn kept(
    set: &BuffSet,
    pending: &[Pending],
    now: Instant,
    wall_now: Timestamp,
    item: impl Fn(MagicId) -> bool,
) -> Vec<SavedBuff> {
    let running = set
        .iter()
        .filter(|b| !b.kind.is_lock() && item(b.magic))
        .map(|b| (b.magic, b.ends_at.saturating_duration_since(now)));
    let waiting = pending.iter().map(|p| (p.magic, p.left));
    let mut out: Vec<SavedBuff> = Vec::with_capacity(set.len().saturating_add(pending.len()));
    for (magic, left) in running.chain(waiting) {
        if left.is_zero() {
            continue;
        }
        let Some(expires_at) = i64::try_from(left.as_millis())
            .ok()
            .and_then(|left| wall_now.as_millisecond().checked_add(left))
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        else {
            continue;
        };
        match out.iter_mut().find(|s| s.magic == magic) {
            Some(same) => same.expires_at = same.expires_at.max(expires_at),
            None => out.push(SavedBuff { magic, expires_at }),
        }
    }
    out
}

impl crate::player::Player {
    /// The buffs a final save of this player at `now` (wall clock `wall_now`) keeps ([`kept`] of the item
    /// buffs): a rider's run speed buff, set aside for the ride, is one of them.
    pub fn saved_buffs(
        &self,
        content: &ro_content::Content,
        now: Instant,
        wall_now: Timestamp,
    ) -> Vec<SavedSkill> {
        let mut buffs = self.unit.buffs.clone();
        if let Some(aside) = self.animals.speed_aside {
            let _change = buffs.apply(aside);
        }
        kept(&buffs, &self.restore, now, wall_now, |magic| {
            content
                .magic
                .get(magic)
                .is_some_and(|def| item_buff(&def.base))
        })
        .iter()
        .map(SavedBuff::row)
        .collect()
    }
}
