//! The player's abnormal type (`m_isBlinking`, `MMO_Native_Player+0xED6`) and the spawn protection
//! of a zone with `ZF_BlinkEnabled` (plan Task 38b, E2E1-1).
//!
//! A player who enters a zone whose `content.zone_definition.is_blink_enabled` is true starts
//! [`AbnormalType::Blinking`]: its self state (s2c 0x03/0x01 full) carries
//! `tcp.actor_state.abnormal_type_blinking`, and the client blinks and locks the pawn's actions
//! until the server changes the type; the client has no timer of its own (live read, peer RE
//! `.superpowers/sdd/phase-1/peer-re-blink.md`). The protection runs `tcp.player.spawn_protection_ms`
//! from the player's self spawn, the server's first answer to a self request (0x03/0x03 or
//! 0x03/0x01): the capture measures the official clear from there (frames 1520 -> 3144), and the
//! client loads the level between the zone login and that request. When it is due, the instance's
//! compute phase proposes [`crate::effect::Effect::EndSpawnProtection`]; the apply phase sets the
//! type back to [`AbnormalType::Normal`] and queues the s2c 0x09 `actor_state_delta` the player
//! writes about itself ([`Player::end_spawn_protection`]) once to the player and once to every
//! player that sees it (Phase 2 Task 20, G-P2-16). The deadline lives in the player record, so a
//! leave before it simply drops it. In a zone without blink the player enters
//! [`AbnormalType::Normal`] and nothing is scheduled.
//!
//! The other players learn of the blink from the player itself (Phase 2 Task 20,
//! [`super::remote_tcp`]): a viewer the blinking player appears to gets its 0x09 set at the appear,
//! and the player's s2c 0x03/0x05 entry carries the blink.
//!
//! While the player blinks it can neither attack nor be attacked ([`Player::can_attack`],
//! [`Player::can_be_attacked`], the single place the combat of Phase 3 checks). Whether an attack
//! of the blinking player ends the protection early on the official server is unknown (gap list).

use std::time::{Duration, Instant};

use ro_content::ZoneDefinition;
use ro_protocol::{facts, tcp};

use super::Player;
use super::tcp_out::fact_u8;

/// A non-negative `i64` fact as `u64`; out of range fails the build.
const fn fact_u64(value: i64) -> u64 {
    assert!(value >= 0, "fact out of u64 range");
    value.unsigned_abs()
}

const TAG_ABNORMAL_TYPE: u8 = fact_u8(facts::TCP_ACTOR_STATE_TAG_ABNORMAL_TYPE);
/// The s2c 0x09 `table_selector` of a player (`tcp.actor_state.table_selector_zone`).
pub(super) const TABLE_SELECTOR_ZONE: u8 = fact_u8(facts::TCP_ACTOR_STATE_TABLE_SELECTOR_ZONE);
const NORMAL: u8 = fact_u8(facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL);
const BLINKING: u8 = fact_u8(facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_BLINKING);

/// How long the spawn protection lasts from the self spawn (`tcp.player.spawn_protection_ms`).
pub const SPAWN_PROTECTION: Duration =
    Duration::from_millis(fact_u64(facts::TCP_PLAYER_SPAWN_PROTECTION_MS));

/// The abnormal types a Phase 1 player can be in (`PlayerAbnormalType`; the other forms, such as
/// transformations, come with their systems).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AbnormalType {
    /// The pawn's normal form (`tcp.actor_state.abnormal_type_normal`).
    #[default]
    Normal,
    /// The spawn protection: the pawn blinks, cannot attack and cannot be attacked
    /// (`tcp.actor_state.abnormal_type_blinking`).
    Blinking,
}

impl AbnormalType {
    /// The value `m_isBlinking` carries on the wire (0x03 `is_blinking`, 0x09 `state_value`).
    pub const fn wire(self) -> u8 {
        match self {
            Self::Normal => NORMAL,
            Self::Blinking => BLINKING,
        }
    }

