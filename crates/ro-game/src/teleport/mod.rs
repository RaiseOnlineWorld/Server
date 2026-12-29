//! Teleports inside one zone instance (plan Phase 2 Task 25; R-05 #7, R-12; K113 Q7).
//!
//! The connection stays. The server places the unit with [`server_set_position`] (Task 22): the
//! speed anchor, the move history and the motion baseline restart at the destination. The entity's
//! s2c 0x05 transform then goes to the player's own client and to every player that sees it
//! ([`Effect::Teleported`]). The interest update that follows closes the player for its old
//! neighbours and opens it for its new ones.
//!
//! - **Selector (observed).** The s2c 0x05 selector byte is the official server's:
//!   - 3 for a town return: 3 of 3 captured town returns (official session 2 Lunaskar, twice;
//!     2026-12-04 Dorion), each 25–67 ms after the client's c2s 0x05/0x01. The client plays
//!     `OnTpPlayerFx` for 2 and 3;
//!   - 1 for a gate into the same zone: 2 of 2 in official session 2, after c2s 0x05/0x03;
//!   - 1 for a GM move (Task 29; guessed: no official GM move was captured; 1 is the plain transform
//!     without the teleport FX).
//!
//!   The values are catalog facts `tcp.teleport.town_selector`, `tcp.teleport.gate_selector` and
//!   `tcp.teleport.gm_selector`.
//! - **Observers (observed).** The official server sent the same 0x05 to the observers of the
//!   teleported player. Official session 2, Dorion channel 1: three other players, two with
//!   selector 3 and one with selector 1.
//! - **Facing.** The unit keeps its yaw. The two official Lunaskar town returns landed with
//!   different facings, so the facing does not come from the town point.
//! - **Teleport block.** `IsBlockedTeleportUsage` reads the flag that `TP Block` (kind 218) and
//!   `Client_TeleportBlockStatusRep` write (P9-152); the buff's checks are the cast gates' and the town
//!   return's, its push the buff landing's (`crate::instance::buffs`).
//!
//! [`town`] is the town return; [`gate`] the gate use (Task 27), whose same-zone destinations reuse
//! [`teleport_within_zone`] and whose other-zone destinations go through World's zone transfer.
//! A level with floors ([`floor`], Phase 5 Task 5c) has gates between them and lands on their ground.
//! Task 29's GM moves (`Instance::place`, [`crate::gm`]) reuse [`teleport_within_zone`] too.

pub mod floor;
pub mod gate;
pub mod town;

use crate::effect::Effect;
use crate::movement::{Placement, PlacementKind, server_set_position};
use crate::player::Player;
use crate::unit::UnitRef;
use rand::RngExt;
use ro_protocol::enums::{ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType};
use ro_protocol::facts;
use ro_protocol::tcp::{TownTeleportReject, WriteLogFromServer};
use std::time::Instant;

/// A non-negative `i64` fact as `u8`; out of range fails the build.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "range checked by the assert above the cast"
)]
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    value as u8
}

/// Why the server teleports a unit inside its zone; it picks the s2c 0x05 selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeleportKind {
    /// A town return (c2s 0x05/0x01 `town_return_request`).
    Town,
    /// A gate whose destination lies in the same zone (c2s 0x05/0x03, Task 27).
    Gate,
    /// A GM move (Task 29, [`crate::gm`]): the GM panel's teleport, summon and position update,
    /// the admin API's teleport and summon.
    Gm,
    /// A teleport skill (Phase 3 Task 31, type 8 and the type-18 dash, [`crate::magic::type8`]):
    /// its selector is the plain transform without the teleport FX, the GM move's fact `1`
    /// (guessed: no official skill warp was captured; the client computes no destination and only
    /// applies the position, peer pass 509d264f).
    Skill,
    /// "Teleport (Item)" of the quest window (Phase 5 Task 18, [`crate::quest::slot_teleport`]): the plain
    /// transform (observed, 9 of 9: `docs/phase-5/re-slot-teleport.md`).
    QuestSlot,
}

impl TeleportKind {
    /// The placement this teleport is, for the placement's `debug` line.
    pub const fn placement(self) -> PlacementKind {
        let name = match self {
            Self::Town => "town",
            Self::Gate => "gate",
            Self::Gm => "gm",
            Self::Skill => "skill",
            Self::QuestSlot => "quest slot",
        };
        PlacementKind::new(name, self.selector())
    }

    /// The s2c 0x05 selector byte the official server sends for this kind (observed for a town
    /// return, a gate and a quest slot; guessed for a GM move, fact `tcp.teleport.gm_selector`).
    pub const fn selector(self) -> u8 {
        match self {
            Self::Town => fact_u8(facts::TCP_TELEPORT_TOWN_SELECTOR),
            Self::Gate => fact_u8(facts::TCP_TELEPORT_GATE_SELECTOR),
            Self::Gm | Self::Skill => fact_u8(facts::TCP_TELEPORT_GM_SELECTOR),
            Self::QuestSlot => fact_u8(facts::TCP_TELEPORT_QUEST_SLOT_SELECTOR),
        }
    }
}

/// The way a player faces after an official town landing: a random whole degree, -179 to 180, that has
/// nothing to do with the way it faced before (every s2c 0x05 with selector 3 of the recordings of 2026-12-04,
/// 2026-12-12 and 2026-12-22; `docs/phase-2/guessed-values.md`).
pub fn random_yaw(rng: &mut impl rand::Rng) -> f32 {
    /// Half a turn in degrees.
    const HALF_TURN_DEG: i16 = 180;
    f32::from(rng.random_range(1 - HALF_TURN_DEG..=HALF_TURN_DEG))
}

