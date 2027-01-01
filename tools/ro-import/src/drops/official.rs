//! The chances of `data/official-values/drop-chances.csv` (K238): what our recordings and decisions
//! say about a monster's slots. `tools/capture-content/generate.py` writes the file and, for a
//! database that was copied before, the migration with the same values; the copy starts a new slot
//! with them, so a new and an old database hold the same chances.
//!
//! A chance names a slot by its number in the client's display list, and client build 2026-12-17 numbers
//! some slots differently (K266 (3)). So each build whose lists the copy can read has its own file:
//! `drop-chances.csv` for 2026-12-04, `build-2026-12-17/drop-chances.csv` (`tools/drop-list-chances`) for
//! 2026-12-17. The copy takes the file of the build the display lists were imported from
//! (`content.import_meta`) and refuses a build without one, so lists of one build never get the chances
//! of another (Phase 5 Task 1c).

use std::collections::BTreeMap;

use super::DropError;
use super::rows::Target;

/// One tracked chance file, as built into the binary.
struct ChanceFile {
    /// The client build whose display lists the file numbers.
    build: &'static str,
    /// Its path in the repository, for messages.
    name: &'static str,
    text: &'static str,
}

/// The tracked files, by build.
const FILES: [ChanceFile; 3] = [
    ChanceFile {
        build: "2026-12-04",
        name: "data/official-values/drop-chances.csv",
        text: include_str!("../../../../data/official-values/drop-chances.csv"),
    },
    ChanceFile {
        build: "2026-12-17",
        name: "data/official-values/build-2026-12-17/drop-chances.csv",
        text: include_str!("../../../../data/official-values/build-2026-12-17/drop-chances.csv"),
    },
    // 17.0.1: the display lists equal those of 17.0.0 except monster 70037 (RATE_INFO_MONSTER rows 4013 and 4014
    // gone; no chance names it), so the numbers of the slots are the same (docs/phase-9/build-17.0.1-comparison.md).
    ChanceFile {
        build: "2026-12-23",
        name: "data/official-values/build-2026-12-17/drop-chances.csv",
        text: include_str!("../../../../data/official-values/build-2026-12-17/drop-chances.csv"),
    },
];
/// The columns the copy reads; the others are the evidence.
const COLUMNS: &str = "drop_table_id,slot_number,item_id,drop_group_id,chance,verified_on,";
/// The Christmas wing box, and the publisher's chances of its five rewards by `exchange_reward_id`
/// (1, 3, 7, 15 and 30 days; K243 (4), forum topic 18846). They make 100: one of them is drawn, by
/// weight. Migration content 0161 gives a database that was copied before the same.
const WING_BOX: i32 = 385_159_000;
/// See [`WING_BOX`].
const WING_BOX_WEIGHTS: [(i32, i32); 5] =
    [(1293, 35), (1294, 30), (1295, 20), (1296, 10), (1297, 5)];

/// The weight a chest reward starts with instead of the placeholder chance, where one is known.
pub(crate) fn chest_weight(exchange_reward_id: i32, required_item_id: i32) -> Option<i32> {
    WING_BOX_WEIGHTS
        .iter()
        .find(|(id, _)| required_item_id == WING_BOX && *id == exchange_reward_id)
        .map(|(_, weight)| *weight)
}

/// The scale of a chance (`monster_drop_slot.md` 2); 0 = never.
const CHANCE_MAXIMUM: i32 = 10_000;

/// The chance of one slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OfficialChance {
    target: Target,
    pub chance: i32,
    /// The day of the recording it was measured in (`YYYY-MM-DD`), else `None` (K239).
    pub verified_on: Option<String>,
}

/// The chance of each slot the file names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OfficialChances(BTreeMap<(i32, i16), OfficialChance>);

impl OfficialChances {
    /// The chances of the tracked file of `build`, the build the display lists were imported from.
    ///
    /// # Errors
    /// [`DropError::NoChances`] for a build without a file, [`DropError::Source`] for a broken file.
    pub(crate) fn for_build(build: &str) -> Result<Self, DropError> {
        let file = FILES
            .iter()
            .find(|file| file.build == build)
            .ok_or_else(|| DropError::NoChances(build.to_owned()))?;
        Self::parse(file.name, file.text)
    }

