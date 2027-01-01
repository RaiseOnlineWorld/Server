//! The registration for an event as a player and its instance see it (Phase 7 Task 14): what the client asks
//! ([`RegistrationRpc`]), what the event service asks the instance ([`PlayerFacts`]) and what the player is
//! told ([`RegistrationNotice`]). Who is registered is known to the event service alone
//! ([`crate::world::event::service`]).
//!
//! | Client request | Served as |
//! |---|---|
//! | c2s 0x37/0x02 `event_register` | the player, or its party when it leads one, into the event with this number. The name in the packet is not read |
//! | c2s 0x37/0x03 `event_unregister` | out of whatever it is registered for: a player has one registration |
//! | c2s 0x41/0x01 `squad_game_find_match` | the party into the one team event that takes registrations (`guessed`: the request names no event); of the packet only the number of its players and their wished roles are read |
//! | c2s 0x41/0x01 `squad_game_cancel_find_match`, `ServerForceResetAndRefundPVP` | as `event_unregister`. A registration costs nothing, so nothing is given back |
//! | `Server_PvpEscape` | out of the room of the event, for good |
//!
//! **What the player sees.** `EventJoinButtonCallback(success)` and a line of text for each answer; before the
//! way into the room `PvpWaitingUI` with "Preparing". The "Matching" window of that call is not used: it stays
//! open for 120 seconds and marks the player as registered in the client, which no known record takes back.

use ro_content::{CharacterClass, Nation, Race};
use ro_protocol::enums::ESquadPlayerRole;
use ro_util::CharacterId;

use crate::world::event::registration::{MemberRefusal, Occupied, SQUAD_MAXIMUM};

/// A request of a player's client. The numbers are the client's: nothing is checked yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationRpc {
    /// Register for the event with this number.
    Register {
        /// The number the client knows the event by.
        event: i32,
        /// It plays in uneven teams too.
        accept_unbalanced: bool,
    },
    /// Register the party as a squad.
    Squad(Squad),
    /// Take the registration back.
    Unregister,
    /// Leave the room of the event.
    Escape,
}

/// The players of a squad request, as the client lists them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Squad {
    /// How many it lists.
    pub count: usize,
    /// The number and the wished role of the first ones.
    pub roles: [Option<(i32, ESquadPlayerRole)>; SQUAD_MAXIMUM],
}

impl Squad {
    /// The squad of the listed players.
    pub fn of(players: impl IntoIterator<Item = (i32, ESquadPlayerRole)>) -> Self {
        let mut squad = Self::default();
        for player in players {
            if let Some(place) = squad.roles.get_mut(squad.count) {
                *place = Some(player);
            }
            squad.count = squad.count.saturating_add(1);
        }
        squad
    }

    /// The role wished for the character; none without a wish.
    pub fn role_of(&self, character: CharacterId) -> ESquadPlayerRole {
        self.roles
            .iter()
            .flatten()
            .find(|(id, _)| i64::from(*id) == character.0)
            .map_or(ESquadPlayerRole::None, |(_, role)| *role)
    }
}

/// How a player is now, as its instance knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerFacts {
    /// Its class.
    pub class: CharacterClass,
    /// Its level.
    pub level: u32,
    /// Its nation.
    pub nation: Nation,
    /// Its race.
    pub race: Race,
    /// Its battle points.
    pub battle_points: i64,
    /// Its gear score.
    pub gear_score: u32,
    /// The premiums of its account that run on this server (`EPremiumType`).
    pub premiums: Vec<u8>,
    /// It lives.
    pub is_alive: bool,
    /// What keeps it from entering an event.
    pub occupied: Option<Occupied>,
    /// It waits for a dungeon group.
    pub is_in_pool: bool,
    /// It gave its registration up and has no answer yet: the service was busy with the start.
    pub has_given_up: bool,
    /// It owns a mount it may ride now (the mount race asks for one: official guide F 16917).
    pub has_mount: bool,
    /// Its battle points of the season (`loyalty_monthly`): its rank where an event admits by the ranking.
    pub season_battle_points: i64,
    /// A punishment forbids it to attack now (`AttackAndSkillPunishment` or one that contains it, PN 2.0.9).
    pub is_attack_restricted: bool,
}

