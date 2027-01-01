//! The death match in the instance (Phase 7 Task 17, [`crate::event::free_for_all`]): the prepared character a
//! player picks, and the board.
//!
//! **The choice** (`sendDeathMatchReset(JobID, gender)`, RE Q7): the player of a death match room picks a job of
//! the room's set and a sex (the snowball set in a Snowball War, else the set of the round's level: the
//! 17:00 round at level 65 by `schedule_levels`, [`Offer::of`]). When the match lets it choose ([`crate::event::free_for_all::death_match::Match::may_choose`]),
//! the player plays that prepared character from now on ([`Instance::play_prepared`]), and the room tells it and
//! every connection that sees its pawn with the multicast `sendPlayerDeathMatchInitPacket(JobID, gender)`: the
//! client seats the character from its own `DeathMatchCharacterData` row (`guessed`: the init record carries only
//! the choice; what else the official server sends with it is recording-gated). A job the room does not offer and a
//! choice outside a death match are violations; a choice the match does not allow now (a fighter that lives) is only
//! logged; one of another class than the room's (PN 11.0.0: one class for everyone) tells the player the room's class.
//!
//! **The board** (`Update_DM_LeaderBoard`): after a change of the score at most once a second, and once more when
//! the match is over, to every member of the room ([`crate::event::free_for_all::death_match::Match::board_due`]).

use std::time::Instant;

use ro_content::CharacterClass;
use ro_content::event::config::EventConfig;
use ro_protocol::FString;
use ro_protocol::structs::LeaderBoard;

use super::super::Instance;
use super::Running;
use crate::event::free_for_all::character_swap::{CharacterChoice, Offer, RoomMode};
use crate::event::free_for_all::death_match::{BoardLine, ChoiceRefusal};
use crate::event::notice::EventCall;
use crate::event::run::{RunKey, is_open_zone};
use crate::item::ItemCall;
use crate::progression::PawnTarget;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

/// `LeaderBoard.ClanID` of a player without a clan.
const NO_CLAN: i32 = 0;

/// What a player reads that picks a character of another class than its room's (PN 11.0.0). Our own texts
/// (`guessed`): how the official client learns the room's class is not known.
fn room_class_text(class: CharacterClass) -> &'static str {
    match class {
        CharacterClass::Warrior => "This round is played by warriors only.",
        CharacterClass::Rogue => "This round is played by rogues only.",
        CharacterClass::Mage => "This round is played by mages only.",
        CharacterClass::Priest => "This round is played by priests only.",
        // No room draws it.
        CharacterClass::CharacterClassMax => "This round is played by one class only.",
    }
}

/// A count as the board holds it; one beyond it is the largest.
fn wire_count(count: u32) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

impl Instance {
    /// The mode of the death match or Snowball War room this instance holds, if any: what s2c 0x35 announces to a
    /// player that enters, and what the point bodies' mode gates follow ([`Instance::special_mode`]).
    pub(in crate::instance) fn room_mode(&self) -> Option<RoomMode> {
        self.events.runs.iter().find_map(|running| {
            let setup = running.run.setup();
            match (&setup.key, &setup.config) {
                (RunKey::Room(_), EventConfig::Deathmatch(config)) => {
                    Some(RoomMode::of(config, setup.schedule))
                }
                // Death Valley's Deathmatch mode announces the death match to whoever enters the zone (F 20151).
                (RunKey::Occurrence(_), EventConfig::Deathmatch(config)) if config.open_zone => {
                    Some(RoomMode::of(config, setup.schedule))
                }
                _ => None,
            }
        })
    }