    fn parse(name: &str, text: &str) -> Result<Self, DropError> {
        let refused = |line: usize, msg: &str| refused(name, line, msg);
        let whole = |line: usize, cell: &str| whole(name, line, cell);
        let mut lines = text.lines();
        if !lines.next().is_some_and(|head| head.starts_with(COLUMNS)) {
            return Err(refused(1, "the file does not start with the known columns"));
        }
        let mut chances = BTreeMap::new();
        for (line, number) in lines.zip(2_usize..) {
            let mut cells = line.splitn(7, ',');
            let mut next = || cells.next().unwrap_or_default();
            let table = whole(number, next())?;
            let slot = i16::try_from(whole(number, next())?)
                .map_err(|_| refused(number, "the slot number is too large"))?;
            let target = match (next(), next()) {
                (item, "") => Target::Item(whole(number, item)?),
                ("", group) => Target::Group(whole(number, group)?),
                _ => return Err(refused(number, "a slot gives an item or a group, not both")),
            };
            let chance = whole(number, next())?;
            if !(0..=CHANCE_MAXIMUM).contains(&chance) {
                return Err(refused(number, "the chance is outside 0 to 10000"));
            }
            let verified_on = match next() {
                "" => None,
                day if is_day(day) => Some(day.to_owned()),
                _ => return Err(refused(number, "verified_on is not a day")),
            };
            let row = OfficialChance {
                target,
                chance,
                verified_on,
            };
            if chances.insert((table, slot), row).is_some() {
                return Err(refused(number, "the slot stands twice"));
            }
        }
        Ok(Self(chances))
    }

    /// The chance a slot starts with; `None` when the file does not name it, or names it for
    /// something else than the slot gives (the client's list moved on).
    pub(crate) fn of(
        &self,
        drop_table_id: i32,
        slot_number: i16,
        target: Target,
    ) -> Option<&OfficialChance> {
        self.0
            .get(&(drop_table_id, slot_number))
            .filter(|row| row.target == target)
    }
}

