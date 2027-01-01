//! The teleport-closed areas of a level (Phase 11 BATCH17-A; RE A5 and E5: `RegionAreaEvent_C` with
//! `RegionTeleportDisbaled`, which the client enforces by a native flag): the server refuses a skill that teleports a
//! caster standing inside (gate 1c) and a swap of a target standing inside (gate 10d), before anything is charged.

use glam::Vec3;
use ro_content::fishing::SplinePoint;
use ro_content::{Rotation, TeleportBlock};
use ro_protocol::enums::ReplicationType;

use crate::common::DORION_LEVEL;
use crate::harness::{CASTING, Types, lands, on_self, result_of, targeted};
use crate::rows::{self, Skill};
use crate::world::HOME;

const FLAT: Rotation = Rotation {
    pitch_deg: 0.0,
    yaw_deg: 0.0,
    roll_deg: 0.0,
};

/// A teleport-closed area of the test level: the mesh's box (50 across, 50 up and down) swept along a straight
/// spline of `length_cm` east from `from`, as a `TP_Block_*` of Inferno Temple is placed.
fn area(from: Vec3, length_cm: f32) -> TeleportBlock {
    let point = |position: Vec3| SplinePoint {
        position,
        arrive: Vec3::X * length_cm,
        leave: Vec3::X * length_cm,
    };
    TeleportBlock::new(
        "TP_Block_Lunaskar_Door_1".to_owned(),
        (from, FLAT, Vec3::ONE),
        &[point(Vec3::ZERO), point(Vec3::X * length_cm)],
        &[],
    )
}

/// The caster's world of `skills` with `block` in its level.
fn world_with(skills: Vec<Skill>, block: Option<TeleportBlock>) -> Types {
    Types::with_content(skills, None, move |builder| match block {
        Some(block) => builder.teleport_block(DORION_LEVEL, block),
        None => builder,
    })
}

/// Gate 1c: the mount race's `Blink` (a forward warp) is refused while the caster stands in the area (its start, 3 m
/// east of `HOME`), and goes once the caster stands outside it.
#[test]
fn a_blink_inside_a_teleport_closed_area_is_refused_and_goes_outside() {
    let mut t = world_with(vec![rows::blink_mount()], Some(area(HOME, 1_000.0)));
    let blink = on_self(CASTING, rows::BLINK_MOUNT);
    let inside = t.me().position;
    assert!(
        matches!(result_of(&t.judge(&blink)), Some(Some(_))),
        "refused inside"
    );
    t.send(blink.clone());
    assert_eq!(t.me().position, inside, "no move");
    // Vacuum guard: 30 m north of the area the same blink goes.
    let outside = inside + Vec3::Y * 3_000.0;
    let p = t.p;
    t.player_mut(p).unit.position = outside;
    assert_eq!(result_of(&t.judge(&blink)), Some(None), "passes outside");
    t.send(blink);
    assert!(
        t.me().position.distance(outside) > 1_000.0,
        "the blink goes"
    );
}

/// Gate 10d: a swap whose target (an El Morad player 8 m east of `HOME`) stands in the area is refused before
/// anything is charged, while the caster stands outside it; without the area the same swap lands.
// covers-skill: warp-26
#[test]
fn a_swap_of_a_target_inside_a_teleport_closed_area_is_refused() {
    let swap_at = |t: &Types, enemy| {
        targeted(
            CASTING,
            rows::SWAP_ITEM,
            t.player(enemy).actor_id.get(),
            ReplicationType::PlayerRep,
        )
    };
    // The area covers 6 to 10 m east of HOME: the enemy, not the caster at 3 m.
    let blocked = Some(area(HOME + Vec3::X * 600.0, 400.0));
    for (block, refused) in [(blocked, true), (None, false)] {
        let mut t = world_with(vec![rows::swap_item()], block);
        t.give(0, rows::SWAP_ITEM_USE, 1);
        let enemy = t.enemy(9, 800.0);
        let verdict = t.judge(&swap_at(&t, enemy));
        if refused {
            assert!(
                matches!(result_of(&verdict), Some(Some(_))),
                "refused: {verdict:?}"
            );
            t.send(swap_at(&t, enemy));
            assert_eq!(t.count(rows::SWAP_ITEM_USE), 1, "nothing charged");
        } else {
            // Vacuum guard: no area, the swap lands.
            assert!(lands(&verdict), "{verdict:?}");
        }
    }
}
