//! The server side of the skill bar profiles on the clan socket (`character-shortcuts`; F 20690; RE-3.1 and its
//! follow-ups, `docs/phase-11/forum-character-services.md`). A save or a delete is rare and must last, so it reaches
//! the database when the window asks, never from the tick (K171), through `game.character_skillbar_profile` (game
//! 1010, K414 (5)).
//!
//! The rules held here: a profile is 1 to 4 (the window's 1# to 4#), a shortcut lies on the skill bar's 8 bars of 10
//! places, at most one per place and as many as the bar holds; a skill the build does not have is refused by the
//! table's foreign key. A load is refused within `LOAD_INTERVAL` (10 minutes,
//! [`ro_game::progression::skill_bar_profile`]) of the last allowed one of the character (F 20690;
//! the client has no timer, RE-3.1); a load whose read fails delivered nothing and is taken back. That wait lives
//! in this desk's memory per character, across its sockets and logins, until the server restarts (K171, as the job
//! change's wait).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use futures::future::BoxFuture;
use ro_db::skillbar_profile::{PgSkillBarProfiles, ProfileError, StoredProfile};
use ro_db::{CharacterShortcut, DbError, SKILLBAR_BARS, SKILLBAR_SLOTS};
use ro_game::progression::skill_bar_profile::LoadGate;
use ro_social::{SkillBarDesk, SkillBarProfile, SkillBarRefusal, SkillBarShortcut};
use ro_util::{CharacterId, Clock};

/// The profiles of the window: 1# to 4# (`SaveSkillProfil_C`, labels `{1}#`).
pub const PROFILES: std::ops::RangeInclusive<u8> = 1..=4;

/// Where the profiles are kept: Postgres in the server, a stand-in in the tests.
pub trait ProfileStore: Send + Sync + 'static {
    /// Every saved profile of `character`, by profile.
    fn load(&self, character: CharacterId) -> BoxFuture<'_, Result<Vec<StoredProfile>, DbError>>;

    /// Stores `shortcuts` as `profile` of `character`, in place of what it held.
    fn save(
        &self,
        character: CharacterId,
        profile: i16,
        shortcuts: Vec<CharacterShortcut>,
    ) -> BoxFuture<'_, Result<(), ProfileError>>;

    /// Removes `profile` of `character`.
    fn remove(&self, character: CharacterId, profile: i16) -> BoxFuture<'_, Result<(), DbError>>;
}

impl ProfileStore for PgSkillBarProfiles {
    fn load(&self, character: CharacterId) -> BoxFuture<'_, Result<Vec<StoredProfile>, DbError>> {
        Box::pin(PgSkillBarProfiles::load(self, character))
    }

    fn save(
        &self,
        character: CharacterId,
        profile: i16,
        shortcuts: Vec<CharacterShortcut>,
    ) -> BoxFuture<'_, Result<(), ProfileError>> {
        Box::pin(
            async move { PgSkillBarProfiles::save(self, character, profile, &shortcuts).await },
        )
    }

    fn remove(&self, character: CharacterId, profile: i16) -> BoxFuture<'_, Result<(), DbError>> {
        Box::pin(PgSkillBarProfiles::remove(self, character, profile))
    }
}

/// The clan socket's skill bar desk.
pub struct SkillBarProfiles {
    store: Arc<dyn ProfileStore>,
    clock: Arc<dyn Clock>,
    /// The last allowed load of each character.
    loads: Mutex<HashMap<i64, LoadGate>>,
}

impl SkillBarProfiles {
    /// The desk over `store`, timing the loads with `clock`.
    pub fn new(store: Arc<dyn ProfileStore>, clock: Arc<dyn Clock>) -> Self {
        Self {
            store,
            clock,
            loads: Mutex::new(HashMap::new()),
        }
    }

