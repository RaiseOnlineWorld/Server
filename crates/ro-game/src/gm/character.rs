//! A GM's change of a character (plan Phase 3 Task 32): the level, the class, the nation, the race,
//! a free stat or skill reset, a kill and a forced damage. The admin API and the GM panel build the
//! same [`CharacterChange`]; the instance of the character carries it out in its apply phase
//! (`instance::gm_orders`).
//!
//! **The level** (`level`, `Server_GmChangeLevel.NewLevel`) is 1 to `LevelCap` (K139). The counter
//! restarts at 0 and the points land on Task 27's formulas of the new level as a full reset leaves
//! them (the class's base stats and `free_stat_points`, the skill categories cleared and
//! `free_skill_points`, the skill bar emptied): HDKO's `level` command (`LevelChange`,
//! `AllPointChange`, `AllSkillPointChange`; `hdko/docs/server/GMCommands.md` §3.2), guessed (HDKO)
//! and registered. As HDKO, a character wearing an item that asks for a base stat is refused (the
//! stat reset's gate 1, `fpl` §3.1). The awake level (`NewAwakeLevel`) is not served (R-PROTO-1).
//!
//! **Class, nation and race** (`Server_GmChangeClass`, `…Nation`, `…Race`; K163, K165) take the
//! catalog enums (`EPlayerClass`, `Nation`, `ClassRace`). A character's race fixes its nation and
//! class: its `(race, nation, class)` is a `content.class_start` row, which the database enforces
//! (`docs/data/tables/class_start.md` §3). So, as the user decided (K165):
//! - a **class** change takes the row of the character's nation with the new class, of the race of
//!   the same sex (the race follows the class);
//! - a **race** change takes the race's row (the class follows the race); a race of the other
//!   nation is refused, since it would move one character to the other nation (K163: a nation
//!   change is the whole account's);
//! - a **nation** change moves the account and every one of its characters to a valid
//!   counterpart (K163); a character without one refuses the whole change. Which row is the
//!   counterpart is ours (guessed, registered; K163 asks only for a valid one, K165 covers the
//!   class and race changes): the row of the new nation with the same class family, of the same
//!   sex.
//!
//! The sex of a race is its `ClassRace` name and the creation rules' `gender`
//! (`data/character-creation-rules.json`, `legalCombos`). Every class family has a race of each
//! sex in both nations in the real table (the 16 rows, tested in `tests/gm_phase3.rs`), so the
//! fallback for a
//! content without one, the lowest race of the family, never applies to it (guessed, registered).
//! The appearance values stay (guessed, registered).
//! The database is written first, in one transaction (`World::change_identity`); only then does the
//! character's instance apply the identity, recompute the stats, resync the character as `blk2`
//! R-14 notes (its self state s2c 0x03/0x01 and its inventory s2c 0x31/0x01 again, mechanism,
//! guessed) and, for a new class, send `ClassChangeClinet(NewClass)` and `ChangePlayerClass(Class)`
//! on its pawn.
//!
//! **Reset** (`Server_GmResetPlayerStatSkill(bIsStat)`) is Task 27's stat or skill reset without
//! the payment (a GM's action).
//!
//! **Force damage** (`Server_UpdateForceDamageGMEvent(TargetUserName, nDamage)`, "the damage forced
//! on the target", meaning from the name, registered): one HP change of `−nDamage` with no source
//! through Task 24's HP-change body; the GM's client hears `Client_GMForceDamageEvent`.

use ro_content::{ClassStart, Content, Nation, PlayerClass, Race};
use ro_db::RaceMapping;
use ro_protocol::FString;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;

use super::GmError;
use crate::player::Player;