/// Why a request is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationLine {
    /// No registration of this event is open.
    Closed,
    /// A party is registered by its leader.
    NotLeader,
    /// The squad of the packet is not the party.
    NotTheParty,
    /// The party has more players than a team.
    TooLarge,
    /// Both nations in one party, where nations fight.
    MixedNations,
    /// The classes of the party do not fit.
    Classes,
    /// A class cannot play the role that was wished for it.
    Role,
    /// A player lacks something.
    Member {
        /// Who.
        character: CharacterId,
        /// What.
        why: MemberRefusal,
    },
    /// A player is not in the game.
    Offline(CharacterId),
    /// The server could not look at it.
    Failed,
}

/// Why a registration is over without a fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationEnd {
    /// The player took it back.
    Own,
    /// It left its party, or the party lost a member and with it its place.
    Party,
    /// It changed the zone or the channel.
    Moved,
    /// It was not ready at the start.
    NotReady,
    /// The teams were made without it.
    NoPlace,
    /// The event does not take place.
    Cancelled,
    /// It was in a team, but could not be brought into the room.
    NotEntered,
}

/// What the event service tells a player about its registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationNotice {
    /// It is registered.
    Registered {
        /// The name of the event.
        event: String,
        /// Seconds until the start.
        starts_in: u64,
        /// It came by a squad request.
        is_squad: bool,
        /// The event closes the market to its registrants until they enter the room (`locks_market`, K410 (8):
        /// Inferno Temple, F 18698).
        locks_market: bool,
    },
    /// Its request is not taken; whatever it is registered for stays.
    Refused(RegistrationLine),
    /// It is not registered any more.
    Over(RegistrationEnd),
    /// Its room is ready: it is on the way.
    Entering,
    /// A teammate stays outside at the start (P9-286): it took its registration back or was not ready; the
    /// player itself goes in.
    Without(CharacterId),
}

impl RegistrationNotice {
    /// Whether the player is registered after it; `None` = as before.
    pub const fn is_registered(&self) -> Option<bool> {
        match self {
            Self::Registered { .. } => Some(true),
            Self::Refused(_) | Self::Without(_) => None,
            Self::Over(_) | Self::Entering => Some(false),
        }
    }

    /// The text for the player `me` and whether it is good news; `None` = no text. Our own texts (`guessed`).
    pub fn text(&self, me: CharacterId) -> Option<(String, bool)> {
        let bad = |text: &str| Some((text.to_owned(), false));
        match self {
            Self::Registered {
                event, starts_in, ..
            } => Some((
                format!(
                    "You are registered for {event}. It starts in {} minutes.",
                    starts_in.div_ceil(60).max(1)
                ),
                true,
            )),
            Self::Refused(line) => Some((line.text(me), false)),
            Self::Over(end) => match end {
                RegistrationEnd::Own => bad("Your registration was cancelled."),
                RegistrationEnd::Party => {
                    bad("Your party changed. You are no longer registered for the event.")
                }
                RegistrationEnd::Moved => {
                    bad("You changed the zone. You are no longer registered for the event.")
                }
                RegistrationEnd::NotReady => {
                    bad("The event starts without you: you were busy or dead at its start.")
                }
                RegistrationEnd::NoPlace => {
                    bad("The teams are full or uneven. There is no place for you this time.")
                }
                RegistrationEnd::Cancelled => {
                    bad("The event does not take place. Your registration was cancelled.")
                }
                RegistrationEnd::NotEntered => bad("You could not be brought into the event."),
            },
            Self::Entering => None,
            // `guessed`: the official server's text is not known.
            Self::Without(_) => bad(
                "A member of your party stays outside: it took its registration back or was not ready.",
            ),
        }
    }
}