    /// `sendDeathMatchReset` of player `id` (apply phase).
    pub(super) fn character_choice(&mut self, id: PlayerId, choice: CharacterChoice) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.character();
        let is_dead = placed.death.is_some();
        let place = self.events.runs.iter().position(|running| {
            let setup = running.run.setup();
            (matches!(setup.key, RunKey::Room(_)) || is_open_zone(&setup.config))
                && running.run.member(character).is_some()
        });
        let Some((place, running)) =
            place.and_then(|place| Some((place, self.events.runs.get(place)?)))
        else {
            self.record_client_violation(
                id,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "death match character choice outside a room",
            );
            return;
        };
        let setup = running.run.setup();
        let open_zone = is_open_zone(&setup.config);
        let offer = match &setup.config {
            EventConfig::Deathmatch(config) => Offer::of(config, setup.schedule),
            _ => None,
        };
        let Some(offer) = offer else {
            self.record_client_violation(
                id,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "death match character choice in a room without prepared characters",
            );
            return;
        };
        let content = self.session.content.clone();
        let Some(prepared) = offer.character(&content.deathmatch, choice.job) else {
            self.record_client_violation(
                id,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "death match character the room does not offer",
            );
            return;
        };
        let class = prepared.class;
        let allowed = self
            .events
            .runs
            .get(place)
            .and_then(|running| running.module.as_ref())
            .map_or(Err(ChoiceRefusal::NotInside), |module| {
                module.may_choose(character, class, is_dead, now)
            });
        if let Err(refusal) = allowed {
            tracing::debug!(character_id = character.0, %refusal, "character choice refused");
            if let ChoiceRefusal::OtherClass(room) = refusal {
                self.tell(character, EventCall::text(None, room_class_text(room)));
            }
            return;
        }
        if let Err(error) = self.play_prepared(id, prepared, choice.sex) {
            tracing::warn!(
                character_id = character.0,
                job = choice.job,
                %error,
                "prepared character not given"
            );
            return;
        }
        if open_zone && let Some(placed) = self.players.get_mut(id) {
            // F 20151: premium effects are off in Death Valley's Deathmatch mode; nothing of the stay is written.
            placed.player.premiums = crate::premium::Premiums::default();
        }
        if let Some(module) = self
            .events
            .runs
            .get_mut(place)
            .and_then(|running| running.module.as_mut())
        {
            module.chose(character, class);
        }
        tracing::info!(
            character_id = character.0,
            job = choice.job,
            "plays a prepared character"
        );
        self.tell(
            character,
            EventCall::prepared_character(PawnTarget::Own, choice),
        );
        let viewers = self.observers_of(UnitRef::Player(id)).to_vec();
        for viewer in viewers {
            let call = EventCall::prepared_character(PawnTarget::Remote(id), choice);
            self.queue_item_call(viewer, ItemCall::Event(Box::new(call)));
        }
    }

    /// The board of `running`'s death match to its members, when one is due (apply phase, in the event pass).
    pub(super) fn send_board(&mut self, running: &mut Running, now: Instant) {
        let Some((lines, is_over)) = running
            .module
            .as_mut()
            .and_then(|module| module.board_due(now))
        else {
            return;
        };
        let rows: Vec<LeaderBoard> = lines
            .iter()
            .filter_map(|line| self.board_row(line))
            .collect();
        self.tell_run(&running.run, &EventCall::board(is_over, rows));
    }

    /// The board's line of a player inside the instance; `None` for one that is not here.
    fn board_row(&self, line: &BoardLine) -> Option<LeaderBoard> {
        let id = self.by_character.get(&line.character)?;
        let player = &self.players.get(*id)?.player;
        Some(LeaderBoard {
            kills: wire_count(line.kills),
            deaths: wire_count(line.deaths),
            battle_points: wire_count(line.points),
            real_player_name: FString::new(&player.name),
            // `guessed`: which number the window compares is not read (catalog `LeaderBoard.PlayerID`).
            player_id: i32::try_from(line.character.0).unwrap_or(0),
            player_class: player.race,
            player_nation: player.nation,
            clan_id: player.clan.as_ref().map_or(NO_CLAN, |clan| clan.id.0),
        })
    }
}