/// What a GM changes on a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterChange {
    /// The level (1 to `LevelCap`).
    Level(i32),
    /// The class.
    Class(PlayerClass),
    /// The nation.
    Nation(Nation),
    /// The race.
    Race(Race),
    /// A free stat reset (`true`) or skill reset (`false`).
    ResetPoints {
        /// Reset the stat points; otherwise the skill points.
        stats: bool,
    },
    /// The character dies (Task 26's death funnel, no killer).
    Kill,
    /// One HP change of `−damage` with no source (Task 24's HP-change body), `damage` at least 0.
    ForceDamage(i32),
    /// The premiums of the character's account (Phase 4 Task 14, [`super::premium`]).
    Premium(super::PremiumOrder),
    /// The player has to solve a captcha of this kind (Phase 8 Task 20, [`crate::captcha`]).
    Captcha(ro_protocol::enums::ECaptchaType),
    /// Development only: `repeat` sends of `call` to the GM's own client (K278, [`super::debug_call`]).
    DebugCall {
        /// The call and its parameters.
        call: super::DebugCall,
        /// How many times it is sent.
        repeat: u8,
    },
    /// The character's quests (Phase 5 Task 17, [`super::QuestOrder`]).
    Quests(super::QuestOrder),
    /// The attack added to the character's hits in memory until it leaves, `0` none (Phase 8 Task 22c,
    /// [`super::target`]): at least 0.
    AddAttackDamage(i32),
    /// The engine's cheat move on the own pawn of a full GM (Phase 8 Task 21).
    CheatMove(CheatMove),
    /// P11-024: experience, battle points or action points of the panel's reward buttons ([`super::reward`]).
    Reward(super::Reward),
}

/// The engine's cheat moves of a character (`ACharacter::ClientCheatFly`, `ClientCheatGhost`,
/// `ClientCheatWalk`, UE 5.8 `Character.cpp`): the owning client flies, flies without collision, or walks
/// with collision again. The server only sends them; the GM's moves are never pulled back (K131).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheatMove {
    /// `ClientCheatFly`: the flying movement mode.
    Fly,
    /// `ClientCheatGhost`: flying, without collision.
    Ghost,
    /// `ClientCheatWalk`: walking, with collision again.
    Walk,
}

impl CheatMove {
    /// The three.
    pub const ALL: [Self; 3] = [Self::Fly, Self::Ghost, Self::Walk];

    /// The mode's name, as the admin command takes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fly => "fly",
            Self::Ghost => "ghost",
            Self::Walk => "walk",
        }
    }

    /// The mode named `text` (`fly`, `ghost`, `walk`).
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.name() == text)
    }

    /// The RPC that carries it.
    pub const fn rpc(self) -> &'static str {
        match self {
            Self::Fly => pawn::ClientCheatFlyParams::NAME,
            Self::Ghost => pawn::ClientCheatGhostParams::NAME,
            Self::Walk => pawn::ClientCheatWalkParams::NAME,
        }
    }
}

impl CharacterChange {
    /// The change's name, for the logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Level(_) => "level",
            Self::Class(_) => "class",
            Self::Nation(_) => "nation",
            Self::Race(_) => "race",
            Self::ResetPoints { stats: true } => "stat_reset",
            Self::ResetPoints { stats: false } => "skill_reset",
            Self::Kill => "kill",
            Self::ForceDamage(_) => "force_damage",
            Self::Premium(order) => order.name(),
            Self::Captcha(_) => "captcha",
            Self::DebugCall { .. } => "debug_call",
            Self::Quests(order) => order.name(),
            Self::AddAttackDamage(_) => "add_attack_damage",
            Self::CheatMove(_) => "cheat_move",
            Self::Reward(reward) => reward.name(),
        }
    }

    /// The bounds both carriers share: a level from 1 (its upper bound, `LevelCap`, is the
    /// instance's content), a damage of at least 0, a playable nation.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`].
    pub fn check(self) -> Result<(), GmError> {
        match self {
            Self::Level(level) if level < 1 => Err(GmError::OutOfRange("level")),
            Self::ForceDamage(damage) | Self::AddAttackDamage(damage) if damage < 0 => {
                Err(GmError::OutOfRange("damage"))
            }
            Self::Premium(order) => order.check(),
            Self::Captcha(kind) if crate::captcha::kind(u8::from(kind)).is_none() => {
                Err(GmError::OutOfRange("captcha kind"))
            }
            Self::Nation(nation) if !is_playable(nation) => Err(GmError::OutOfRange("nation")),
            Self::DebugCall { repeat, .. } => super::debug_call::check_repeat(repeat),
            Self::Reward(reward) => reward.check(),
            _ => Ok(()),
        }
    }
}

/// Whether a character may belong to `nation`: Karus or Elmorad (`Nation` 1, 2; `ALL` and `NONE`
/// are no character's nation).
pub fn is_playable(nation: Nation) -> bool {
    matches!(nation, Nation::Karus | Nation::Elmorad)
}

