//! The anvil's reach (Phase 4 Task 26, K197): an upgrade of any window needs an anvil of the level
//! (`content.map_anvil`) within `udp.upgrade.anvil_range_cm` of the player, 3D. The anvil window counts
//! the anvil it names, the other two (which name none) the nearest one. A level without an anvil
//! refuses every upgrade (K201): only Dorion has one.

use glam::Vec3;
use ro_protocol::enums::EGameUpgradeErrorCodes as Code;
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;

use super::fixture::*;
use super::marks::{Ask, cases, lay, send, told};

/// The client's reach (`Bp_Anvil_C`, 1500 cm).
#[expect(clippy::cast_precision_loss, reason = "1500 is exact in f32")]
const REACH: f32 = facts::UDP_UPGRADE_ANVIL_RANGE_CM as f32;

/// Moves the player to `offset` from the anvil.
fn stand(s: &mut Smith, offset: Vec3) {
    let viewer = s.h.viewer;
    s.h.move_to(viewer, ANVIL_AT + offset);
}

/// Sends `ask` of `items` from where the player stands: whether an attempt started; a refusal must be
/// code 4 with nothing taken.
fn tried(s: &mut Smith, items: &[ro_game::item::ItemInstance], ask: &Ask) -> bool {
    lay(s, items);
    let before = s.state();
    s.dice.set(0);
    let mark = s.mark();
    send(s, ask);
    if s.dice.left() == 0 {
        let job = s.next_job();
        s.answer(job, Ok(()));
        s.rest();
        return true;
    }
    s.dice.clear();
    s.no_job();
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    assert_eq!(told(s, mark, ask), Some(u8::from(Code::UpgradeNoMatch)));
    false
}

/// At the bound, on every axis and on a diagonal whose axes alone are within it.
#[tokio::test]
async fn every_window_needs_an_anvil_within_reach() {
    let diagonal = (REACH * REACH / 2.0).sqrt();
    let mut tried_cases = 0;
    for (offset, allowed) in [
        (Vec3::ZERO, true),
        (Vec3::new(REACH, 0.0, 0.0), true),
        (Vec3::new(0.0, -REACH, 0.0), true),
        (Vec3::new(0.0, 0.0, REACH), true),
        (Vec3::new(REACH + 1.0, 0.0, 0.0), false),
        (Vec3::new(0.0, 0.0, -REACH - 1.0), false),
        // 1500.7 cm away, 1061 on each of two axes.
        (Vec3::new(0.0, diagonal + 0.5, diagonal + 0.5), false),
        (Vec3::new(diagonal + 0.5, 0.0, diagonal + 0.5), false),
    ] {
        for case in cases() {
            let mut s = smith().await;
            stand(&mut s, offset);
            assert_eq!(
                tried(&mut s, &case.items, &case.ask),
                allowed,
                "{}: {offset}",
                case.name
            );
            tried_cases += 1;
        }
    }
    assert_eq!(tried_cases, 24);
}

/// A dry run out of reach is refused too: the window could not have been opened there.
#[tokio::test]
async fn a_preview_out_of_reach_is_refused() {
    let mut s = smith().await;
    stand(&mut s, Vec3::new(REACH + 1.0, 0.0, 0.0));
    s.set_items(&[(0, held(1, BRACERS_6, 1)), (1, held(2, COMMON_SCROLL, 1))]);
    let mark = s.mark();
    s.send(&anvil(2, 0, &[1]));
    assert!(
        s.calls::<pawn::ClinetUprageItemPreviewParams>(mark)
            .is_empty()
    );
    let error: pawn::ClinetUprageErrorParams = s.one(mark);
    assert_eq!(error.error_code, Some(u8::from(Code::UpgradeNoMatch)));
    // Vacuum guard: in reach it previews.
    stand(&mut s, Vec3::ZERO);
    let mark = s.mark();
    s.send(&anvil(2, 0, &[1]));
    let _preview: pawn::ClinetUprageItemPreviewParams = s.one(mark);
}

