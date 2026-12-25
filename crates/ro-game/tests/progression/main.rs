//! Experience, levels and points (plan Phase 3 Task 27; K33, K139, K141, K142): the ports of the
//! client's point and level bodies against the specification's vectors
//! (`docs/phase-3/formulas-progression-loot.md` = `fpl` §1.2, §1.4, §3), the kept gates of a kill's
//! experience, the official session's amounts (4692 per Mountain Harpie, 11956 per Cunning Harpie,
//! nothing from a Poisonous Rock; `official-session-mining.md` §8), the level-up loop and the level
//! cap setting (K139), the death loss (K142), the point requests, and the records through the
//! simulated engine client (`common/remote.rs`). No database, no fixture; the level rows are the
//! client's `LEVEL_UP` values (`content.level_exp`, verified K68).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod flow;
mod harness;
mod invariant;
mod load;
mod options;
mod party;
mod payment;
mod ports;
mod skill_points;
mod wire;

use ro_content::test_support::ContentBuilder;
use ro_util::Exp;

/// `LEVEL_UP.MaxExp` of levels 1 … 100 (`content.level_exp`, the client's table, verified K68).
pub const LEVEL_UP: [i64; 100] = [
    30,
    61,
    123,
    246,
    369,
    616,
    985,
    1601,
    2587,
    3572,
    4558,
    6160,
    7761,
    8747,
    10348,
    12936,
    16508,
    21067,
    27227,
    34988,
    43736,
    51497,
    60244,
    73180,
    92416,
    106_052,
    113_820,
    150_847,
    175_336,
    217_324,
    317_822,
    364_067,
    441_248,
    446_364,
    468_417,
    483_537,
    609_884,
    631_209,
    788_032,
    830_099,
    1_092_347,
    1_265_712,
    1_608_129,
    1_699_667,
    2_470_552,
    2_835_436,
    3_767_646,
    4_058_678,
    5_588_777,
    8_991_124,
    10_781_836,
    11_829_966,
    14_985_633,
    23_196_185,
    31_561_622,
    47_299_268,
    53_177_947,
    90_826_724,
    137_547_849,
    160_229_686,
    179_332_944,
    216_699_456,
    277_107_504,
    336_244_912,
    439_332_944,
    618_189_366,
    781_312_611,
    816_435_856,
    864_834_393,
    915_190_288,
    1_056_843_738,
    1_227_939_437,
    1_641_598_809,
    2_074_118_115,
    2_471_883_872,
    2_879_072_259,
    3_006_979_485,
    3_457_677_434,
    3_671_329_049,
    4_747_028_406,
    5_176_434_087,
    5_532_899_200,
    6_087_834_080,
    6_945_400_896,
    7_987_211_031,
    3_543_624_531,
    3_720_805_758,
    3_906_846_046,
    4_102_188_348,
    4_307_297_765,
    4_522_662_654,
    4_839_249_040,
    5_177_996_472,
    5_540_456_225,
    5_928_288_161,
    6_343_268_333,
    6_787_297_116,
    7_262_407_914,
    7_988_648_706,
    8_787_513_576,
];

/// `DT_PlayerAwakening` row 1 (`content.awake_level`): character level 85, `NeedMaxXP`
/// 8,865,804,244.
pub const AWAKE_1: i64 = 8_865_804_244;

/// The maximum experience of `level` (`LEVEL_UP`).
pub fn max_exp(level: i32) -> i64 {
    LEVEL_UP[usize::try_from(level - 1).unwrap()]
}

/// `builder` with the client's 100 levels and awake level 1.
pub fn with_levels(builder: ContentBuilder) -> ContentBuilder {
    let mut b = builder;
    for (index, max) in LEVEL_UP.iter().enumerate() {
        b = b.level(i32::try_from(index).unwrap() + 1, Exp(*max));
    }
    b.awake_level(1, 85, Exp(AWAKE_1))
}
