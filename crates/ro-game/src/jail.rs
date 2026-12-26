//! The jail: Exile Island, zone 5500 (K245 (2), Phase 8 Task 19).
//!
//! **Who sends a player there:** a full GM, by a command the server verifies at every call
//! (`docs/phase-8/gm-functions.md`). Nothing else does: the violation policy has no such step.
//!
//! **What is known of the official server** (its notice 20149 and the client): the player is put into the sea
//! about six kilometres from the island's gate and swims there; the levels of the punishment are 10, 30 and 60
//! minutes; the gate lets a player out who carries a Redemption Scroll; of a bank only taking out is allowed; a new
//! login leads back to the island. A click on the gate sends `JailEscape` (RE8-18).
//!
//! **How it is stored.** Being jailed is being in the zone: the character is saved there, and no way out exists
//! but the gate and a GM. The time is a row of `game.character_punishment` of the kind
//! `TeleportPunishment` on the character, which also stops every teleport. No table of its own.
//!
//! **The time runs on the island only** (guessed: the official minutes are minutes of swimming). At each entry
//! the time since the last logout is added to the sentence ([`JailAsk::Entered`]).
//!
//! The instance holds no sentence. It asks the server's desk ([`JailDesk`]) at the entry and at the gate, so the
//! database is read twice in a sentence and not per tick (K171).

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{Content, Nation};
use ro_protocol::FString;
use ro_protocol::enums::{EPunishmentGroups, EPunishmentTypes};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::PunishmentDetails;
use ro_util::{CharacterId, ItemId, ZoneId};
use std::time::Duration;
use tokio::sync::mpsc;

/// Exile Island (`content.zone_definition`; the level's own chat area says so too).
pub const JAIL_ZONE: ZoneId = ZoneId(5500);

/// Where a released player goes: Lunaskar Kingdom, from a player's report (forum 21093; guessed).
pub const RELEASE_ZONE: ZoneId = ZoneId(2000);

/// The Redemption Scroll. It opens the gate while it is carried, once the time is served; it is not taken. The
/// client confirms both (RE, phase-4-item 4b7a49ad3): it never takes the scroll, `JailEscape` carries only the
/// gate object, and it has no way out before the term ends; notice 20149 says "while it is carried".
pub const REDEMPTION_SCROLL: ItemId = ItemId(389_041_000);

/// The gate's class in the level.
pub const GATE_CLASS: &str = "BP_JailEscape_C";

/// Where the gate stands, cm: `BP_JailEscape_2` of `L_JailIsland` in client 17.0.0. The content of build
/// 2026-12-04 has no row of it, so this stands in until the level is imported again.
const GATE_CM: Vec3 = Vec3::new(260_165.1, -125_634.445, 1_166.753_8);

/// How near the gate a player has to stand: the client opens the gate's window up to this distance and says
/// "The gate is too far" beyond it (`BP_JailEscape_C` of client 17.0.0,
/// `docs/phase-4/re-build17-crafting-and-class-exports.md`). The gate itself does not look for the scroll there.
pub const GATE_REACH_CM: f32 = 1_500.0;

/// How often a player may ask at the gate: each question reads the database. Guessed.
pub const ASK_GAP: Duration = Duration::from_secs(2);

/// The levels of the punishment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JailTerm {
    /// 10 minutes.
    Ten,
    /// 30 minutes.
    Thirty,
    /// 60 minutes.
    Sixty,
}

impl JailTerm {
    /// The level of `minutes`; only the three official ones exist.
    pub const fn of_minutes(minutes: i32) -> Option<Self> {
        match minutes {
            10 => Some(Self::Ten),
            30 => Some(Self::Thirty),
            60 => Some(Self::Sixty),
            _ => None,
        }
    }

    /// Its minutes.
    pub const fn minutes(self) -> i64 {
        match self {
            Self::Ten => 10,
            Self::Thirty => 30,
            Self::Sixty => 60,
        }
    }
}

/// What a GM orders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JailOrder {
    /// The player's name.
    pub player: String,
    /// How long; `None`: the player is let out.
    pub term: Option<JailTerm>,
}

/// What an instance of the island asks of the server's desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JailAsk {
    /// The character came in; it had left the game at this time.
    Entered {
        /// Who.
        character: CharacterId,
        /// `game.character.logged_out_at` as it was loaded.
        logged_out_at: Option<Timestamp>,
    },
    /// Its client is ready: it is to be told how long it stays.
    Ready(CharacterId),
    /// It stands at the gate with the scroll.
    AtTheGate(CharacterId),
}

/// Where the instances ask. A full queue drops the question.
pub type JailDesk = mpsc::Sender<JailAsk>;

/// Where the gate stands.
pub fn gate_position(content: &Content) -> Vec3 {
    content
        .zones
        .default_level(JAIL_ZONE)
        .and_then(|level| {
            let placed = content.npcs.level_actors(&level.level_path);
            placed.iter().find(|actor| actor.actor_class == GATE_CLASS)
        })
        .and_then(|gate| gate.placement)
        .map_or(GATE_CM, |placement| placement.location_cm)
}

/// Where a prisoner of `nation` is put: a start point of the level. Its points carry the level number 21 and not
/// the zone's, so they are no town points and nobody returns or revives to them.
pub fn arrival(content: &Content, nation: Nation) -> Option<Vec3> {
    let level = content.zones.default_level(JAIL_ZONE)?;
    content
        .zones
        .start_points(&level.level_path)
        .iter()
        .find(|point| point.town_nation == nation)
        .map(|point| point.location_cm)
}

