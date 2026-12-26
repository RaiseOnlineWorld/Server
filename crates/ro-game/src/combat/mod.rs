//! Combat (plan Phase 3 Tasks 21, 24, 25): Task 18 created the module with the damage ledger's
//! type, Task 21 filled the ledger, Task 24 adds the combat core ported from the client's damage
//! bodies (K141): the fields the bodies read ([`stats`]), the hit roll ([`hit_roll`]), the weapon
//! elemental add-on ([`elemental`]), the weapon-kind mitigation ([`mitigation`]), `GetDamage`
//! ([`damage`], its skill legs in [`skill_damage`]), the HP change ([`hp_change`]), the gates of a
//! request ([`validate`], [`target`]), the request itself ([`attack`]), a monster's hit on a player
//! ([`monster_hit`], `guessed (HDKO)`) and the records of a hit ([`records`]).
//!
//! Everything here is pure or compute-only: the instance's apply (`instance::combat`) writes the
//! results (R-ARCH-2).

pub mod anger;
pub mod arith;
pub mod attack;
mod chain;
pub mod damage;
pub mod elemental;
pub mod hit_roll;
pub mod hp_change;
mod ledger;
pub mod mitigation;
pub mod monster_hit;
mod parts;
pub mod records;
pub mod settings;
pub mod skill_damage;
pub mod stats;
pub mod target;
pub mod validate;

pub use attack::{AttackOutcome, SwingHit, on_request};
pub use damage::{DamageOutcome, DamageRefusal, get_damage};
pub use hit_roll::HitBand;
pub use hp_change::{DamageKind, HpChange, HpSource};
pub use ledger::{DamageLedger, Hit, LedgerEntry};
pub use settings::CombatSettings;
pub use stats::CombatFields;