/// The class `raw` names (`Server_GmChangeClass.ClassIndex`, `i32`): a value of `EPlayerClass`
/// other than its two bounds (enum-review 1b: the class parameter is the character's class id,
/// the same space as `ClassChangeClinet.NewClass`).
///
/// # Errors
/// [`GmError::OutOfRange`] for any other value.
pub fn class(raw: i32) -> Result<PlayerClass, GmError> {
    u8::try_from(raw)
        .ok()
        .and_then(|v| PlayerClass::try_from(v).ok())
        .filter(|c| *c != PlayerClass::PlayerClassMax)
        .ok_or(GmError::OutOfRange("class"))
}

/// The race `raw` names (`Server_GmChangeRace.RaceIndex`, `i32`): a value of `ClassRace`.
///
/// # Errors
/// [`GmError::OutOfRange`] for any other value.
pub fn race(raw: i32) -> Result<Race, GmError> {
    u8::try_from(raw)
        .ok()
        .and_then(|v| Race::try_from(v).ok())
        .ok_or(GmError::OutOfRange("race"))
}

/// The two class records of `player`'s class change on its own pawn: `ClassChangeClinet(NewClass)`
/// (`MMO_Native_Player`) and `ChangePlayerClass(Class)` (`MMOCharacter_C`), both the class as it is
/// now (their meaning is read from the names, registered).
pub fn class_records(
    player: &Player,
) -> (pawn::ClassChangeClinetParams, pawn::ChangePlayerClassParams) {
    (
        pawn::ClassChangeClinetParams {
            new_class: Some(player.class),
        },
        pawn::ChangePlayerClassParams {
            class: Some(u8::from(player.class)),
        },
    )
}

/// `Client_GMForceDamageEvent(TargetUserName, nDamage)` on the GM's `SocialSystemComponent`: the
/// target's name and the damage as the GM asked (meanings from the names, registered).
pub fn force_damage_event(target: &str, damage: i32) -> social::ClientGmForceDamageEventParams {
    social::ClientGmForceDamageEventParams {
        target_user_name: Some(FString::new(target)),
        n_damage: Some(damage),
    }
}

/// A character's identity: the `(race, nation, class)` of a `content.class_start` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// The nation.
    pub nation: Nation,
    /// The race.
    pub race: Race,
    /// The class.
    pub class: PlayerClass,
}

/// Why an identity change was refused before the database was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityRefusal {
    /// The result is no `content.class_start` row.
    NotCreatable,
}

/// Whether `race` is a female race: its `ClassRace` name and the creation rules' `gender`
/// (`data/character-creation-rules.json`, `legalCombos`; `Human_Warrior_Barbar` is a male race).
/// `None` for the bounds of the enum.
pub fn is_female(race: Race) -> Option<bool> {
    match race {
        Race::HumanWarriorFemale
        | Race::HumanRogueFemale
        | Race::HumanMageFemale
        | Race::HumanPriestFemale
        | Race::OrcMageFemale
        | Race::OrcPriestFemale
        | Race::OrcRogueFemale
        | Race::OrcWarriorFemale => Some(true),
        Race::HumanWarriorMale
        | Race::HumanWarriorBarbar
        | Race::HumanRogueMale
        | Race::HumanMageMale
        | Race::HumanPriestMale
        | Race::OrcWarriorMale
        | Race::OrcRogueMale
        | Race::OrcPriestMale
        | Race::OrcMageMale => Some(false),
        Race::ClassRaceMax => None,
    }
}

/// The row among `candidates` that keeps the sex of `race`; the lowest race when none does.
fn same_sex<'a>(
    race: Race,
    candidates: impl Iterator<Item = &'a ClassStart>,
) -> Option<&'a ClassStart> {
    let mut candidates: Vec<&ClassStart> = candidates.collect();
    candidates.sort_by_key(|row| u8::from(row.race));
    let sex = is_female(race);
    candidates
        .iter()
        .find(|row| sex.is_some() && is_female(row.race) == sex)
        .or_else(|| candidates.first())
        .copied()
}

