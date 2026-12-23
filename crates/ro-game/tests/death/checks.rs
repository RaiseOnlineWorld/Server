//! The combat checks of Task 26: the channel change in combat (K121 U-8) and the teleport block,
//! which the official server never set (`Client_TeleportBlockStatusRep`: 0 calls in every captured
//! session, the 2026-12-12 one with combat, a death, a revive and five refused town returns
//! included).

use std::time::Duration;

use ro_game::instance::InstanceInput;
use ro_game::unit::UnitRef;
use ro_game::world::{ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelRules};
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{ChannelChangeRequest, TownReturnRequest};
use ro_protocol::udp;
use ro_util::ZoneId;

use super::{apply, content, harness, hit, kill_viewer, later, refusals};
use crate::remote::Harness;
use crate::ue_client::call;

/// World's list of Dorion channels 1 and 2, and one tick.
pub(super) fn two_channels(h: &mut Harness) {
    let list = (1..=2)
        .map(|c| {
            ChannelEntry::new(
                ChannelKey::new(ZoneId(crate::common::DORION), ChannelNo::new(c).unwrap()),
                "Dorion",
                ChannelRules::default(),
            )
            .unwrap()
        })
        .collect();
    h.input(InstanceInput::ChannelList(ChannelListUpdate {
        generation: 1,
        list,
    }));
}

/// The client asks for Dorion channel 2 (wire zone number 7001) and a tick runs.
pub(super) fn ask_channel_two(h: &mut Harness) {
    h.send_tcp(TcpMessage::ChannelChangeRequest(ChannelChangeRequest {
        destination_zone: u32::try_from(crate::common::DORION + 1).unwrap(),
    }));
}

pub(super) fn pending(h: &Harness) -> bool {
    h.instance.player(h.viewer).unwrap().transfer_pending()
}

#[tokio::test]
async fn channel_change_in_combat_is_refused() {
    let (mut h, npc, _jobs, metrics) = super::harness_with(content(1500), None).await;
    two_channels(&mut h);
    let viewer = UnitRef::Player(h.viewer);
    // Damage taken 1 s ago: refused, silently.
    apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
    later(&mut h, Duration::from_secs(1));
    ask_channel_two(&mut h);
    assert!(!pending(&h));
    assert!(h.tcp.drain().await.iter().all(|m| !matches!(
        m,
        TcpMessage::TownTeleportReject(_) | TcpMessage::WriteLogFromServer(_)
    )));
    // Damage dealt 2.9 s ago: still in combat.
    later(&mut h, Duration::from_secs(3));
    apply(&mut h, vec![hit(viewer, UnitRef::Npc(npc), 10)]);
    later(&mut h, Duration::from_millis(2900));
    ask_channel_two(&mut h);
    assert!(!pending(&h));
    // Silent, with one Low violation each (review m-7).
    assert_eq!(super::violations(&metrics, "unexpected_message"), 2.0);
    // 3.0 s after the last damage the change is asked of World.
    later(&mut h, Duration::from_millis(100));
    ask_channel_two(&mut h);
    assert!(pending(&h));
    assert_eq!(super::violations(&metrics, "unexpected_message"), 2.0);
}

/// The teleport block follows its trigger: the official server set it on none of the triggers it
/// was exposed to (damage taken and dealt, a refused and an accepted town return, a death, a town
/// revive), so none of them sends `Client_TeleportBlockStatusRep` here either.
#[tokio::test]
async fn teleport_block_follows_its_trigger() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let from = h.client.delivered.len();
    let viewer = UnitRef::Player(h.viewer);
    apply(
        &mut h,
        vec![
            hit(UnitRef::Npc(npc), viewer, 1),
            hit(viewer, UnitRef::Npc(npc), 10),
        ],
    );
    later(&mut h, Duration::from_millis(500));
    h.send_tcp(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    assert_eq!(refusals(&h.tcp.drain().await).len(), 1, "a refused return");
    later(&mut h, Duration::from_secs(3));
    h.send_tcp(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    kill_viewer(&mut h, npc);
    later(&mut h, Duration::from_secs(5));
    let regene = call(
        &pawn::RegeneServerParams {},
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(channel, true, &[regene]);
    h.send(&[bunch]);
    // The revive happened (the vacuum guard), and no block was sent on the way.
    assert_eq!(
        h.calls_since::<pawn::RespawnClientParams>(from, channel)
            .len(),
        1
    );
    assert!(
        h.calls_since::<pawn::ClientTeleportBlockStatusRepParams>(from, channel)
            .is_empty()
    );
}

/// G-P3-23 (K183): the player's own channel change while a stun or a freeze holds it is refused
/// like one in combat, silently with one Low violation; once the stun ended it is asked of World.
#[tokio::test]
async fn channel_change_while_frozen_is_refused() {
    let (mut h, _npc, _jobs, metrics) = super::harness_with(content(1500), None).await;
    two_channels(&mut h);
    later(&mut h, Duration::from_secs(4));
    let stun = super::stun_viewer(&h, Duration::from_secs(3));
    apply(&mut h, vec![stun]);
    later(&mut h, Duration::from_secs(1));
    ask_channel_two(&mut h);
    assert!(!pending(&h), "refused while stunned");
    assert!(h.tcp.drain().await.iter().all(|m| !matches!(
        m,
        TcpMessage::TownTeleportReject(_) | TcpMessage::WriteLogFromServer(_)
    )));
    assert_eq!(super::violations(&metrics, "unexpected_message"), 1.0);
    // Vacuum guard: after the stun the change is asked of World.
    later(&mut h, Duration::from_secs(3));
    ask_channel_two(&mut h);
    assert!(pending(&h), "vacuum guard: asked after the stun");
    assert_eq!(super::violations(&metrics, "unexpected_message"), 1.0);
}