    /// Whether `character` may load now; an allowed load starts its next wait and is returned, so that a load whose
    /// read fails can be taken back ([`Self::take_back`]).
    fn may_load(&self, character: i64) -> Option<AllowedLoad> {
        let at = self.clock.now();
        let mut loads = self.loads.lock().unwrap_or_else(PoisonError::into_inner);
        let gate = loads.entry(character).or_default();
        let before = *gate;
        gate.try_load(at).ok().map(|()| AllowedLoad { at, before })
    }

    /// Takes back `allowed` of `character`, a load that delivered nothing (social-desks-1): it does not count against
    /// the next one.
    fn take_back(&self, character: i64, allowed: AllowedLoad) {
        let mut loads = self.loads.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(gate) = loads.get_mut(&character) {
            gate.take_back(allowed.at, allowed.before);
        }
    }
}

/// A load the gate allowed: when, and the gate as it stood before it.
#[derive(Debug, Clone, Copy)]
struct AllowedLoad {
    at: Instant,
    before: LoadGate,
}

/// The stored profile number of `profile`; `None` outside [`PROFILES`].
fn stored_profile(profile: u8) -> Option<i16> {
    PROFILES.contains(&profile).then_some(i16::from(profile))
}

/// The stored rows of `shortcuts`: `None` for a bar or place outside the skill bar, one place twice, or more
/// shortcuts than the bar holds.
fn rows_of(shortcuts: &[SkillBarShortcut]) -> Option<Vec<CharacterShortcut>> {
    let mut rows: Vec<CharacterShortcut> = Vec::with_capacity(shortcuts.len());
    for s in shortcuts {
        let (bar, slot) = (i16::from(s.bar), i16::from(s.place));
        if !(0..SKILLBAR_BARS).contains(&bar) || !(0..SKILLBAR_SLOTS).contains(&slot) {
            return None;
        }
        if rows.iter().any(|row| row.bar == bar && row.slot == slot) {
            return None;
        }
        rows.push(CharacterShortcut {
            bar,
            slot,
            magic_id: s.skill,
        });
    }
    Some(rows)
}

/// A stored profile as the window gets it; a row outside the byte ranges (the table's checks forbid it) is left out.
fn profile_of(stored: StoredProfile) -> Option<SkillBarProfile> {
    let profile = u8::try_from(stored.profile).ok()?;
    let shortcuts = stored
        .shortcuts
        .into_iter()
        .filter_map(|row| {
            Some(SkillBarShortcut {
                bar: u8::try_from(row.bar).ok()?,
                place: u8::try_from(row.slot).ok()?,
                skill: row.magic_id,
            })
        })
        .collect();
    Some(SkillBarProfile { profile, shortcuts })
}

/// The window's refusal of a database failure, logged.
fn unavailable(error: &DbError) -> SkillBarRefusal {
    tracing::warn!(%error, "skill bar profile request of the clan socket failed");
    SkillBarRefusal::Unavailable
}