    /// The abnormal type of a wire value; `None` for a value Phase 1 does not know.
    pub const fn from_wire(value: u8) -> Option<Self> {
        match value {
            NORMAL => Some(Self::Normal),
            BLINKING => Some(Self::Blinking),
            _ => None,
        }
    }

    /// The type a player has when it enters `zone`: blinking where the zone enables the spawn
    /// protection (`ZF_BlinkEnabled`), normal elsewhere.
    pub const fn at_entry(zone: &ZoneDefinition) -> Self {
        if zone.is_blink_enabled {
            Self::Blinking
        } else {
            Self::Normal
        }
    }
}

impl Player {
    /// When the spawn protection ends; `None` while it does not run (not blinking, or blinking and
    /// waiting for the self spawn).
    pub fn spawn_protection_until(&self) -> Option<Instant> {
        self.spawn_protection_until
    }

    /// Whether the player may attack: not while it blinks (combat, Phase 3).
    pub fn can_attack(&self) -> bool {
        self.abnormal_type != AbnormalType::Blinking
    }

    /// Whether the player may be attacked: not while it blinks (combat, Phase 3).
    pub fn can_be_attacked(&self) -> bool {
        self.abnormal_type != AbnormalType::Blinking
    }

    /// Starts the spawn protection's clock at the self spawn `at` (apply phase). Only the first
    /// call of a blinking player counts; a player that does not blink is left as it is.
    pub fn start_spawn_protection(&mut self, at: Instant) {
        if self.abnormal_type == AbnormalType::Blinking && self.spawn_protection_until.is_none() {
            // `Instant` + 15 s overflows only at the end of the platform clock's range; ending the
            // protection at once there is a lesser harm than a panic in the apply phase (R-RUST-2).
            self.spawn_protection_until = Some(at.checked_add(SPAWN_PROTECTION).unwrap_or(at));
        }
    }

    /// Restarts the spawn protection at a revive `at` (apply phase, Task 26; K111): in a zone with
    /// `ZF_BlinkEnabled` the player blinks again for [`SPAWN_PROTECTION`] from `at` and writes the
    /// s2c 0x09 that tells its client (official session 2026-12-12: the respawn's 0x09 `state_tag`
    /// 3 value 4, cleared 15.18 s later). `None`, and nothing changes, elsewhere.
    pub fn restart_spawn_protection(
        &mut self,
        blink_enabled: bool,
        at: Instant,
    ) -> Option<tcp::ActorStateDelta> {
        if !blink_enabled {
            return None;
        }
        self.abnormal_type = AbnormalType::Blinking;
        // As in `start_spawn_protection`: an overflow ends the protection at once, never a panic.
        self.spawn_protection_until = Some(at.checked_add(SPAWN_PROTECTION).unwrap_or(at));
        Some(self.abnormal_type_delta())
    }

    /// Whether the spawn protection ends in the tick that started at `now` (compute phase).
    pub fn spawn_protection_due(&self, now: Instant) -> bool {
        self.abnormal_type == AbnormalType::Blinking
            && self
                .spawn_protection_until
                .is_some_and(|until| until <= now)
    }

    /// Ends the spawn protection (apply phase): the player is normal again and writes the s2c 0x09
    /// that tells its client. `None`, and nothing changes, when the player does not blink.
    pub fn end_spawn_protection(&mut self) -> Option<tcp::ActorStateDelta> {
        if self.abnormal_type != AbnormalType::Blinking {
            return None;
        }
        self.abnormal_type = AbnormalType::Normal;
        self.spawn_protection_until = None;
        Some(self.abnormal_type_delta())
    }

    /// s2c 0x09: the player's current abnormal type.
    pub fn abnormal_type_delta(&self) -> tcp::ActorStateDelta {
        tcp::ActorStateDelta {
            actor_id: self.actor_id.get(),
            table_selector: TABLE_SELECTOR_ZONE,
            state_tag: TAG_ABNORMAL_TYPE,
            state_value: u32::from(self.abnormal_type.wire()),
        }
    }
}
