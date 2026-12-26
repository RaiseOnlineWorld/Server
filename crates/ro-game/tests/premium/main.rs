//! Premium (plan Phase 4 Task 14; `docs/phase-4/premium-research.md`, `re-premium.md`): the state of an
//! account's premiums and their end (the port of `HasActivePremium`), the switch and each of its
//! refusals, every kind's values against the official shop text, the experience bands at every level,
//! what the active premium changes in the instance, the bonus events beside it (Phase 7 Task 24), a GM's orders, and the records through the
//! simulated engine client (`common/remote.rs`). No database, no fixture; the premium rows are the
//! server's (`ro_content::test_support::server_premiums`: the client build's with K189, proven equal to
//! a loaded import by `ro-content::phase3_items_real`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/remote.rs"]
mod remote;
#[allow(
    dead_code,
    reason = "the magic tests' rows: this binary uses part of them"
)]
#[path = "../magic/rows.rs"]
mod rows;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[allow(
    dead_code,
    reason = "the combat tests' world: this binary uses part of it"
)]
#[path = "../combat/world.rs"]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod bonus_events;
mod boosts;
mod flow;
mod harness;
mod modifiers;
mod state;
mod switch;
mod wire;

use jiff::Timestamp;
use ro_content::test_support::ContentBuilder;
use ro_content::{Content, PremiumKind};
use ro_db::AccountPremium;
use ro_game::premium::Premiums;
use ro_util::Exp;

/// `EPremiumType` as the table and the wire carry it.
pub const ELITE: PremiumKind = PremiumKind(1);
pub const ROYAL: PremiumKind = PremiumKind(2);
pub const FARM: PremiumKind = PremiumKind(3);
pub const XP: PremiumKind = PremiumKind(4);
pub const BATTLE: PremiumKind = PremiumKind(5);
pub const CRAFT: PremiumKind = PremiumKind(6);

/// `MaxExp[82]` (`content.level_exp`, verified K68).
pub const MAX_EXP_82: i64 = 5_532_899_200;

/// The monster's world with the client's premiums and the level rows the tests use.
pub fn content_builder(at: glam::Vec3) -> ContentBuilder {
    (1..=83)
        .fold(world::content_at(world::MAX_HEALTH, at), |b, level| {
            b.level(level, Exp(MAX_EXP_82))
        })
        .with_premiums()
}

/// [`content_builder`] built.
pub fn content() -> Content {
    content_builder(world::HOME).build().unwrap()
}

/// A stored row: kind, server, end (Unix seconds), active.
pub fn row(kind: PremiumKind, server: i16, ends_at_s: i64, is_active: bool) -> AccountPremium {
    AccountPremium {
        premium_type: i16::from(kind.0),
        active_server: server,
        expires_at: Timestamp::from_second(ends_at_s).unwrap(),
        is_active,
    }
}

/// An account whose active premium is `kind`, ending an hour after `now_s`.
pub fn active(kind: PremiumKind, now_s: i64) -> Premiums {
    Premiums::from_stored(
        &[row(kind, 0, now_s + 3600, true)],
        now_s,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
}
