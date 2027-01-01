//! Titan's Arena's own combat limits (the Five Clan fight, event −105; P11-101): while the fight runs, Bloodlust is not
//! cast (official forum thread 20957, edited 27 Mar 2025) and the Stealth Potion is not used (PN 10.0.6), on the whole
//! arena (`docs/research/guide/events-2026-12-29.md` section 7). The skills are content: `five_clan.refused_skills` of
//! the fight's settings (content 1045, `docs/data/event-configuration.md`), by magic id, as the castle war's
//! [`super::castle_war::combat`].
//!
//! The refusal is the area rule's (`guessed`: no official answer to such a cast is recorded), and the limit holding on
//! the whole arena, not only in or near the bases, is `guessed` (the sources name the event, not a place).

use ro_content::Content;
use ro_content::MagicId;
use ro_content::event::config::{EventConfig, FiveClanConfig};
use ro_util::ZoneId;

/// The settings of the Five Clan fight fought in `zone`; `None` = none is fought there.
pub fn config_in(content: &Content, zone: ZoneId) -> Option<&FiveClanConfig> {
    content
        .events
        .definitions()
        .find_map(|definition| match &definition.config {
            EventConfig::FiveClan(config) if definition.zone == Some(zone) => Some(config),
            _ => None,
        })
}

/// Whether the fight of `config` refuses the skill `magic`.
pub fn refuses(config: &FiveClanConfig, magic: MagicId) -> bool {
    config.refused_skills.contains(&magic.0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::num::{NonZeroU8, NonZeroU16};

    use super::*;

    /// The Stealth Potion's skill and Bloodlust's four rows, from the 17.0.1 client (`MAGIC`).
    const STEALTH_POTION: MagicId = MagicId(30_075_636);
    const BLOODLUST: [MagicId; 4] = [
        MagicId(30_159_965),
        MagicId(30_161_077),
        MagicId(30_325_757),
        MagicId(30_326_741),
    ];
    /// Curse: the castle war refuses it on its gates, the arena not at all.
    const CURSE: MagicId = MagicId(30_155_870);

    fn config(refused: Vec<i32>) -> FiveClanConfig {
        FiveClanConfig {
            maximum_clans: NonZeroU8::new(5).unwrap(),
            nation_places: NonZeroU8::new(1).unwrap(),
            clan_seats: NonZeroU16::new(5).unwrap(),
            crystal_losses: NonZeroU8::new(3).unwrap(),
            out_hours: NonZeroU16::new(5).unwrap(),
            crystal_npc_id: 4317,
            death_rights: None,
            boss_npc_id: 21005,
            closed_below_percent: 50,
            last_clan_below_percent: 20,
            dead_out_seconds: NonZeroU16::new(120).unwrap(),
            boss_delay_seconds: [300, 420],
            boss_respawn_hours: NonZeroU16::new(72).unwrap(),
            boss_spawn_group: "L_ClanBoss_5v5/titan_boss".to_owned(),
            refused_skills: refused,
            bases: Vec::new(),
        }
    }

    /// F20957 and PN 10.0.6: Bloodlust and the Stealth Potion are refused in the fight; another skill is not.
    #[test]
    fn the_arena_refuses_its_listed_skills() {
        let listed: Vec<i32> = BLOODLUST
            .iter()
            .chain([&STEALTH_POTION])
            .map(|magic| magic.0)
            .collect();
        let arena = config(listed);
        assert_eq!(arena.refused_skills.len(), 5, "vacuum guard");
        assert!(refuses(&arena, STEALTH_POTION));
        for row in BLOODLUST {
            assert!(refuses(&arena, row), "{row:?}");
        }
        assert!(!refuses(&arena, CURSE));
    }

    /// Without the list nothing is refused.
    #[test]
    fn an_arena_without_the_list_refuses_nothing() {
        assert!(!refuses(&config(Vec::new()), STEALTH_POTION));
    }
}