impl SkillBarDesk for SkillBarProfiles {
    fn load(&self, character: i64) -> BoxFuture<'_, Result<Vec<SkillBarProfile>, SkillBarRefusal>> {
        Box::pin(async move {
            let Some(allowed) = self.may_load(character) else {
                return Err(SkillBarRefusal::TooSoon);
            };
            match self.store.load(CharacterId(character)).await {
                Ok(stored) => Ok(stored.into_iter().filter_map(profile_of).collect()),
                Err(error) => {
                    // No profile was delivered, so the load did not happen (F 20690 counts loads).
                    self.take_back(character, allowed);
                    Err(unavailable(&error))
                }
            }
        })
    }

    fn save(
        &self,
        character: i64,
        profile: u8,
        shortcuts: Vec<SkillBarShortcut>,
    ) -> BoxFuture<'_, Result<(), SkillBarRefusal>> {
        Box::pin(async move {
            let (Some(profile), Some(rows)) = (stored_profile(profile), rows_of(&shortcuts)) else {
                return Err(SkillBarRefusal::OutOfRange);
            };
            match self.store.save(CharacterId(character), profile, rows).await {
                Ok(()) => Ok(()),
                Err(ProfileError::UnknownSkill) => Err(SkillBarRefusal::UnknownSkill),
                Err(ProfileError::Db(error)) => Err(unavailable(&error)),
            }
        })
    }

    fn remove(&self, character: i64, profile: u8) -> BoxFuture<'_, Result<(), SkillBarRefusal>> {
        Box::pin(async move {
            let profile = stored_profile(profile).ok_or(SkillBarRefusal::OutOfRange)?;
            self.store
                .remove(CharacterId(character), profile)
                .await
                .map_err(|error| unavailable(&error))
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures::future::BoxFuture;
    use ro_db::skillbar_profile::{ProfileError, StoredProfile};
    use ro_db::{CharacterShortcut, DbError};
    use ro_game::progression::skill_bar_profile::LOAD_INTERVAL;
    use ro_social::{SkillBarDesk, SkillBarProfile, SkillBarRefusal, SkillBarShortcut};
    use ro_util::{CharacterId, ManualClock};

    use super::{ProfileStore, SkillBarProfiles};

    /// The profiles in memory; a skill above [`UNKNOWN_FROM`] is one the build does not have.
    #[derive(Default)]
    struct Store {
        rows: Mutex<Vec<(i64, StoredProfile)>>,
        /// The database does not answer a read.
        reads_fail: AtomicBool,
    }

    const UNKNOWN_FROM: i32 = 900_000_000;

    impl ProfileStore for Store {
        fn load(
            &self,
            character: CharacterId,
        ) -> BoxFuture<'_, Result<Vec<StoredProfile>, DbError>> {
            if self.reads_fail.load(Ordering::SeqCst) {
                let error = DbError::Connect("the test database is down".to_owned());
                return Box::pin(async move { Err(error) });
            }
            let mut own: Vec<StoredProfile> = self
                .rows
                .lock()
                .unwrap()
                .iter()
                .filter(|(of, _)| *of == character.0)
                .map(|(_, p)| p.clone())
                .collect();
            own.sort_by_key(|p| p.profile);
            Box::pin(async move { Ok(own) })
        }

        fn save(
            &self,
            character: CharacterId,
            profile: i16,
            shortcuts: Vec<CharacterShortcut>,
        ) -> BoxFuture<'_, Result<(), ProfileError>> {
            let result = if shortcuts.iter().any(|s| s.magic_id >= UNKNOWN_FROM) {
                Err(ProfileError::UnknownSkill)
            } else {
                let mut rows = self.rows.lock().unwrap();
                rows.retain(|(of, p)| !(*of == character.0 && p.profile == profile));
                if !shortcuts.is_empty() {
                    rows.push((character.0, StoredProfile { profile, shortcuts }));
                }
                Ok(())
            };
            Box::pin(async move { result })
        }

        fn remove(
            &self,
            character: CharacterId,
            profile: i16,
        ) -> BoxFuture<'_, Result<(), DbError>> {
            self.rows
                .lock()
                .unwrap()
                .retain(|(of, p)| !(*of == character.0 && p.profile == profile));
            Box::pin(async move { Ok(()) })
        }
    }

    const ME: i64 = 4242;

    fn desk() -> (SkillBarProfiles, Arc<ManualClock>) {
        let (desk, _store, clock) = desk_and_store();
        (desk, clock)
    }

    fn desk_and_store() -> (SkillBarProfiles, Arc<Store>, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new(0));
        let store = Arc::new(Store::default());
        let desk = SkillBarProfiles::new(store.clone(), clock.clone());
        (desk, store, clock)
    }

    fn shortcut(bar: u8, place: u8, skill: i32) -> SkillBarShortcut {
        SkillBarShortcut { bar, place, skill }
    }

    /// F 20690: the load that applies a profile comes once in 10 minutes per character; another character's own
    /// wait is its own; save and delete have no wait.
    #[tokio::test]
    async fn a_load_comes_once_in_ten_minutes() {
        let (desk, clock) = desk();
        desk.save(ME, 2, vec![shortcut(0, 1, 101_001)])
            .await
            .unwrap();
        let saved = vec![SkillBarProfile {
            profile: 2,
            shortcuts: vec![shortcut(0, 1, 101_001)],
        }];
        assert_eq!(desk.load(ME).await, Ok(saved.clone()));
        clock.advance(LOAD_INTERVAL - Duration::from_secs(1));
        assert_eq!(desk.load(ME).await, Err(SkillBarRefusal::TooSoon));
        assert_eq!(desk.load(ME + 1).await, Ok(Vec::new()), "another character");
        desk.save(ME, 3, vec![shortcut(7, 9, 101_002)])
            .await
            .unwrap();
        desk.remove(ME, 3).await.unwrap();
        clock.advance(Duration::from_secs(1));
        assert_eq!(desk.load(ME).await, Ok(saved));
    }

    /// social-desks-1: a load whose read fails delivered no profile, so it does not count as the load of F 20690:
    /// the load right after the database is back is allowed, and that one starts the wait.
    #[tokio::test]
    async fn a_load_whose_read_fails_does_not_start_the_wait() {
        let (desk, store, clock) = desk_and_store();
        desk.save(ME, 2, vec![shortcut(0, 1, 101_001)])
            .await
            .unwrap();
        store.reads_fail.store(true, Ordering::SeqCst);
        assert_eq!(desk.load(ME).await, Err(SkillBarRefusal::Unavailable));
        store.reads_fail.store(false, Ordering::SeqCst);
        clock.advance(Duration::from_secs(1));
        let saved = vec![SkillBarProfile {
            profile: 2,
            shortcuts: vec![shortcut(0, 1, 101_001)],
        }];
        assert_eq!(desk.load(ME).await, Ok(saved), "the database is back");
        assert_eq!(
            desk.load(ME).await,
            Err(SkillBarRefusal::TooSoon),
            "vacuum guard: the delivered load starts the wait"
        );
    }

    /// The window's ranges: profile 1 to 4, 8 bars of 10 places, one shortcut per place; an unknown skill is refused
    /// by the store. A refused save changes nothing.
    #[tokio::test]
    async fn a_save_out_of_the_windows_ranges_is_refused() {
        let (desk, clock) = desk();
        let fine = vec![shortcut(7, 9, 101_001)];
        for (what, profile, shortcuts, refusal) in [
            ("profile 0", 0, fine.clone(), SkillBarRefusal::OutOfRange),
            ("profile 5", 5, fine.clone(), SkillBarRefusal::OutOfRange),
            (
                "bar 8",
                1,
                vec![shortcut(8, 0, 101_001)],
                SkillBarRefusal::OutOfRange,
            ),
            (
                "place 10",
                1,
                vec![shortcut(0, 10, 101_001)],
                SkillBarRefusal::OutOfRange,
            ),
            (
                "one place twice",
                1,
                vec![shortcut(0, 0, 101_001), shortcut(0, 0, 101_002)],
                SkillBarRefusal::OutOfRange,
            ),
            (
                "an unknown skill",
                1,
                vec![shortcut(0, 0, 900_000_001)],
                SkillBarRefusal::UnknownSkill,
            ),
        ] {
            assert_eq!(
                desk.save(ME, profile, shortcuts).await,
                Err(refusal),
                "{what}"
            );
        }
        assert_eq!(desk.remove(ME, 9).await, Err(SkillBarRefusal::OutOfRange));
        assert_eq!(desk.load(ME).await, Ok(Vec::new()), "nothing was stored");
        desk.save(ME, 1, fine.clone()).await.unwrap();
        clock.advance(LOAD_INTERVAL);
        assert_eq!(desk.load(ME).await.map(|p| p.len()), Ok(1), "vacuum guard");
    }
}
