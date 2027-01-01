//! The server side of the stat presets on the clan socket (`character-shortcuts` with `action` `stats`; K415 (3); RE
//! A3 and af8fe7df3, `docs/data/tables/character_stat_preset.md`). A save or a delete is rare and must last, so it
//! reaches the database when the window asks, never from the tick (K171), through `game.character_stat_preset`
//! (game 1011).
//!
//! The rules held here: a preset is 1 to 4 (the window's 1# to 4#, as the skill bar's profiles) and each value is at
//! least 0. The values are kept as the client sent them: the ordinary stat commit judges a preset when the player
//! applies it. No load limit is known for the presets, so none is kept.

use std::sync::Arc;

use futures::future::BoxFuture;
use ro_db::DbError;
use ro_db::stat_preset::{PgStatPresets, StoredPreset};
use ro_social::{PresetRefusal, PresetStats, StatPreset, StatPresetDesk};
use ro_util::CharacterId;

use crate::skill_bar_desk::PROFILES;

/// Where the presets are kept: Postgres in the server, a stand-in in the tests.
pub trait PresetStore: Send + Sync + 'static {
    /// Every saved preset of `character`, by preset.
    fn load(&self, character: CharacterId) -> BoxFuture<'_, Result<Vec<StoredPreset>, DbError>>;

    /// Stores `preset` for `character`, in place of what its preset held.
    fn save(
        &self,
        character: CharacterId,
        preset: StoredPreset,
    ) -> BoxFuture<'_, Result<(), DbError>>;

    /// Removes the preset `profile` of `character`.
    fn remove(&self, character: CharacterId, profile: i16) -> BoxFuture<'_, Result<(), DbError>>;
}

impl PresetStore for PgStatPresets {
    fn load(&self, character: CharacterId) -> BoxFuture<'_, Result<Vec<StoredPreset>, DbError>> {
        Box::pin(PgStatPresets::load(self, character))
    }

    fn save(
        &self,
        character: CharacterId,
        preset: StoredPreset,
    ) -> BoxFuture<'_, Result<(), DbError>> {
        Box::pin(PgStatPresets::save(self, character, preset))
    }

    fn remove(&self, character: CharacterId, profile: i16) -> BoxFuture<'_, Result<(), DbError>> {
        Box::pin(PgStatPresets::remove(self, character, profile))
    }
}

/// The clan socket's stat preset desk.
pub struct StatPresets {
    store: Arc<dyn PresetStore>,
}

impl StatPresets {
    /// The desk over `store`.
    pub fn new(store: Arc<dyn PresetStore>) -> Self {
        Self { store }
    }
}

/// The stored preset number of `profile`; `None` outside [`PROFILES`].
fn stored_profile(profile: u8) -> Option<i16> {
    PROFILES.contains(&profile).then_some(i16::from(profile))
}

/// The stored row of `preset`; `None` for a preset outside [`PROFILES`] or a value below 0.
fn row_of(preset: StatPreset) -> Option<StoredPreset> {
    let s = preset.stats;
    let values = [
        s.strength,
        s.stamina,
        s.dexterity,
        s.charisma,
        s.intelligence,
    ];
    if values.iter().any(|value| *value < 0) {
        return None;
    }
    Some(StoredPreset {
        profile: stored_profile(preset.profile)?,
        strength: s.strength,
        stamina: s.stamina,
        dexterity: s.dexterity,
        charisma: s.charisma,
        intelligence: s.intelligence,
    })
}

/// A stored preset as the window gets it; a row outside the byte range (the table's check forbids it) is left out.
fn preset_of(stored: StoredPreset) -> Option<StatPreset> {
    Some(StatPreset {
        profile: u8::try_from(stored.profile).ok()?,
        stats: PresetStats {
            strength: stored.strength,
            stamina: stored.stamina,
            dexterity: stored.dexterity,
            charisma: stored.charisma,
            intelligence: stored.intelligence,
        },
    })
}

/// The window's refusal of a database failure, logged.
fn unavailable(error: &DbError) -> PresetRefusal {
    tracing::warn!(%error, "stat preset request of the clan socket failed");
    PresetRefusal::Unavailable
}

