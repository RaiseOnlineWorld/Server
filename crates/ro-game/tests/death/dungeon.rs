//! A death inside a dungeon's run (K354 (2), P9-494): no experience is lost, whatever opened the room.

use ro_game::event::dungeon::port::{DungeonInput, DungeonStart};
use ro_game::instance::InstanceInput;
use ro_game::world::RoomKey;
use ro_util::{Exp, ZoneId};

use super::{EXP_BEFORE_DEATH, OBSERVED_LOSS, content, harness, kill_viewer};
use crate::common;

/// K354 (2): the viewer killed by the monster while a dungeon runs in its instance loses no experience
/// and keeps its counter; the same death without a run loses the observed 4 % (the control).
#[tokio::test]
async fn a_death_in_a_dungeon_run_loses_no_experience() {
    let lost = |in_run: bool| async move {
        let (mut h, npc, _jobs) = harness(content(1500)).await;
        if in_run {
            // The desk starts the room: the content has no monster of the level's dungeon, so the
            // run holds nothing but its time.
            h.input(InstanceInput::Dungeon(Box::new(DungeonInput::Start(
                DungeonStart {
                    room: RoomKey {
                        zone: ZoneId(common::DORION),
                        room: 1,
                    },
                    level_path: common::DORION_LEVEL.to_owned(),
                    difficulty: 0,
                    roster: Vec::new(),
                },
            ))));
        }
        kill_viewer(&mut h, npc);
        h.ack();
        let viewer = h.instance.player(h.viewer).unwrap();
        (viewer.death().unwrap().lost_exp, viewer.player.exp)
    };
    assert_eq!(lost(true).await, (Exp(0), Exp(EXP_BEFORE_DEATH)));
    // Vacuum guard: the branch is what spares the experience.
    assert_eq!(
        lost(false).await,
        (Exp(OBSERVED_LOSS), Exp(EXP_BEFORE_DEATH - OBSERVED_LOSS))
    );
}
