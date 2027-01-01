//! Gates 1c and 10d (Phase 11 BATCH17-A; RE A5 and E5, 2026-12-30): the areas of a level where the teleport skills
//! are closed (`RegionAreaEvent_C` with `RegionTeleportDisbaled`, [`ro_content::teleport_block`]). The client blocks
//! Blink and Swap there by a native flag set from the region (`m_bBlockTeleportSkillsUsage`, E5); the server judges it
//! itself and never trusts the client (R-PROTO-7): Inferno Temple's six door areas, Mount Race's three (PN 9.2.0 item
//! 43), the castle war's and the few others of the levels.
//!
//! - **1c.** A caster standing inside casts no skill that teleports it ([`gates::teleports_caster`]: a warp, a dash, a
//!   portal), as the `TP Block` debuff refuses them. The Summoning Scroll, which moves the others, is left to its own
//!   rules (`guessed`, as the punishment's gate 3 and E7, which is parked).
//! - **10d.** A swap whose single target stands inside is refused, as a swap of a target under `TP Block` is (P9-308).
//!
//! Which skills the native flag stops beside Blink and Swap is not known (E5's read path is parked): that it stops
//! every caster teleport like `TP Block` is `guessed`. The refusal is s2c 0x20 `NoTeleport` (`guessed`, as P9-308).

use glam::Vec3;
use ro_content::MagicDef;

use super::cast::{CastRefusal, Resolved};
use super::gates;
use super::type8::{self, Warp};
use crate::instance::InstanceView;

/// Gate 1c: the caster at `position` stands in a teleport-closed area of the instance's level.
pub(super) fn caster_area(
    view: &InstanceView<'_>,
    magic: &MagicDef,
    position: Vec3,
) -> Result<(), CastRefusal> {
    let content = view.content();
    let Some(level_path) = view.level_path() else {
        return Ok(());
    };
    let moves_caster =
        gates::teleports_caster(magic, &content.magic) && !type8::is_party_summon(magic);
    if moves_caster && content.teleport_blocks.blocks(level_path, position) {
        Err(CastRefusal::NoTeleport)
    } else {
        Ok(())
    }
}

/// Gate 10d: the single target of a swap stands in a teleport-closed area of the instance's level.
pub(super) fn target_area(
    view: &InstanceView<'_>,
    magic: &MagicDef,
    resolved: Resolved,
) -> Result<(), CastRefusal> {
    let (Some(ro_content::MagicEffect::Warp(row)), Resolved::Single(target)) =
        (&magic.first, resolved)
    else {
        return Ok(());
    };
    if Warp::of(row, magic.base.target) != Ok(Warp::Swap) {
        return Ok(());
    }
    let Some(level_path) = view.level_path() else {
        return Ok(());
    };
    let inside = view.unit(target).is_some_and(|unit| {
        view.content()
            .teleport_blocks
            .blocks(level_path, unit.position)
    });
    if inside {
        Err(CastRefusal::NoTeleport)
    } else {
        Ok(())
    }
}
