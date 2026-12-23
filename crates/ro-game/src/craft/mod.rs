//! The professions (plan Phase 4 Task 32; `docs/phase-4/re-professions-server.md`): the character's
//! experience and cooldowns ([`Professions`]), the craft ([`exchange`]), the dismantling
//! ([`dismantle`]) and their records ([`wire`]). The server bodies are in the client binary, so the
//! checks, their order and their codes are the official ones; what is not is in
//! `docs/phase-3/guessed-values.md` (rows "P4 T32").
//!
//! | Request | Does | Answer |
//! |---|---|---|
//! | `Server_CraftingStart` | notes the time | `Client_CraftingProcessStatusChange(true)` |
//! | `Server_CraftingCancel` | forgets it | `Client_CraftingProcessStatusChange(false)` |
//! | `Server_RunCraftingExchange` | materials and gold become the rewards | `Client_CraftExchangeResult`, with the cooldown and the experience before it |
//! | `Server_CraftingXPManupulation` | a full GM changes its own experience | `Client_CraftSytemXp` |
//! | `Server_RunDismantle` | an item becomes a reward | `Client_DismantleResult` |
//! | `Server_PossesFishSlot` | the player fishes in an area ([`fishing`]) | `Client_PossesFishMessage`, then `Client_WacthFish` for every bite and pull |
//! | `Server_PossesObject` | nothing: gathering is switched off (G-P4-112) | `Client_ObjectEventLogMessage` with the body's "system is disabled" |
//!
//! **One transaction.** A craft and a dismantling are one Exchange each ([`crate::item::txn`]). The start
//! is used up when the Exchange starts, so a request repeated before the commit finds none. The experience
//! changes in memory after the commit. **The cooldown is set when the Exchange starts** and taken back when
//! it is refused: when its outcome is unknown the player's last save still carries the cooldown, and never
//! a craft without one. Both are written by the character save ([`Professions::to_save`]).

mod bonus;
pub mod dismantle;
pub mod exchange;
pub mod fishing;
pub mod wire;

use jiff::Timestamp;
use ro_db::CharacterProfession;
use ro_protocol::enums::CraftSytemType;

/// The entries of `PlayerCraftArray`: every `CraftSytemType` below `MaxCraft`.
const PROFESSIONS: usize = CraftSytemType::MaxCraft as usize;

/// One profession of the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Profession {
    /// `cXP`, not negative.
    pub experience: i64,
    /// `TimeDuration`: when the crafting cooldown ends.
    pub cooldown_ends_at: Option<Timestamp>,
}

/// The professions of a character (`PlayerCraftArray`) and its running craft.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Professions {
    rows: [Profession; PROFESSIONS],
    /// Whether a save has something to write; it stays set, so a save that fails loses nothing.
    changed: bool,
    /// When the craft started, Unix seconds (the component's `+0xE8`); in memory only.
    started_at: Option<i64>,
}

impl Professions {
    /// The stored professions; a row of no profession is dropped with a warning.
    pub fn from_stored(stored: &[CharacterProfession]) -> Self {
        let mut professions = Self::default();
        for row in stored {
            let place = usize::try_from(row.crafting_type)
                .ok()
                .and_then(|index| professions.rows.get_mut(index));
            match place {
                Some(place) => {
                    *place = Profession {
                        experience: row.experience.max(0),
                        cooldown_ends_at: row.cooldown_ends_at,
                    };
                }
                None => tracing::warn!(
                    crafting_type = row.crafting_type,
                    "stored profession outside the profession list dropped"
                ),
            }
        }
        professions
    }

    /// The rows a save writes; `None` while nothing changed since the entry. A profession without
    /// experience and cooldown has no row.
    pub fn to_save(&self) -> Option<Vec<CharacterProfession>> {
        self.changed.then(|| {
            (0_i16..)
                .zip(&self.rows)
                .filter(|(_, row)| **row != Profession::default())
                .map(|(crafting_type, row)| CharacterProfession {
                    crafting_type,
                    experience: row.experience,
                    cooldown_ends_at: row.cooldown_ends_at,
                })
                .collect()
        })
    }