/// What the client shows of a sentence until `end`: its line about forbidden teleports with the time. Both
/// times are Unix seconds written in the server's zone, as the ends of every timed thing are
/// (`server_zone.rs`). The client prints `PunishmentEndAt` through `MMOGetUTCFromUnixTimeStamp` with no
/// conversion to the PC's zone (RE P9-275, `docs/phase-9/re-d4-p9-275-utc-not-local.md`), so this form shows
/// the server's wall time, as the official item ends do. That a punishment is written in this form too is the
/// user's decision (K328: UTC+3, as the item ends); no punished player was recorded. A sentence always has an
/// end, so its `PunishmentEndAt` is never 0, the client's "no end" (RE P9-140).
pub fn notice(
    start: Timestamp,
    end: Timestamp,
    zone: crate::server_zone::ServerZone,
) -> pawn::ClientUpdatePunishmentParams {
    let seconds = |at: Timestamp| zone.wire_end(at.as_second());
    pawn::ClientUpdatePunishmentParams {
        punishment_type: Some(EPunishmentTypes::TeleportPunishment),
        punishment_details: Some(PunishmentDetails {
            punishment_group: EPunishmentGroups::Character,
            punishment_type: EPunishmentTypes::TeleportPunishment,
            punishment_start_at: seconds(start),
            punishment_end_at: seconds(end),
            affect_ip: false,
            affect_hardware: false,
            // No Blueprint of the client reads it, only native code that was not read (RE P9-140,
            // `docs/phase-9/re-p9-140-verifyrank-punishment.md`); no capture has a punished player.
            punishment_parameters: FString::default(),
        }),
    }
}

/// The minutes left at `now`, the started one counted; 0: the time is over.
pub fn minutes_left(end: Timestamp, now: Timestamp) -> i64 {
    let left = end.as_second().saturating_sub(now.as_second());
    left.max(0).saturating_add(59) / 60
}

/// What the player reads. Ours: no official text is known.
pub fn line(minutes_left: i64) -> String {
    if minutes_left == 0 {
        "Your time on Exile Island is over. The gate lets you out while you carry a Redemption Scroll.".to_owned()
    } else {
        format!(
            "You stay on Exile Island for {minutes_left} more minute(s). The time runs only while you are here."
        )
    }
}

/// At the gate without the scroll.
pub const NO_SCROLL: &str = "The gate opens only while you carry a Redemption Scroll.";

/// At a banker of the island.
pub const BANK_OUT_ONLY: &str = "On Exile Island you can only take things out of the bank.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_three_levels() {
        let levels: Vec<i64> = (-5..=1_000)
            .filter_map(JailTerm::of_minutes)
            .map(JailTerm::minutes)
            .collect();
        assert_eq!(levels, [10, 30, 60]);
    }

    /// The notice as the client reads it off the wire.
    fn on_the_wire(
        notice: &pawn::ClientUpdatePunishmentParams,
    ) -> pawn::ClientUpdatePunishmentParams {
        let mut w = ro_bitstream::BitWriter::new();
        notice.encode(&mut w).unwrap();
        let bits = w.num_bits();
        let bytes = w.finish(false);
        pawn::ClientUpdatePunishmentParams::decode(&mut ro_bitstream::BitReader::new(&bytes, bits))
            .unwrap()
    }

    /// P9-275, P9-140: the start and the end of a sentence travel as Unix seconds in the server's zone (UTC+3
    /// by default, `server_zone.rs`), exactly, and the end is never 0 (the client's "no end").
    #[test]
    fn the_notice_carries_the_sentence_in_the_servers_zone() {
        let at = |second| Timestamp::from_second(second).unwrap();
        let (start, end) = (at(1_797_000_000), at(1_797_000_600));
        let wire = on_the_wire(&notice(
            start,
            end,
            crate::server_zone::ServerZone::default(),
        ));
        assert_eq!(
            wire.punishment_type,
            Some(EPunishmentTypes::TeleportPunishment)
        );
        assert_eq!(
            wire.punishment_details,
            Some(PunishmentDetails {
                punishment_group: EPunishmentGroups::Character,
                punishment_type: EPunishmentTypes::TeleportPunishment,
                punishment_start_at: 1_797_010_800,
                punishment_end_at: 1_797_011_400,
                affect_ip: false,
                affect_hardware: false,
                punishment_parameters: FString::default(),
            })
        );
        // Vacuum guard: the zone is what moves the two times, by its offset and nothing else.
        let mut zones = 0;
        for hours in [-12, 0, 3, 14] {
            let zone = crate::server_zone::ServerZone::from_hours(hours).unwrap();
            let details = on_the_wire(&notice(start, end, zone))
                .punishment_details
                .unwrap();
            let ahead = i32::from(hours) * 3_600;
            assert_eq!(
                (details.punishment_start_at, details.punishment_end_at),
                (1_797_000_000 + ahead, 1_797_000_600 + ahead),
                "{hours}"
            );
            assert_ne!(details.punishment_end_at, 0, "{hours}");
            zones += 1;
        }
        assert_eq!(zones, 4);
    }

    #[test]
    fn a_started_minute_counts() {
        let at = |second| Timestamp::from_second(second).unwrap();
        for (now, left) in [(0, 10), (1, 10), (540, 1), (599, 1), (600, 0), (9_000, 0)] {
            assert_eq!(minutes_left(at(600), at(now)), left, "{now}");
        }
    }
}