/// `YYYY-MM-DD`; whether the day exists is PostgreSQL's check.
fn is_day(cell: &str) -> bool {
    cell.len() == 10
        && cell.bytes().enumerate().all(|(i, byte)| match i {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

fn whole(name: &str, line: usize, cell: &str) -> Result<i32, DropError> {
    cell.parse()
        .map_err(|_| refused(name, line, &format!("{cell:?} is not a whole number")))
}

fn refused(name: &str, line: usize, msg: &str) -> DropError {
    DropError::Source {
        table: name.to_owned(),
        key: format!("line {line}"),
        msg: msg.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLDER: &str = "2026-12-04";
    const NEWER: &str = "2026-12-17";
    const HEAD: &str =
        "drop_table_id,slot_number,item_id,drop_group_id,chance,verified_on,status,basis\n";

    fn cells(
        chances: &OfficialChances,
        table: i32,
        slot: i16,
        target: Target,
    ) -> Option<(i32, Option<&str>)> {
        chances
            .of(table, slot, target)
            .map(|row| (row.chance, row.verified_on.as_deref()))
    }

    #[test]
    fn spider_holds_the_official_chances_and_no_placeholder_is_without_a_reason() {
        let chances = OfficialChances::for_build(OLDER).unwrap();
        let spider = Some("2026-12-12");
        assert_eq!(
            cells(&chances, 50036, 1, Target::Group(3)),
            Some((300, spider))
        );
        assert_eq!(
            cells(&chances, 50036, 2, Target::Item(614_200_000)),
            Some((1_500, spider))
        );
        assert_eq!(
            cells(&chances, 50036, 3, Target::Group(11002)),
            Some((0, None))
        );
        assert_eq!(
            cells(&chances, 50036, 4, Target::Group(8001)),
            Some((30, spider))
        );
        // K236: the Skill Book of the four mini bosses, from patch notes and not from a recording
        for table in 62_010..=62_013 {
            assert_eq!(
                cells(&chances, table, 1, Target::Item(389_044_000)),
                Some((1_500, None))
            );
        }
        let halves: Vec<&str> = FILES[0]
            .text
            .lines()
            .skip(1)
            .filter(|line| line.split(',').nth(4) == Some("5000"))
            .collect();
        for line in &halves {
            // the publisher's own 50 %: the Snowman's Snowball and the Present
            if line.contains(",650005220,,5000,,verified,") || line.contains(",385155000,,5000,,") {
                continue;
            }
            // K410 (14): Titan's Arena boss Balrog's three lists at the publisher's 50 % without Farm Premium
            // (official forum thread 20957), guessed for the fit of each list
            if line.starts_with("21005,")
                && line.contains(",5000,,guessed,")
                && line.contains("official forum thread 20957")
            {
                continue;
            }
            assert!(
                line.contains(",5000,,placeholder,") && line.contains("quest item"),
                "a chance of 50 % without a source: {line}"
            );
        }
        // K243 (3): Aarvad Essence at 15 % wherever it drops
        let essence = Target::Item(614_200_000);
        let all: Vec<i32> = chances
            .0
            .values()
            .filter(|row| row.target == essence)
            .map(|row| row.chance)
            .collect();
        assert_eq!(all, [1_500; 71]);
        // vacuum guard
        assert!(chances.0.len() > 100, "{}", chances.0.len());
    }

    #[test]
    fn the_wing_box_draws_one_reward_by_the_published_chances() {
        let weights: Vec<Option<i32>> =
            (1292..=1298).map(|id| chest_weight(id, WING_BOX)).collect();
        let known = [35, 30, 20, 10, 5].map(Some);
        assert_eq!(weights[1..6], known);
        assert_eq!((weights[0], weights[6]), (None, None));
        assert_eq!(chest_weight(1293, WING_BOX + 1), None);
    }

    #[test]
    fn a_slot_that_gives_something_else_has_no_official_chance() {
        let chances = OfficialChances::parse(
            "test",
            &format!("{HEAD}5,1,,3,300,2026-12-22,observed,\"a, b\"\n"),
        );
        let chances = chances.unwrap();
        assert_eq!(
            cells(&chances, 5, 1, Target::Group(3)),
            Some((300, Some("2026-12-22")))
        );
        assert_eq!(chances.of(5, 1, Target::Group(4)), None);
        assert_eq!(chances.of(5, 1, Target::Item(3)), None);
        assert_eq!(chances.of(5, 2, Target::Group(3)), None);
    }

    #[test]
    fn a_broken_file_is_refused_with_its_line() {
        for (rows, wanted) in [
            ("5,1,,3,10001,x\n", "line 2: the chance"),
            ("5,1,,3,-1,x\n", "line 2: the chance"),
            ("5,1,,3,,x\n", "line 2: \"\" is not"),
            ("5,1,7,3,1,x\n", "line 2: a slot gives"),
            ("5,1,,,1,x\n", "line 2: \"\" is not"),
            ("5,70000,,3,1,x\n", "line 2: the slot number"),
            ("5,1,,3,1,yesterday,x\n", "line 2: verified_on"),
            (
                "5,1,,3,1,,x\n5,1,,3,1,,x\n",
                "line 3: the slot stands twice",
            ),
        ] {
            let error = OfficialChances::parse("test", &format!("{HEAD}{rows}")).unwrap_err();
            assert!(error.to_string().contains(wanted), "{rows}: {error}");
        }
        assert!(OfficialChances::parse("test", "slot\n").is_err());
    }

    /// The lists of 2026-12-17 number some slots differently (K266 (3)): the copy of a database imported
    /// from them takes their own file, where the hand-set chances follow their item or group.
    #[test]
    fn each_build_has_the_chances_of_its_own_lists() {
        let older = OfficialChances::for_build(OLDER).unwrap();
        let newer = OfficialChances::for_build(NEWER).unwrap();
        let spider = Some("2026-12-12");
        // Spider 50036's group 8001 at 0.3 %: slot 4 of the older list, slot 3 of the newer one
        assert_eq!(
            cells(&older, 50036, 4, Target::Group(8001)),
            Some((30, spider))
        );
        assert_eq!(
            cells(&newer, 50036, 3, Target::Group(8001)),
            Some((30, spider))
        );
        assert_eq!(cells(&newer, 50036, 4, Target::Group(8001)), None);
        // the quest item Narun Dust of 30001: slot 4 of the older list, slot 3 of the newer one
        let dust = Target::Item(379_101_000);
        assert_eq!(cells(&older, 30001, 4, dust), Some((5_000, None)));
        assert_eq!(cells(&newer, 30001, 3, dust), Some((5_000, None)));
        assert_eq!(cells(&newer, 30001, 4, dust), None);
        // vacuum guard: both files are read whole
        assert!(newer.0.len() > 100, "{}", newer.0.len());
        assert_ne!(older, newer);
    }

    /// The lists of 17.0.1 (2026-12-23) are those of 17.0.0 but for monster 70037, which lost two rows that no
    /// chance names (`docs/phase-9/build-17.0.1-comparison.md`): the build reads the file of 2026-12-17.
    #[test]
    fn the_lists_of_2026_12_23_take_the_chances_of_2026_12_17() {
        let newer = OfficialChances::for_build(NEWER).unwrap();
        let latest = OfficialChances::for_build("2026-12-23").unwrap();
        assert_eq!(latest, newer);
        assert!(latest.0.len() > 100, "{}", latest.0.len());
    }

    /// A build without its own file gets no chances of another one.
    #[test]
    fn a_build_without_a_chance_file_is_refused() {
        for build in ["2026-12-05", "2027-01-01", ""] {
            match OfficialChances::for_build(build) {
                Err(DropError::NoChances(named)) => assert_eq!(named, build),
                other => panic!("{build:?}: {other:?}"),
            }
        }
        // every file names a build once
        let builds: std::collections::BTreeSet<&str> = FILES.iter().map(|f| f.build).collect();
        assert_eq!(builds.len(), FILES.len());
    }
}
