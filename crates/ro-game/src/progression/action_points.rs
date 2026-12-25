//! The action points of a monster kill (K324; the middle steps and Death Valley K327).
//!
//! The official list of where action points come from (F 31048, PN 11.0.3; PN 14.0.0 for Thalgor)
//! names no ordinary monster, so an ordinary monster gives none, whatever its `npc_stat.action_point`
//! says (the column has no client source and only feeds the gates of `RecvUserExpServer`,
//! [`super::exp::eligible`]). Only the listed bosses give points:
//!
//! | Boss | Points | Who | Source |
//! |---|---|---|---|
//! | a solo dungeon's boss | 10, 12, 16, 20 for Easy, Hard, Hell, Death | the killer's party in range, divided | F 31048 (10 to 20 "based on difficulty"); the middle two follow the difficulties' experience bonus 100/120/160/200 %, `guessed` |
//! | a group dungeon's boss | 80, 96, 128, 160 for Easy, Hard, Hell, Death | the killer's party in range, divided | F 31048 (80 to 160, "divided by party member count"); the middle two as above, `guessed` |
//! | Thalgor (monster 94011) | 250 | every living player within 50 m, each | PN 14.0.0 |
//!
//! The Death Valley bosses (80 to 320 "based on damage dealt and party member count", F 31048) give none
//! until a recording settles their share (K327); their group is Phase 7's (K325).
//!
//! Which monster is a dungeon's boss is the dungeon's to say ([`crate::npc::Npc::listed_boss`], set by
//! Phase 7's dungeons); Thalgor is known by its template.

use ro_protocol::enums::EDungeonDifficulty;
use ro_util::NpcId;

/// Thalgor (`npc_template` 94011; Phase 7's schedule spawns it).
pub const THALGOR: NpcId = NpcId(94_011);

/// The points of Thalgor's kill (PN 14.0.0).
const THALGOR_POINTS: i32 = 250;
/// A solo dungeon boss's points for Easy, Hard, Hell, Death: the ends official (F 31048), the
/// middle two `guessed`.
const SOLO_DUNGEON_POINTS: [i32; 4] = [10, 12, 16, 20];
/// A group dungeon boss's points for Easy, Hard, Hell, Death: the ends official (F 31048), the
/// middle two `guessed`.
const GROUP_DUNGEON_POINTS: [i32; 4] = [80, 96, 128, 160];

/// A monster on the official list of action points (K324).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListedBoss {
    /// The boss of a solo dungeon, at the dungeon's difficulty.
    SoloDungeon(EDungeonDifficulty),
    /// The boss of a group dungeon, at the dungeon's difficulty.
    GroupDungeon(EDungeonDifficulty),
    /// Thalgor (PN 14.0.0).
    Thalgor,
}

impl ListedBoss {
    /// The listed boss a body of `template` is: what its dungeon marked it as (`marked`), else Thalgor
    /// by its template, else none.
    pub fn of(template: NpcId, marked: Option<Self>) -> Option<Self> {
        marked.or((template == THALGOR).then_some(Self::Thalgor))
    }
}

/// Who takes the points of a kill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    /// The killer's party members alive and in range divide them evenly, what is left dropped (as a
    /// player kill's, PN 11.0.3, PN 12.0.0).
    Party,
    /// Every living player within the range takes them whole (PN 14.0.0: "all players within 50 metres").
    EachInRange,
}

/// The action points of a kill and who takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Award {
    /// The points.
    pub points: i32,
    /// Who takes them.
    pub sharing: Sharing,
}

/// The award of a kill of `boss`; `None` for an ordinary monster (K324) and for a difficulty nobody
/// can choose (`Heroes` and above: "NOT ACTIVE" in every dungeon of the build).
pub fn award(boss: Option<ListedBoss>) -> Option<Award> {
    let (points, sharing) = match boss? {
        ListedBoss::SoloDungeon(difficulty) => (
            by_difficulty(SOLO_DUNGEON_POINTS, difficulty)?,
            Sharing::Party,
        ),
        ListedBoss::GroupDungeon(difficulty) => (
            by_difficulty(GROUP_DUNGEON_POINTS, difficulty)?,
            Sharing::Party,
        ),
        ListedBoss::Thalgor => (THALGOR_POINTS, Sharing::EachInRange),
    };
    Some(Award { points, sharing })
}

/// The entry of `table` for `difficulty`: Easy (`Normal`), Hard, Hell, Death.
fn by_difficulty(table: [i32; 4], difficulty: EDungeonDifficulty) -> Option<i32> {
    let index = match difficulty {
        EDungeonDifficulty::Normal => 0,
        EDungeonDifficulty::Hard => 1,
        EDungeonDifficulty::Hell => 2,
        EDungeonDifficulty::Death => 3,
        _ => return None,
    };
    table.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_monster_gives_nothing() {
        assert_eq!(ListedBoss::of(NpcId(52_120), None), None);
        assert_eq!(award(None), None);
    }

    #[test]
    fn thalgor_is_known_by_its_template() {
        assert_eq!(ListedBoss::of(THALGOR, None), Some(ListedBoss::Thalgor));
        let marked = Some(ListedBoss::GroupDungeon(EDungeonDifficulty::Hell));
        assert_eq!(ListedBoss::of(NpcId(52_120), marked), marked);
        assert_eq!(
            award(Some(ListedBoss::Thalgor)),
            Some(Award {
                points: 250,
                sharing: Sharing::EachInRange
            })
        );
    }

    #[test]
    fn a_dungeon_boss_gives_the_points_of_its_difficulty() {
        let difficulties = [
            EDungeonDifficulty::Normal,
            EDungeonDifficulty::Hard,
            EDungeonDifficulty::Hell,
            EDungeonDifficulty::Death,
            EDungeonDifficulty::Heroes,
        ];
        let points = |boss: fn(EDungeonDifficulty) -> ListedBoss| {
            difficulties
                .map(|difficulty| award(Some(boss(difficulty))).map(|a| (a.points, a.sharing)))
        };
        let party = |points| Some((points, Sharing::Party));
        assert_eq!(
            points(ListedBoss::SoloDungeon),
            [party(10), party(12), party(16), party(20), None]
        );
        assert_eq!(
            points(ListedBoss::GroupDungeon),
            [party(80), party(96), party(128), party(160), None]
        );
    }
}