/// The identity a class change of `current` to `class` makes: the row of the same nation with that
/// class, of the race of the same sex.
///
/// # Errors
/// [`IdentityRefusal::NotCreatable`] when the nation has no row with the class.
pub fn plan_class(
    content: &Content,
    current: Identity,
    class: PlayerClass,
) -> Result<Identity, IdentityRefusal> {
    if current.class == class {
        return Ok(current);
    }
    same_sex(
        current.race,
        content
            .classes
            .starts()
            .filter(|row| row.nation == current.nation && row.class == class),
    )
    .map(|row| Identity {
        nation: row.nation,
        race: row.race,
        class: row.class,
    })
    .ok_or(IdentityRefusal::NotCreatable)
}

/// The identity a race change of `current` to `race` makes: the race's row, which must be of the
/// same nation.
///
/// # Errors
/// [`IdentityRefusal::NotCreatable`] when the race has no row of the character's nation.
pub fn plan_race(
    content: &Content,
    current: Identity,
    race: Race,
) -> Result<Identity, IdentityRefusal> {
    content
        .classes
        .starts()
        .find(|row| row.race == race && row.nation == current.nation)
        .map(|row| Identity {
            nation: row.nation,
            race: row.race,
            class: row.class,
        })
        .ok_or(IdentityRefusal::NotCreatable)
}

/// The counterpart in `to` of every row of the nation `from` (K163): the row of the same class
/// family, of the race of the same sex. A row without a counterpart has no entry.
pub fn nation_mapping(content: &Content, from: Nation, to: Nation) -> Vec<RaceMapping> {
    content
        .classes
        .starts()
        .filter(|row| row.nation == from)
        .filter_map(|row| {
            let counterpart = same_sex(
                row.race,
                content.classes.starts().filter(|other| {
                    other.nation == to && other.character_class == row.character_class
                }),
            )?;
            Some(RaceMapping {
                from: i32::from(u8::from(row.race)),
                race: i32::from(u8::from(counterpart.race)),
                class: i32::from(u8::from(counterpart.class)),
            })
        })
        .collect()
}

/// Whether the stat recalc has a row for `player` with `class` and `race` (tried on a copy).
pub fn recalc_allows(player: &Player, content: &Content, class: PlayerClass, race: Race) -> bool {
    let mut trial = player.clone();
    trial.class = class;
    trial.race = race;
    // Any time will do: the expired gear changes the values, not whether a row exists.
    trial.refresh_stats(content, 0).is_ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_class_is_a_value_of_the_class_enum() {
        assert_eq!(class(106), Ok(PlayerClass::Warlord));
        assert_eq!(class(212), Ok(PlayerClass::ProteanPaladin));
        for bad in [0, 113, 255, 256, -1, i32::MAX] {
            assert_eq!(class(bad), Err(GmError::OutOfRange("class")), "{bad}");
        }
    }

    #[test]
    fn a_race_is_a_value_of_the_race_enum() {
        assert_eq!(race(1), Ok(Race::HumanWarriorMale));
        assert_eq!(race(-1), Err(GmError::OutOfRange("race")));
        assert_eq!(race(1000), Err(GmError::OutOfRange("race")));
    }

    #[test]
    fn a_change_outside_its_bounds_is_refused() {
        assert_eq!(
            CharacterChange::Level(0).check(),
            Err(GmError::OutOfRange("level"))
        );
        assert_eq!(
            CharacterChange::ForceDamage(-5).check(),
            Err(GmError::OutOfRange("damage"))
        );
        assert_eq!(
            CharacterChange::Nation(Nation::None).check(),
            Err(GmError::OutOfRange("nation"))
        );
        assert_eq!(CharacterChange::Nation(Nation::Elmorad).check(), Ok(()));
        assert_eq!(CharacterChange::Level(85).check(), Ok(()));
        assert_eq!(
            CharacterChange::AddAttackDamage(-1).check(),
            Err(GmError::OutOfRange("damage"))
        );
        assert_eq!(CharacterChange::AddAttackDamage(0).check(), Ok(()));
    }

    #[test]
    fn a_cheat_move_is_named_by_its_mode() {
        assert_eq!(CheatMove::parse("fly"), Some(CheatMove::Fly));
        assert_eq!(CheatMove::parse("ghost"), Some(CheatMove::Ghost));
        assert_eq!(CheatMove::parse("walk"), Some(CheatMove::Walk));
        assert_eq!(CheatMove::parse("Fly"), None);
        assert_eq!(CheatMove::parse(""), None);
        assert_eq!(CheatMove::Ghost.rpc(), "ClientCheatGhost");
    }
}