/// The effects of teleporting `unit` to `to` inside its zone at `now` (the tick's time):
/// [`server_set_position`], then [`Effect::Teleported`] (the s2c 0x05 with the kind's selector,
/// to the player and to the players that see it). The interest update at its next tick produces
/// the observers' disappear and appear.
pub fn teleport_within_zone(
    unit: UnitRef,
    to: Placement,
    kind: TeleportKind,
    now: Instant,
) -> Vec<Effect> {
    let mut effects = Vec::with_capacity(3);
    effects.extend(server_set_position(unit, to, kind.placement(), now));
    effects.push(Effect::Teleported { unit, kind });
    effects
}

/// The reason byte of s2c 0x38 `town_teleport_reject` (K126). The client's switch knows 1, 2 and
/// 3 (`FUN_14562EC20`); any other value shows "An error occurred while teleporting to the town
/// [Err-N]". Reason 2 is the official server's answer to a town return within 3.0 s of the last
/// one ([`town::TOWN_RETURN_WINDOW`]) or of damage taken (official session 2026-12-12). Damage dealt
/// does not refuse a town return (P9-150, official 17.0.1 session 2026-12-25); reason 3, never
/// captured, is our answer to a gate within 3.0 s of damage dealt (`town::held_back`, guessed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RejectReason {
    /// "Your HP is not enough for town (%.1f)"; the value is the HP's share of the maximum, 0.482 for 428
    /// of 888 HP (official recording 2026-12-22).
    HpTooLow = 1,
    /// The client's "You took damage within %1.f sec. Wait for %.1f sec." with the 3.0 s threshold
    /// (0x14BEEB554); the value is the seconds left. The official server sends it for a town return
    /// within [`town::TOWN_RETURN_WINDOW`] of the last one (session-3 proxy capture 2026-12-10
    /// 22:05, frames 193097 → 193109: 0.229 s after a return, value 2.77).
    Cooldown = 2,
    /// The client's same text as reason 2 with its own 3.0 s threshold (0x14BEEB558); the value is
    /// the seconds left. Sent for a gate within `CombatRecentDamageWindowMs` of the last damage the
    /// player dealt (guessed: reason 3 was never captured, registered); never for a town return (P9-150).
    RecentDamageDealt = 3,
    /// A gate of the other nation (K122 G3): "[Err-10]" (K126's example code, guessed,
    /// registered).
    GateOtherNation = 10,
    /// A gate destination this server cannot enter (K122 G4): a zone it does not serve, or one
    /// World refused (no open channel, every channel full): "[Err-11]" (K126's example code,
    /// guessed, registered).
    GateZoneNotServed = 11,
    /// The level has no town point of the player's nation: "[Err-12]" (our code, guessed,
    /// registered; K126 keeps the codes above 3 for the server's own refusals).
    NoTownPoint = 12,
    /// A town return while a stun or a freeze holds the player (G-P3-23, K183): "[Err-13]" (our
    /// code, guessed, registered; no official refusal of a frozen player's return was captured).
    Frozen = 13,
    /// A town return or a gate while a teleport block holds the player (`BuffType` 218, `TP Block`):
    /// "[Err-14]" (our code, guessed, registered; no official refusal was captured).
    Blocked = 14,
    /// A gate request whose GUID names no gate of the player's level (P9-401: client 17.0.1 changed the
    /// GUID of 20 gates in six levels): "[Err-15]" (our code, guessed, registered; the official server
    /// never got such a request on record).
    GateUnknown = 15,
}

impl Player {
    /// s2c 0x38 refusing this player's town return with `reason`; `value` is the number the
    /// client formats into the reason's text (R-PROTO-6).
    pub fn town_teleport_reject(&self, reason: RejectReason, value: f32) -> TownTeleportReject {
        TownTeleportReject {
            reject_reason: reason as u8,
            reject_value: value,
        }
    }

    /// s2c 0x27/0x15 `write_log_from_server` refusing this player's gate request because the
    /// destination is outside its level range (official session 2, frames 20901 → 20903, 17 ms
    /// later): an error line of the status log whose text the server renders from the template
    /// `tcp.write_log.gate_level_text` with the destination's `MinLevel` and `MaxLevel` (the client
    /// only shows it). The other members are as captured: message type `ErrorMsg`, system message
    /// type `Error`, no PvP reset, log window group `Status`.
    pub fn gate_level_refusal(&self, minimum_level: i32, maximum_level: i32) -> WriteLogFromServer {
        let text = render_decimals(
            facts::TCP_WRITE_LOG_GATE_LEVEL_TEXT,
            &[minimum_level, maximum_level],
        );
        WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: text.as_str().into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Status),
        }
    }
}

/// `template` with its `%d`s replaced by `values` in order, each as a decimal integer (C's `%d`, as
/// the official render shows: "Min=59 / Max=85"); a `%d` beyond the values stays as it is. The
/// server renders the texts of its status lines; the client only shows them.
pub(crate) fn render_decimals(template: &str, values: &[i32]) -> String {
    let mut values = values.iter();
    let mut parts = template.split("%d");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        match values.next() {
            Some(value) => out.push_str(&value.to_string()),
            None => out.push_str("%d"),
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_template_takes_the_range_in_order() {
        assert_eq!(
            render_decimals("Min=%d / Max=%d", &[59, 85]),
            "Min=59 / Max=85"
        );
        assert_eq!(
            render_decimals("%d-%d %d", &[1, 2]),
            "1-2 %d",
            "a third %d stays"
        );
        assert_eq!(render_decimals("no level", &[1, 2]), "no level");
        assert_eq!(render_decimals("%d %d %d", &[80, 0, -1]), "80 0 -1");
        // The catalog template names exactly the two levels.
        assert_eq!(
            facts::TCP_WRITE_LOG_GATE_LEVEL_TEXT.matches("%d").count(),
            2
        );
    }
}
