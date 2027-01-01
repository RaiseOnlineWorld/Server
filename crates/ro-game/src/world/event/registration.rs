//! Who may register for an event (Phase 7 Task 14), and the one place a character can be registered at.

use std::collections::BTreeMap;

use ro_content::CharacterClass;
use ro_content::event::config::{EventConfig, PartyRule, TeamWarConfig};
use ro_content::event::definition::{EventDefinition, EventModuleKind};
use ro_protocol::enums::ESquadPlayerRole;
use ro_util::{CharacterId, ZoneId};

use super::director::RunTicket;
use crate::event::registration::PlayerFacts;

/// The most players of a squad request (`squad_game_find_match`, 1 to 4).
pub const SQUAD_MAXIMUM: usize = 4;

/// Where a character is registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registered {
    /// For an occurrence of an event.
    Event(RunTicket),
    /// In the group pool of a dungeon.
    DungeonPool {
        /// The dungeon.
        zone: ZoneId,
        /// `EDungeonDifficulty`.
        difficulty: u8,
    },
}

/// Every registered character of the server: one place each, over all events and pools. The instances ask
/// it before a trade or a duel.
#[derive(Debug, Default)]
pub struct RegistrationBook {
    places: BTreeMap<CharacterId, Registered>,
}

impl RegistrationBook {
    /// Registers all of `characters` at `place`, or nobody.
    ///
    /// # Errors
    /// The first character that is registered already, wherever that is, also at `place` itself.
    pub fn register(
        &mut self,
        characters: &[CharacterId],
        place: Registered,
    ) -> Result<(), CharacterId> {
        if let Some(taken) = characters.iter().find(|c| self.places.contains_key(*c)) {
            return Err(*taken);
        }
        self.places
            .extend(characters.iter().map(|character| (*character, place)));
        Ok(())
    }

    /// Where the character is registered.
    pub fn place_of(&self, character: CharacterId) -> Option<Registered> {
        self.places.get(&character).copied()
    }

    /// Takes the character out and says where it was registered.
    pub fn release(&mut self, character: CharacterId) -> Option<Registered> {
        self.places.remove(&character)
    }

    /// Takes everybody out of `place`: its event started, ended or was called off.
    pub fn clear(&mut self, place: Registered) {
        self.places.retain(|_, registered| *registered != place);
    }
}

/// What keeps a character from registering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupied {
    /// It is in a room.
    Room,
    /// It fights a duel.
    Duel,
    /// It trades.
    Trade,
    /// It is registered already.
    Registered,
    /// It changes the zone or leaves the game.
    Moving,
}

/// A character that wants to register, as its instance knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applicant {
    /// The character.
    pub character: CharacterId,
    /// Its class.
    pub class: CharacterClass,
    /// Its level.
    pub level: u32,
    /// Its battle points (`loyalty`).
    pub battle_points: i64,
    /// Its gear score.
    pub gear_score: u32,
    /// The running premiums of its account (`EPremiumType`).
    pub premiums: Vec<u8>,
    /// It is barred from this occurrence ([`super::leave_ban`]).
    pub is_barred: bool,
    /// What it is doing.
    pub occupied: Option<Occupied>,
    /// It owns a mount it may ride now.
    pub has_mount: bool,
    /// A punishment forbids it to attack now (`AttackAndSkillPunishment`, or one that contains it).
    pub is_attack_restricted: bool,
}

impl Applicant {
    /// `character` as its instance's `facts` describe it; `is_barred` = the database bars it from the event. A
    /// player waiting for a dungeon group counts as registered elsewhere.
    pub fn of(character: CharacterId, facts: &PlayerFacts, is_barred: bool) -> Self {
        Self {
            character,
            class: facts.class,
            level: facts.level,
            battle_points: facts.battle_points,
            gear_score: facts.gear_score,
            premiums: facts.premiums.clone(),
            is_barred,
            occupied: facts
                .occupied
                .or(facts.is_in_pool.then_some(Occupied::Registered)),
            has_mount: facts.has_mount,
            is_attack_restricted: facts.is_attack_restricted,
        }
    }
}

/// Why nobody of a request is registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationRefusal {
    /// The registration is not open.
    #[error("the registration is not open")]
    Closed,
    /// One character does not meet the rules.
    #[error("character {}: {why}", .character.0)]
    Member {
        /// The character.
        character: CharacterId,
        /// Why.
        why: MemberRefusal,
    },
    /// The event wants a party of other classes.
    #[error("the classes of the party do not fit the event")]
    Classes,
}

/// What a character lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MemberRefusal {
    /// It left the event too often.
    #[error("barred")]
    Barred,
    /// It does something else.
    #[error("busy")]
    Occupied(Occupied),
    /// Outside the levels of the event.
    #[error("wrong level")]
    Level,
    /// Too few battle points.
    #[error("too few battle points")]
    BattlePoints,
    /// Too low a gear score.
    #[error("gear score too low")]
    GearScore,
    /// None of the premiums the event wants.
    #[error("no premium the event accepts")]
    Premium,
    /// The mount race wants a mount of its own (official guide F 16917).
    #[error("no mount")]
    NoMount,
    /// A punishment forbids it to attack, and the event refuses such a player (PN 2.0.9).
    #[error("attack restricted")]
    AttackRestricted,
}

