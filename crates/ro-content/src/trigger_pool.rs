//! The skill pools of the item triggers (`content.trigger_skill_pool_skill`, `DT_TriggerSkillPoolWithItem`,
//! `trigger_skill_pool_skill.md`): a set's proc column names a pool by a number below the skills' (1 to 13 in the
//! build), and a pool that fires casts ONE of its skills, drawn by the skills' shares (`TriggerRate`, each pool
//! summing to 10000; `docs/phase-9/re-p7-t38-followup2-trigger-pools.md`).

use std::collections::BTreeMap;

use crate::magic::MagicId;

/// `content.trigger_skill_pool_skill.trigger_pool_id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TriggerPoolId(pub i32);

/// One skill of a pool and its share of the draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSkill {
    /// `magic_id`.
    pub magic: MagicId,
    /// `trigger_rate`: the skill's share of the pool's total.
    pub share: u32,
}

/// The pools by number, their skills in the stored order (`position`).
#[derive(Debug, Clone, Default)]
pub struct TriggerPoolTable {
    pools: BTreeMap<TriggerPoolId, Vec<PoolSkill>>,
}

impl TriggerPoolTable {
    /// The table of `rows`: (pool, position, skill), in any order.
    pub fn new(rows: impl IntoIterator<Item = (TriggerPoolId, i32, PoolSkill)>) -> Self {
        let mut ordered: BTreeMap<TriggerPoolId, BTreeMap<i32, PoolSkill>> = BTreeMap::new();
        for (pool, position, skill) in rows {
            ordered.entry(pool).or_default().insert(position, skill);
        }
        let pools = ordered
            .into_iter()
            .map(|(pool, skills)| (pool, skills.into_values().collect()))
            .collect();
        Self { pools }
    }

    /// The sum of the shares of `pool`; `None` for a pool that is not known or whose shares are all 0.
    pub fn total(&self, pool: TriggerPoolId) -> Option<u32> {
        let total = self
            .pools
            .get(&pool)?
            .iter()
            .fold(0_u32, |sum, skill| sum.saturating_add(skill.share));
        (total > 0).then_some(total)
    }

    /// The skill of `pool` that the draw `roll` (`1..=`[`Self::total`]) falls on: each skill takes its share
    /// of the line in the stored order. `None` for an unknown pool or a roll outside the line.
    pub fn pick(&self, pool: TriggerPoolId, roll: u32) -> Option<MagicId> {
        if roll == 0 {
            return None;
        }
        let mut upto = 0_u32;
        for skill in self.pools.get(&pool)? {
            upto = upto.saturating_add(skill.share);
            if roll <= upto {
                return Some(skill.magic);
            }
        }
        None
    }

    /// Number of pools.
    pub fn len(&self) -> usize {
        self.pools.len()
    }

    /// `true` if no pool is loaded.
    pub fn is_empty(&self) -> bool {
        self.pools.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(magic: i32, share: u32) -> PoolSkill {
        PoolSkill {
            magic: MagicId(magic),
            share,
        }
    }

    /// Pool 1 of the build: three skills of 3333, 3333 and 3334 (position order, stored out of order).
    fn table() -> TriggerPoolTable {
        TriggerPoolTable::new([
            (TriggerPoolId(1), 2, skill(30_028_740, 3334)),
            (TriggerPoolId(1), 0, skill(30_028_741, 3333)),
            (TriggerPoolId(1), 1, skill(30_028_734, 3333)),
            (TriggerPoolId(4), 0, skill(30_028_714, 0)),
        ])
    }

    #[test]
    fn each_skill_takes_its_share_of_the_line() {
        let t = table();
        assert_eq!(t.len(), 2);
        assert_eq!(t.total(TriggerPoolId(1)), Some(10_000));
        let picks: Vec<_> = [1, 3333, 3334, 6666, 6667, 10_000]
            .into_iter()
            .map(|roll| t.pick(TriggerPoolId(1), roll).map(|m| m.0))
            .collect();
        assert_eq!(
            picks,
            [
                Some(30_028_741),
                Some(30_028_741),
                Some(30_028_734),
                Some(30_028_734),
                Some(30_028_740),
                Some(30_028_740),
            ]
        );
    }

    #[test]
    fn a_roll_off_the_line_or_an_empty_pool_picks_nothing() {
        let t = table();
        assert_eq!(t.pick(TriggerPoolId(1), 0), None);
        assert_eq!(t.pick(TriggerPoolId(1), 10_001), None);
        assert_eq!(t.pick(TriggerPoolId(2), 1), None);
        assert_eq!(t.total(TriggerPoolId(2)), None);
        assert_eq!(t.total(TriggerPoolId(4)), None, "all shares 0");
    }
}
