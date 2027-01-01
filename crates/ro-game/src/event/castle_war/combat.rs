//! The castle war's own combat limits (official, PN 10.0.6 item 11, 17 May 2025): on the war's map the Stealth Potion
//! is not used, and Bloodlust, Curse and Great Cause are not cast on the royal gates and the central monument. The
//! skills are content: `castle_war.refused_skills` and `castle_war.refused_on_war_objects` of the war's settings
//! (content 0981, `docs/data/event-configuration.md`), by magic id. Swap inside the castle (PN 11.0.0 item 18) needs
//! nothing here: the level's own `BP_SpecialSkillArea` blocks Stepback, Swap and Teleporting Portal there (K140 U-3,
//! [`crate::magic::gates::area_rule`]).
//!
//! The refusal is the area rule's (`guessed`: no official answer to such a cast is recorded).

use ro_content::Content;
use ro_content::MagicId;
use ro_content::event::config::{CastleWarConfig, EventConfig};

/// The settings of the castle war fought on the level `level_path`; `None` = no castle war is fought there.
pub fn config_on<'a>(content: &'a Content, level_path: &str) -> Option<&'a CastleWarConfig> {
    content.events.definitions().find_map(|definition| {
        let EventConfig::CastleWar(config) = &definition.config else {
            return None;
        };
        let level = config
            .level_path
            .as_deref()
            .or(definition.level_path.as_deref());
        (level == Some(level_path)).then_some(config)
    })
}

/// Whether the war of `config` refuses the skill `magic`, cast at one of the castle's gates or its monument when
/// `at_war_object`.
pub fn refuses(config: &CastleWarConfig, magic: MagicId, at_war_object: bool) -> bool {
    config.refused_skills.contains(&magic.0)
        || (at_war_object && config.refused_on_war_objects.contains(&magic.0))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::num::{NonZeroU8, NonZeroU16};

    use super::*;

    /// The Stealth Potion's skill and Bloodlust's, from the 17.0.1 client (`MAGIC` 30075636, 30159965).
    const STEALTH_POTION: MagicId = MagicId(30_075_636);
    const BLOODLUST: MagicId = MagicId(30_159_965);
    const SWIFT: MagicId = MagicId(1);

    fn config(refused: Vec<i32>, on_objects: Vec<i32>) -> CastleWarConfig {
        CastleWarConfig {
            hold_minutes: NonZeroU16::new(30).unwrap(),
            maximum_clans: NonZeroU8::new(15).unwrap(),
            clan_seats: NonZeroU16::new(30).unwrap(),
            maximum_players: NonZeroU16::new(500).unwrap(),
            tax_share_percent: 3,
            tax_percent: None,
            maximum_tax_balance: None,
            level_path: None,
            refused_skills: refused,
            refused_on_war_objects: on_objects,
        }
    }

    /// PN 10.0.6: the Stealth Potion nowhere on the map; Bloodlust only not on the gates and the monument.
    #[test]
    fn the_war_refuses_its_listed_skills() {
        let war = config(vec![STEALTH_POTION.0], vec![BLOODLUST.0]);
        assert!(refuses(&war, STEALTH_POTION, false));
        assert!(refuses(&war, STEALTH_POTION, true));
        assert!(refuses(&war, BLOODLUST, true), "on a gate");
        assert!(!refuses(&war, BLOODLUST, false), "on a player");
        assert!(!refuses(&war, SWIFT, true), "another skill");
        let open = config(Vec::new(), Vec::new());
        assert!(
            !refuses(&open, STEALTH_POTION, true),
            "settings without lists refuse nothing"
        );
    }
}
