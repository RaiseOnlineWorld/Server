//! The skill an ordinary monster lands instead of the hit of a swing (`content.npc_swing_skill`, Phase 4
//! Task 38c; `docs/data/tables/npc_swing_skill.md`): per monster and skill the chance of a swing. A row that
//! waits for the user's approval is stored switched off and is not loaded.

use std::collections::BTreeMap;

use ro_util::NpcId;

use crate::magic::MagicId;

/// One skill of a monster's swings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwingSkill {
    /// `magic_id`.
    pub magic: MagicId,
    /// `chance_percent`: of 100 swings, how many land the skill (1 to 100).
    pub chance_percent: u32,
}

/// The switched-on rows of `content.npc_swing_skill` by monster, in skill order.
#[derive(Debug, Clone, Default)]
pub struct SwingSkillTable(BTreeMap<NpcId, Vec<SwingSkill>>);

impl SwingSkillTable {
    /// The table of `rows`.
    pub fn new(rows: impl IntoIterator<Item = (NpcId, SwingSkill)>) -> Self {
        let mut table: BTreeMap<NpcId, Vec<SwingSkill>> = BTreeMap::new();
        for (npc, skill) in rows {
            table.entry(npc).or_default().push(skill);
        }
        Self(table)
    }

    /// The skills of `npc`; empty for a monster that only hits.
    pub fn of(&self, npc: NpcId) -> &[SwingSkill] {
        self.0.get(&npc).map_or(&[], Vec::as_slice)
    }

    /// The first monster whose skills are more likely together than every swing.
    pub(crate) fn overfull(&self) -> Option<NpcId> {
        self.0
            .iter()
            .find(|(_, skills)| {
                skills
                    .iter()
                    .fold(0_u32, |sum, s| sum.saturating_add(s.chance_percent))
                    > 100
            })
            .map(|(npc, _)| *npc)
    }

    /// Every monster with its skills.
    pub fn iter(&self) -> impl Iterator<Item = (NpcId, &[SwingSkill])> {
        self.0.iter().map(|(npc, skills)| (*npc, skills.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monsters_chances_stay_within_its_swings() {
        let row = |npc, magic, chance_percent| {
            (
                NpcId(npc),
                SwingSkill {
                    magic: MagicId(magic),
                    chance_percent,
                },
            )
        };
        let table = SwingSkillTable::new([row(1, 7, 60), row(2, 7, 60), row(1, 8, 40)]);
        assert_eq!(table.overfull(), None, "60 + 40");
        assert_eq!(table.of(NpcId(1)).len(), 2);
        assert!(table.of(NpcId(3)).is_empty());
        let table = SwingSkillTable::new([row(2, 7, 60), row(2, 8, 41)]);
        assert_eq!(table.overfull(), Some(NpcId(2)));
    }
}