impl RegistrationLine {
    fn text(self, me: CharacterId) -> String {
        let about = |character: CharacterId, own: &str, other: &str| {
            if character == me {
                own.to_owned()
            } else {
                format!("A member of your party {other}")
            }
        };
        match self {
            Self::Closed => "The registration for this event is not open.".to_owned(),
            Self::NotLeader => "Only the party leader can register the party.".to_owned(),
            Self::NotTheParty => "Your squad does not match your party.".to_owned(),
            Self::TooLarge => "Your party has too many players for this event.".to_owned(),
            Self::MixedNations => {
                "In this event the nations fight each other: a party must be of one nation."
                    .to_owned()
            }
            Self::Classes => "The classes of your party do not fit this event.".to_owned(),
            Self::Role => "A class of your party cannot play the chosen role.".to_owned(),
            Self::Failed => "The registration failed. Please try again.".to_owned(),
            Self::Offline(character) => {
                about(character, "You are not in the game.", "is not in the game.")
            }
            Self::Member { character, why } => match why {
                MemberRefusal::Barred => about(
                    character,
                    "You left this event too often and cannot join it for a while.",
                    "left this event too often and cannot join it for a while.",
                ),
                MemberRefusal::Occupied(occupied) => {
                    let (own, other) = match occupied {
                        Occupied::Room => ("You are in an event or a dungeon.", "is in a dungeon."),
                        Occupied::Duel => ("You are in a duel.", "is in a duel."),
                        Occupied::Trade => ("You are trading.", "is trading."),
                        Occupied::Registered => {
                            ("You are registered already.", "is registered already.")
                        }
                        Occupied::Moving => ("You are changing the zone.", "is changing the zone."),
                    };
                    about(character, own, other)
                }
                MemberRefusal::Level => about(
                    character,
                    "You do not have the level for this event.",
                    "does not have the level for this event.",
                ),
                MemberRefusal::BattlePoints => about(
                    character,
                    "You do not have enough battle points.",
                    "does not have enough battle points.",
                ),
                MemberRefusal::GearScore => about(
                    character,
                    "Your gear score is too low.",
                    "has too low a gear score.",
                ),
                MemberRefusal::Premium => about(
                    character,
                    "You need a premium for this event.",
                    "has no premium for this event.",
                ),
                MemberRefusal::NoMount => about(
                    character,
                    "You need a mount for this event.",
                    "has no mount for this event.",
                ),
                // `guessed`: the official server's text is not known.
                MemberRefusal::AttackRestricted => about(
                    character,
                    "You are punished and may not attack: you cannot join this event.",
                    "is punished and may not attack.",
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_squad_keeps_its_count_beyond_its_places() {
        let role = ESquadPlayerRole::Mage;
        let squad = Squad::of((1..=6).map(|id| (id, role)));
        assert_eq!(squad.count, 6);
        assert_eq!(squad.role_of(CharacterId(4)), role);
        assert_eq!(squad.role_of(CharacterId(6)), ESquadPlayerRole::None);
    }

    #[test]
    fn only_a_refusal_leaves_the_registration_as_it_was() {
        let me = CharacterId(1);
        let registered = RegistrationNotice::Registered {
            event: "Blood Valley".to_owned(),
            starts_in: 61,
            is_squad: false,
            locks_market: false,
        };
        assert_eq!(registered.is_registered(), Some(true));
        assert_eq!(
            registered.text(me).unwrap_or_default().0,
            "You are registered for Blood Valley. It starts in 2 minutes."
        );
        let refused = RegistrationNotice::Refused(RegistrationLine::Closed);
        assert_eq!(refused.is_registered(), None);
        for end in [RegistrationEnd::Own, RegistrationEnd::Cancelled] {
            assert_eq!(RegistrationNotice::Over(end).is_registered(), Some(false));
        }
        assert_eq!(RegistrationNotice::Entering.is_registered(), Some(false));
    }

    /// P9-286: the members of a team hear of a teammate that stays outside at the start, and stay registered.
    #[test]
    fn a_teammate_that_stays_outside_is_named() {
        let me = CharacterId(1);
        let without = RegistrationNotice::Without(CharacterId(2));
        assert_eq!(without.is_registered(), None);
        assert_eq!(
            without.text(me),
            Some((
                "A member of your party stays outside: it took its registration back or was not ready."
                    .to_owned(),
                false
            ))
        );
    }

    #[test]
    fn a_member_is_told_whom_a_refusal_is_about() {
        let line = RegistrationNotice::Refused(RegistrationLine::Member {
            character: CharacterId(2),
            why: MemberRefusal::Level,
        });
        let text = |me| line.text(CharacterId(me)).unwrap_or_default().0;
        assert_eq!(text(2), "You do not have the level for this event.");
        assert!(text(1).starts_with("A member of your party "));
    }

    #[test]
    fn an_attack_restricted_member_reads_why() {
        let line = RegistrationNotice::Refused(RegistrationLine::Member {
            character: CharacterId(2),
            why: MemberRefusal::AttackRestricted,
        });
        let text = |me| line.text(CharacterId(me)).unwrap_or_default().0;
        assert_eq!(
            text(2),
            "You are punished and may not attack: you cannot join this event."
        );
        assert_eq!(
            text(1),
            "A member of your party is punished and may not attack."
        );
    }
}