/// Checks a player or a party for an event. `team` holds the settings of a team war; the other modules
/// have no rule of their own here.
///
/// # Errors
/// [`RegistrationRefusal`], the first one in the order of the request; nobody is registered then.
pub fn check_registration(
    event: &EventDefinition,
    team: Option<&TeamWarConfig>,
    is_open: bool,
    applicants: &[Applicant],
) -> Result<(), RegistrationRefusal> {
    if !is_open || applicants.is_empty() {
        return Err(RegistrationRefusal::Closed);
    }
    for applicant in applicants {
        check_member(event, team, applicant).map_err(|why| RegistrationRefusal::Member {
            character: applicant.character,
            why,
        })?;
    }
    // Where the server makes the parties (Inferno Temple, F 18698) the party rule is the target of the teams it makes,
    // and a player registers alone.
    match team
        .filter(|team| !team.parties_by_level)
        .and_then(|team| team.party.as_ref())
    {
        Some(rule) if !classes_fit(rule, applicants) => Err(RegistrationRefusal::Classes),
        _ => Ok(()),
    }
}

/// Whether `applicant` meets the rules of `event` that a registration checks of a player alone and that hold for the
/// whole time the registration is open: the levels, the battle points, the mount, a punishment, the gear score and
/// the premium (user 2026-12-31: who has no right to enter an event is not told of it). What keeps a player busy now
/// and the bars of the database are not looked at: they pass, or are the database's to answer at the request. The
/// nations are no rule of a registration: a nation war takes both.
pub fn admits(event: &EventDefinition, applicant: &Applicant) -> bool {
    let team = match &event.config {
        EventConfig::TeamWar(config) => Some(config),
        _ => None,
    };
    check_rules(event, team, applicant).is_ok()
}

fn check_member(
    event: &EventDefinition,
    team: Option<&TeamWarConfig>,
    applicant: &Applicant,
) -> Result<(), MemberRefusal> {
    if applicant.is_barred {
        return Err(MemberRefusal::Barred);
    }
    if let Some(occupied) = applicant.occupied {
        return Err(MemberRefusal::Occupied(occupied));
    }
    check_rules(event, team, applicant)
}

/// The rules of [`admits`], in the order a refusal names them.
fn check_rules(
    event: &EventDefinition,
    team: Option<&TeamWarConfig>,
    applicant: &Applicant,
) -> Result<(), MemberRefusal> {
    if event
        .minimum_level
        .is_some_and(|least| applicant.level < least)
        || event
            .maximum_level
            .is_some_and(|most| applicant.level > most)
    {
        return Err(MemberRefusal::Level);
    }
    if event
        .minimum_battle_point
        .is_some_and(|least| applicant.battle_points < i64::from(least))
    {
        return Err(MemberRefusal::BattlePoints);
    }
    // Everybody rides its own mount in the mount race: the event gives none (RE g1-mr).
    if event.module == EventModuleKind::MountRace && !applicant.has_mount {
        return Err(MemberRefusal::NoMount);
    }
    let Some(team) = team else {
        return Ok(());
    };
    if team.refuses_attack_restricted && applicant.is_attack_restricted {
        return Err(MemberRefusal::AttackRestricted);
    }
    if team
        .minimum_gear_score
        .is_some_and(|least| applicant.gear_score < least.get())
    {
        return Err(MemberRefusal::GearScore);
    }
    if !team.premium_types.is_empty()
        && !applicant
            .premiums
            .iter()
            .any(|premium| team.premium_types.contains(premium))
    {
        return Err(MemberRefusal::Premium);
    }
    Ok(())
}

fn classes_fit(rule: &PartyRule, applicants: &[Applicant]) -> bool {
    let count = |class| applicants.iter().filter(|a| a.class == class).count();
    let most = usize::from(rule.maximum_per_class.get());
    let classes = [
        CharacterClass::Warrior,
        CharacterClass::Rogue,
        CharacterClass::Mage,
        CharacterClass::Priest,
    ];
    classes.into_iter().all(|class| count(class) <= most)
        && count(CharacterClass::Priest) >= usize::from(rule.minimum_priests)
        && count(CharacterClass::Mage) >= usize::from(rule.minimum_mages)
}

/// Why a squad request is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SquadRefusal {
    /// The packet counts other players than the server's party has.
    #[error("the squad is not the party")]
    NotTheParty,
    /// More than [`SQUAD_MAXIMUM`].
    #[error("the squad is too large")]
    TooLarge,
}

/// The players of a squad request: the server's own `party` (the sender alone without one). The names and
/// ids of the packet are never read; only its count has to agree.
///
/// # Errors
/// [`SquadRefusal`].
pub fn squad_members(
    party: &[CharacterId],
    claimed_count: usize,
) -> Result<&[CharacterId], SquadRefusal> {
    if party.len() > SQUAD_MAXIMUM {
        return Err(SquadRefusal::TooLarge);
    }
    if party.is_empty() || party.len() != claimed_count {
        return Err(SquadRefusal::NotTheParty);
    }
    Ok(party)
}

/// Whether a character of `class` can play the role it wishes for (guessed: the names of the roles).
pub fn role_fits(role: ESquadPlayerRole, class: CharacterClass) -> bool {
    match role {
        ESquadPlayerRole::None => true,
        ESquadPlayerRole::Support => class == CharacterClass::Priest,
        ESquadPlayerRole::RogueArchery => class == CharacterClass::Rogue,
        ESquadPlayerRole::Attacker => {
            matches!(class, CharacterClass::Warrior | CharacterClass::Rogue)
        }
        ESquadPlayerRole::Mage => class == CharacterClass::Mage,
        ESquadPlayerRole::SquadPlayerRoleMax => false,
    }
}

#[cfg(test)]
mod tests;