/// The anvil window counts the anvil it names: a far one is out of reach even beside a near one, and a
/// reference to anything but an anvil of the level where the table stores it is refused; a request that
/// names none counts the nearest.
#[tokio::test]
async fn the_anvil_window_counts_the_anvil_it_names() {
    const FAR: &str = "Bp_Anvil_9";
    let content = || {
        content_with(|builder| {
            builder.anvil(
                crate::common::DORION_LEVEL,
                FAR,
                ANVIL_AT + Vec3::new(REACH * 3.0, 0.0, 0.0),
            )
        })
    };
    let mut done = 0;
    for (reference, allowed) in [
        (Some(level_actor(ANVIL)), true),
        (None, true),
        (Some(ObjectRef::new(0)), true),
        (Some(level_actor(FAR)), false),
        (Some(level_actor("Invented_1")), false),
        (Some(ObjectRef::new(424_242)), false),
        // The level's own anvil is not in a cell (K297).
        (
            Some(cell_actor(crate::common::DORION_LEVEL, CELL, ANVIL)),
            false,
        ),
    ] {
        let mut s = smith_with(content()).await;
        let mut request = anvil(1, 0, &[1]);
        request.anvil_actor = reference.clone();
        let items = [held(1, BRACERS_6, 1), held(2, COMMON_SCROLL, 1)];
        assert_eq!(
            tried(&mut s, &items, &Ask::Anvil(request)),
            allowed,
            "{reference:?}"
        );
        done += 1;
    }
    assert_eq!(done, 7);
    // The nearest counts for the other windows: at the far anvil the near one is out of reach, but the
    // far one is in it.
    let [_, accessory, _] = cases();
    let mut s = smith_with(content()).await;
    stand(&mut s, Vec3::new(REACH * 3.0, 0.0, 0.0));
    assert!(tried(&mut s, &accessory.items, &accessory.ask));
}

/// A cell name of the form the 17.0.0 client reports for Dorion (`ServerUpdateLevelVisibility`).
pub const CELL: &str = "CQ9638SQU9EVWAMYF7597TGU7";

/// Client 17.0.0 (play test of 2026-12-23: every upgrade beside Dorion's anvil was refused): the cook
/// puts `DorionAnvil_2` into a World Partition cell of L_Dorion (export of build 2026-12-17, the
/// table's `cell`, K297), so the client names it under the cell's persistent level,
/// `/Game/Maps/Dorion/L_Dorion/_Generated_/<cell>`. In reach it upgrades, beyond 1500 cm it is refused;
/// under another cell, a cell of another level, or the level's own persistent level it is no anvil.
#[tokio::test]
async fn a_17_client_names_the_anvil_in_its_world_partition_cell() {
    use crate::common::{DORION_LEVEL as DORION, LUNASKAR_LEVEL as LUNASKAR};
    const OTHER_CELL: &str = "088U7I6EUULODPGVOJPRYNWBI";
    let items = [held(1, BRACERS_6, 1), held(2, COMMON_SCROLL, 1)];
    let mut done = 0;
    for (reference, offset, allowed) in [
        (cell_actor(DORION, CELL, ANVIL), Vec3::ZERO, true),
        (
            cell_actor(DORION, CELL, ANVIL),
            Vec3::new(REACH, 0.0, 0.0),
            true,
        ),
        (
            cell_actor(DORION, CELL, ANVIL),
            Vec3::new(0.0, 0.0, REACH),
            true,
        ),
        (
            cell_actor(DORION, CELL, ANVIL),
            Vec3::new(REACH + 1.0, 0.0, 0.0),
            false,
        ),
        (
            cell_actor(DORION, CELL, ANVIL),
            Vec3::new(0.0, -REACH - 1.0, 0.0),
            false,
        ),
        (cell_actor(DORION, OTHER_CELL, ANVIL), Vec3::ZERO, false),
        (cell_actor(LUNASKAR, CELL, ANVIL), Vec3::ZERO, false),
        (level_actor(ANVIL), Vec3::ZERO, false),
    ] {
        let mut s = smith_with(content_with_anvil_in_cell(CELL)).await;
        stand(&mut s, offset);
        let mut request = anvil(1, 0, &[1]);
        request.anvil_actor = Some(reference.clone());
        assert_eq!(
            tried(&mut s, &items, &Ask::Anvil(request)),
            allowed,
            "{reference:?} {offset}"
        );
        done += 1;
    }
    assert_eq!(done, 8);
}

/// K201: the whole build places one anvil, in L_Dorion; a level without one refuses every upgrade, a
/// preview too. The test level stands for Lunaskar: its only anvil is in L_LunaskarKingdom, at the
/// very place where the player stands in the instance's level.
#[tokio::test]
async fn a_level_without_an_anvil_refuses_every_upgrade() {
    let other_level = content_with_anvil_in(crate::common::LUNASKAR_LEVEL);
    let mut s = smith_with(other_level).await;
    let mut done = 0;
    for case in cases() {
        assert!(!tried(&mut s, &case.items, &case.ask), "{}", case.name);
        done += 1;
    }
    assert_eq!(done, 3);
    // A named anvil and a preview are refused too.
    let mut request = anvil(1, 0, &[1]);
    request.anvil_actor = Some(level_actor(ANVIL));
    let items = [held(1, BRACERS_6, 1), held(2, COMMON_SCROLL, 1)];
    assert!(!tried(&mut s, &items, &Ask::Anvil(request)));
    let mark = s.mark();
    s.send(&anvil(2, 0, &[1]));
    assert!(
        s.calls::<pawn::ClinetUprageItemPreviewParams>(mark)
            .is_empty()
    );
    let error: pawn::ClinetUprageErrorParams = s.one(mark);
    assert_eq!(error.error_code, Some(u8::from(Code::UpgradeNoMatch)));
}
