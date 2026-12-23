//! Effect type 6: transformation (plan Phase 3 Task 31; `magst` §3.6; K96, K158).
//!
//! **Nothing is executed.** `content.magic_type_6` holds one row (`Harpy Queen`, plain 471330) that
//! no skill names, every stat column 0 and `transform_id` 2200 in no known table
//! (`tables/magic_type_6.md` §3, open questions 1 and 2); the only transformation item ("Transformation
//! Skill", plain 472001) names no type-6 row. The client has no type-6 event or native either (peer
//! pass 509d264f). A skill that names type 6 first is refused at both phases before any charge
//! ([`super::unbuilt::Unbuilt::Transform`]); as a second effect it is skipped. HDKO's form ("form
//! value − live value" as one timed entry, `ME:6654-6822`) and KO's class mask and item rules are
//! not taken. G-P3-18 (`SpeedSource::Transform`) stays unwired and never refuses a move (K96), and
//! nothing of type 6 is saved (K158: Rise has no type-6 skill). Registered (G-P3-18, guessed-values
//! "Type 6").

use super::unbuilt::Unbuilt;

/// Why a type-6 row is not executed: always [`Unbuilt::Transform`] (module documentation).
pub const fn refusal() -> Unbuilt {
    Unbuilt::Transform
}
