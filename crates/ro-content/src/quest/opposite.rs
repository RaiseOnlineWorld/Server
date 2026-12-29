//! The client's own table of a quest skill and its counterpart of the other nation (P9-008):
//! `MMO_Native_Player.GetOppositeQuestedSkillBySkillNum`, a static switch of the 2026-12-23 binary (body 0x1457D9450),
//! read whole by the RE of 2026-12-28 (`docs/phase-9/re-r16-p9008-c7-6-native.md`, peer 1e26f8aab): 72 pairs, asked
//! both ways, 0 for a skill without one. The first skill of a pair lies in 30154808..=30162744, its counterpart in
//! 30320169..=30326782; the distance differs from pair to pair, so it is a lookup and not an offset (verified).

use crate::magic::MagicId;

/// The pairs, the first skill of each in its order in the client's switch.
const PAIRS: [(i32, i32); 72] = [
    (30154808, 30320472),
    (30154809, 30320473),
    (30154810, 30320474),
    (30154855, 30320519),
    (30154856, 30320520),
    (30154857, 30320521),
    (30154858, 30320522),
    (30154860, 30320524),
    (30154864, 30320528),
    (30154889, 30320169),
    (30154890, 30320170),
    (30154891, 30320171),
    (30154892, 30320172),
    (30154893, 30320173),
    (30154896, 30320176),
    (30154900, 30320180),
    (30156570, 30322362),
    (30156571, 30322363),
    (30156642, 30322306),
    (30156643, 30322307),
    (30156645, 30322309),
    (30156882, 30322674),
    (30156883, 30322675),
    (30156890, 30322682),
    (30156891, 30322683),
    (30156893, 30322685),
    (30156904, 30322568),
    (30156905, 30322569),
    (30156906, 30322570),
    (30156912, 30322576),
    (30156992, 30322272),
    (30157046, 30322198),
    (30157047, 30322199),
    (30157052, 30322204),
    (30157053, 30322205),
    (30157054, 30322206),
    (30158949, 30324613),
    (30158955, 30324619),
    (30158986, 30324266),
    (30158987, 30324267),
    (30158994, 30324274),
    (30158995, 30324275),
    (30158997, 30324277),
    (30159199, 30324991),
    (30159301, 30324581),
    (30159308, 30324588),
    (30159319, 30324599),
    (30159328, 30324480),
    (30159358, 30324510),
    (30160094, 30325374),
    (30160694, 30326358),
    (30160926, 30326718),
    (30160981, 30326773),
    (30160982, 30326774),
    (30160988, 30326780),
    (30160990, 30326782),
    (30161057, 30326721),
    (30161088, 30326368),
    (30161090, 30326370),
    (30161091, 30326371),
    (30161093, 30326373),
    (30161146, 30326298),
    (30161147, 30326299),
    (30161295, 30326575),
    (30161350, 30326630),
    (30161359, 30326639),
    (30162733, 30320205),
    (30162734, 30320206),
    (30162736, 30320208),
    (30162737, 30320209),
    (30162740, 30320212),
    (30162744, 30320216),
];

/// The counterpart of the quest skill `magic` in the other nation, asked either way; `None` when the client's
/// table names none.
pub fn opposite_quested_skill(magic: MagicId) -> Option<MagicId> {
    PAIRS.iter().find_map(|&(one, other)| {
        if one == magic.0 {
            Some(MagicId(other))
        } else if other == magic.0 {
            Some(MagicId(one))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table as the RE read it: 72 pairs, every skill once, asked both ways, and nothing for another skill.
    #[test]
    fn the_table_holds_72_pairs_asked_both_ways() {
        let mut seen: Vec<i32> = PAIRS.iter().flat_map(|&(a, b)| [a, b]).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 144, "every skill of the table once");
        for &(one, other) in &PAIRS {
            assert_eq!(opposite_quested_skill(MagicId(one)), Some(MagicId(other)));
            assert_eq!(opposite_quested_skill(MagicId(other)), Some(MagicId(one)));
            assert!((30_154_808..=30_162_744).contains(&one), "{one}");
            assert!((30_320_169..=30_326_782).contains(&other), "{other}");
        }
        // The first and the last of the RE's list.
        assert_eq!(
            opposite_quested_skill(MagicId(30_154_808)),
            Some(MagicId(30_320_472))
        );
        assert_eq!(
            opposite_quested_skill(MagicId(30_320_216)),
            Some(MagicId(30_162_744))
        );
        assert_eq!(opposite_quested_skill(MagicId(30_154_811)), None);
        assert_eq!(opposite_quested_skill(MagicId(0)), None);
    }
}