impl StatPresetDesk for StatPresets {
    fn load(&self, character: i64) -> BoxFuture<'_, Result<Vec<StatPreset>, PresetRefusal>> {
        Box::pin(async move {
            match self.store.load(CharacterId(character)).await {
                Ok(stored) => Ok(stored.into_iter().filter_map(preset_of).collect()),
                Err(error) => Err(unavailable(&error)),
            }
        })
    }

    fn save(&self, character: i64, preset: StatPreset) -> BoxFuture<'_, Result<(), PresetRefusal>> {
        Box::pin(async move {
            let row = row_of(preset).ok_or(PresetRefusal::OutOfRange)?;
            self.store
                .save(CharacterId(character), row)
                .await
                .map_err(|error| unavailable(&error))
        })
    }

    fn remove(&self, character: i64, profile: u8) -> BoxFuture<'_, Result<(), PresetRefusal>> {
        Box::pin(async move {
            let profile = stored_profile(profile).ok_or(PresetRefusal::OutOfRange)?;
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

    use std::sync::{Arc, Mutex};

    use futures::future::BoxFuture;
    use ro_db::DbError;
    use ro_db::stat_preset::StoredPreset;
    use ro_social::{PresetRefusal, PresetStats, StatPreset, StatPresetDesk};
    use ro_util::CharacterId;

    use super::{PresetStore, StatPresets};

    /// The presets in memory.
    #[derive(Default)]
    struct Store {
        rows: Mutex<Vec<(i64, StoredPreset)>>,
    }

    impl PresetStore for Store {
        fn load(
            &self,
            character: CharacterId,
        ) -> BoxFuture<'_, Result<Vec<StoredPreset>, DbError>> {
            let mut own: Vec<StoredPreset> = self
                .rows
                .lock()
                .unwrap()
                .iter()
                .filter(|(of, _)| *of == character.0)
                .map(|(_, p)| *p)
                .collect();
            own.sort_by_key(|p| p.profile);
            Box::pin(async move { Ok(own) })
        }

        fn save(
            &self,
            character: CharacterId,
            preset: StoredPreset,
        ) -> BoxFuture<'_, Result<(), DbError>> {
            {
                let mut rows = self.rows.lock().unwrap();
                rows.retain(|(of, p)| !(*of == character.0 && p.profile == preset.profile));
                rows.push((character.0, preset));
            }
            Box::pin(async move { Ok(()) })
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

    const STATS: PresetStats = PresetStats {
        strength: 150,
        stamina: 60,
        dexterity: 45,
        charisma: 0,
        intelligence: 20,
    };

    fn preset(profile: u8, strength: i16) -> StatPreset {
        StatPreset {
            profile,
            stats: PresetStats { strength, ..STATS },
        }
    }

    fn desk() -> StatPresets {
        StatPresets::new(Arc::new(Store::default()))
    }

    /// A save stores or replaces a preset of the character, a load lists them by preset (another character's are its
    /// own), a delete takes one away; loads have no wait.
    #[tokio::test]
    async fn presets_are_saved_listed_and_removed() {
        let desk = desk();
        assert_eq!(
            desk.load(ME).await,
            Ok(Vec::new()),
            "vacuum guard: none yet"
        );
        desk.save(ME, preset(3, 150)).await.unwrap();
        desk.save(ME, preset(1, 90)).await.unwrap();
        desk.save(ME, preset(3, 155)).await.unwrap();
        assert_eq!(desk.load(ME).await, Ok(vec![preset(1, 90), preset(3, 155)]));
        assert_eq!(
            desk.load(ME).await.map(|p| p.len()),
            Ok(2),
            "a second load at once"
        );
        assert_eq!(desk.load(ME + 1).await, Ok(Vec::new()), "another character");
        desk.remove(ME, 1).await.unwrap();
        desk.remove(ME, 2).await.unwrap();
        assert_eq!(desk.load(ME).await, Ok(vec![preset(3, 155)]));
    }

    /// The window's ranges: preset 1 to 4, each value at least 0. A refused request changes nothing.
    #[tokio::test]
    async fn a_preset_out_of_the_windows_ranges_is_refused() {
        let desk = desk();
        for (what, asked) in [
            ("preset 0", preset(0, 1)),
            ("preset 5", preset(5, 1)),
            ("a value below 0", preset(2, -1)),
        ] {
            assert_eq!(
                desk.save(ME, asked).await,
                Err(PresetRefusal::OutOfRange),
                "{what}"
            );
        }
        assert_eq!(desk.remove(ME, 9).await, Err(PresetRefusal::OutOfRange));
        assert_eq!(desk.load(ME).await, Ok(Vec::new()), "nothing was stored");
        desk.save(ME, preset(4, 0)).await.unwrap();
        assert_eq!(desk.load(ME).await, Ok(vec![preset(4, 0)]), "vacuum guard");
    }
}
