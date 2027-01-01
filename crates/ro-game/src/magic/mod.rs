//! The magic engine (plan Phase 3 Task 25): the cast flow of c2s 0x19, the effect types 1, 2 and 3,
//! and the charge triggers. The structure is HDKO's (K138; `docs/phase-3/hdko-magic-engine.md`), the
//! formulas the client's bodies (K141; `docs/phase-3/formulas-skill-damage.md`): the damage of types
//! 1 and 2 is Task 24's `get_damage` with the skill's rows, the release costs are `FlySkillConsume`
//! ([`costs`]) and the reach `isInAttackRange` ([`reach`]). What has no client body (the type-3
//! amounts, the rider chance) is `guessed (HDKO)` behind one named function each ([`type3`]).
//!
//! - [`flow`]: the requests (the client drives the cast phases, D-11); [`release`]: c2s 0x21, the
//!   release of an arrow skill (Task 25b);
//! - [`active`]: which skills a player may cast at all (K221);
//! - [`cast`]: the one read-only validation with a stage argument;
//! - [`landing`]: the effects of a landed cast, in the charge order of `magst` §2.2; [`row_effects`]:
//!   the effects of one effect row (a weapon or arrow hit, the type-1 area, type 3, type 4);
//! - [`monster`]: a monster's cast (Phase 4 Task 38c), through the same validation and landing;
//! - [`area`]: the targets of an area cast;
//! - [`type1`], [`type2`], [`type3`]: the effect types; [`trigger`]: the charges;
//! - [`type5`] … [`type9`], [`type18`]: the effect types of Task 31 (cure and revive, transform,
//!   taunt and sleep, warps, stealth, placed actors), [`skill_actor`]: the pulse of a placed actor,
//!   [`unbuilt`]: the rows they do not execute;
//! - [`rest`]: where the caster of an open cast stands; [`report`]: the log of a refusal;
//! - [`debuff`]: the chance of a slow, a stun and every other debuff, and whom it cannot touch;
//! - [`records`]: the zone TCP records; [`state`]: the per-unit state; [`settings`]: the keys;
//!   [`passive`]: the passives an event starts; [`potion`]: the consumable locks (E2E-A fix round, K164, K166, K168).

pub mod active;
pub mod area;
pub mod cast;
pub mod costs;
pub mod critical;
pub mod debuff;
pub mod flow;
pub mod gates;
pub mod landing;
pub mod monster;
pub mod party;
pub mod passive;
pub mod potion;
pub mod reach;
pub mod records;
pub mod refusal;
pub mod release;
pub mod report;
pub mod rest;
pub mod riders;
pub mod row_effects;
pub mod settings;
pub mod skill_actor;
pub mod state;
pub mod teleport_area;
pub mod trigger;
pub mod type1;
pub mod type18;
pub mod type2;
pub mod type3;
pub mod type5;
pub mod type6;
pub mod type7;
pub mod type8;
pub mod type9;
pub mod types;
pub mod unbuilt;

pub use cast::{CastPlan, CastRefusal, CastStage, CastTarget, Caster, validate};
pub use flow::{PendingCast, on_cast, on_pending, on_remove_skill_lock};
pub use landing::Landing;
pub use release::{ArrowRelease, on_release};
pub use settings::MagicSettings;
pub use state::{Cooldowns, OpenCast, OverTimeKind, OverTimeSlot};
pub use trigger::Charges;
pub use type2::ArrowLedger;
