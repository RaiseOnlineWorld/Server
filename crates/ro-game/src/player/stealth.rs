//! What a player writes about its stealth (Phase 4 Task 23; R-PROTO-6; G-P3-132, `magst` §3.9).
//!
//! The official server told a stealth twice (capture `full-proxy-20261206-190608`, three starts and
//! three ends of other players): s2c 0x09 `actor_state_delta` with `state_tag` 7
//! ([`Player::stealth_delta`]) and the pawn's replicated `m_bInvisibilityType`
//! ([`super::replicated`]), both with the state's number ([`crate::magic::type9::StealthState`]), 0
//! at the end. The s2c 0x03 records carry the same value (`invisibility_type`). Either makes the
//! client run `SteahChange`: its own pawn turns translucent, a hostile player is hidden, a friendly
//! one translucent (`docs/phase-4/re-combat.md` RE-22). s2c 0x84/0x05 is no carrier of the official
//! server (a server setting that is off, never captured).
//!
//! The icon of the skill panel is the player's own s2c 0x10 ([`Player::stealth_notice`]).

use ro_content::MagicId;
use ro_protocol::enums::SteahSkillInitTye;
use ro_protocol::{facts, tcp};

use super::Player;
use super::abnormal::TABLE_SELECTOR_ZONE;
use super::tcp_out::fact_u8;

const TAG_INVISIBILITY: u8 = fact_u8(facts::TCP_ACTOR_STATE_TAG_INVISIBILITY);

impl Player {
    /// The stealth state the clients are told (`m_bInvisibilityType`): the number of the stealth
    /// the unit holds (R-ARCH-4), else the display option's value (0, not stealthed).
    pub fn invisibility_type(&self) -> u8 {
        self.unit
            .combat
            .stealth
            .map_or(self.display.invisibility_type, |s| s.state.wire())
    }

    /// s2c 0x09: the player's stealth state now.
    pub fn stealth_delta(&self) -> tcp::ActorStateDelta {
        tcp::ActorStateDelta {
            actor_id: self.actor_id.get(),
            table_selector: TABLE_SELECTOR_ZONE,
            state_tag: TAG_INVISIBILITY,
            state_value: u32::from(self.invisibility_type()),
        }
    }

    /// s2c 0x10, for the player itself: its skill panel adds or removes the icon of the type-9
    /// skill `magic`; a detection's also shows or hides the hostile stealthed players again.
    pub fn stealth_notice(
        &self,
        init_type: SteahSkillInitTye,
        magic: MagicId,
    ) -> tcp::StealthSkillNotice {
        tcp::StealthSkillNotice {
            init_type,
            skill_id: magic.0.cast_unsigned(),
        }
    }
}