    /// The profession `kind`; `None` for `MaxCraft`, which is none.
    pub fn get(&self, kind: CraftSytemType) -> Option<&Profession> {
        self.rows.get(usize::from(u8::from(kind)))
    }

    /// The professions with their kinds, in order.
    pub fn iter(&self) -> impl Iterator<Item = (CraftSytemType, &Profession)> {
        (0_u8..)
            .zip(&self.rows)
            .filter_map(|(value, row)| Some((CraftSytemType::try_from(value).ok()?, row)))
    }

    fn row(&mut self, kind: CraftSytemType) -> Option<&mut Profession> {
        let row = self.rows.get_mut(usize::from(u8::from(kind)))?;
        self.changed = true;
        Some(row)
    }

    /// Sets the experience of `kind` (not below 0); the experience it has then.
    pub fn set_experience(&mut self, kind: CraftSytemType, experience: i64) -> Option<i64> {
        let row = self.row(kind)?;
        row.experience = experience.max(0);
        Some(row.experience)
    }

    /// Changes the experience of `kind` by `change`, not below 0 (`0x145785540`, `0x145785600`); the
    /// experience it has then.
    pub fn change_experience(&mut self, kind: CraftSytemType, change: i64) -> Option<i64> {
        let held = self.get(kind)?.experience;
        self.set_experience(kind, held.saturating_add(change))
    }

    /// Sets the end of the cooldown of `kind`; the end it had.
    pub fn set_cooldown(
        &mut self,
        kind: CraftSytemType,
        ends_at: Option<Timestamp>,
    ) -> Option<Timestamp> {
        let row = self.row(kind)?;
        std::mem::replace(&mut row.cooldown_ends_at, ends_at)
    }

    /// When the running craft started, Unix seconds.
    pub fn started_at(&self) -> Option<i64> {
        self.started_at
    }

    /// The craft starts now, ends or is cancelled.
    pub fn set_started_at(&mut self, started_at: Option<i64>) {
        self.started_at = started_at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALCHEMY: CraftSytemType = CraftSytemType::Alchemy;

    #[test]
    fn stored_professions_come_back_and_are_saved_only_after_a_change() {
        let at = Timestamp::from_second(1_800_000_000).unwrap();
        let row = |crafting_type, experience, cooldown_ends_at| CharacterProfession {
            crafting_type,
            experience,
            cooldown_ends_at,
        };
        let stored = [row(8, 120, Some(at)), row(19, 5, None), row(-1, 5, None)];
        let mut professions = Professions::from_stored(&stored);
        assert_eq!(professions.iter().count(), 19);
        assert_eq!(professions.to_save(), None);
        assert_eq!(professions.change_experience(ALCHEMY, 30), Some(150));
        assert_eq!(professions.to_save(), Some(vec![row(8, 150, Some(at))]));
        assert_eq!(professions.set_cooldown(ALCHEMY, None), Some(at));
        assert_eq!(professions.to_save(), Some(vec![row(8, 150, None)]));
    }

    #[test]
    fn experience_stays_between_zero_and_its_type() {
        let mut professions = Professions::default();
        assert_eq!(professions.change_experience(ALCHEMY, -5), Some(0));
        assert_eq!(professions.set_experience(ALCHEMY, -5), Some(0));
        professions.set_experience(ALCHEMY, i64::MAX);
        assert_eq!(professions.change_experience(ALCHEMY, 1), Some(i64::MAX));
        assert_eq!(
            professions.change_experience(CraftSytemType::MaxCraft, 1),
            None
        );
        let mut untouched = Professions::default();
        assert_eq!(untouched.set_experience(CraftSytemType::MaxCraft, 5), None);
        assert_eq!(untouched.to_save(), None, "no profession, nothing to save");
    }
}
