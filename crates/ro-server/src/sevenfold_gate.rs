//! The Sevenfold gate between the clan sockets of `ro-social` and the game (BATCH18-G; RE 15cb255dc): a
//! `travel_request` of the gate window goes to the player's instance, which asks the event director whether the player
//! may enter and takes it into the Sevenfold zone (`instance/event/sevenfold_travel.rs` in `ro-game`); `get_info` asks
//! the same instance what the window shows (RE 9ec40555f).

use futures::future::BoxFuture;
use ro_game::event::message::EventInput;
use ro_game::event::sevenfold::GateInfo;
use ro_game::instance::{Delivery, InstanceInput};
use ro_game::world::WorldHandle;
use ro_social::{SevenfoldDesk, SevenfoldGateView};
use ro_util::CharacterId;
use tokio::sync::oneshot;

use crate::logging::subsystem;

/// The desk.
#[derive(Debug, Clone)]
pub struct SevenfoldGate {
    /// World.
    pub world: WorldHandle,
}

/// The game's answer as the clan socket writes it.
fn view(info: GateInfo) -> SevenfoldGateView {
    SevenfoldGateView {
        clan_name: info.clan_name,
        faction_name: info.faction_name,
        faction_color_tag: info.faction_color_tag,
        intervals: info.intervals,
    }
}

impl SevenfoldDesk for SevenfoldGate {
    fn info(&self, by: i64) -> BoxFuture<'static, Option<SevenfoldGateView>> {
        let world = self.world.clone();
        Box::pin(async move {
            let instance = world.instance_of(CharacterId(by)).await.ok()??;
            let (reply, answer) = oneshot::channel();
            let input = InstanceInput::Event(EventInput::SevenfoldInfo { reply });
            if !matches!(instance.try_submit(input), Delivery::Sent) {
                return None;
            }
            answer.await.ok().map(view)
        })
    }

    fn travel(&self, by: i64) -> BoxFuture<'static, ()> {
        let world = self.world.clone();
        Box::pin(async move {
            let character = CharacterId(by);
            let Ok(Some(instance)) = world.instance_of(character).await else {
                return;
            };
            let input = InstanceInput::Event(EventInput::SevenfoldTravel { character });
            if !matches!(instance.try_submit(input), Delivery::Sent) {
                tracing::debug!(target: subsystem::SOCIAL, "sevenfold travel request dropped: the instance is busy");
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's texts reach the clan socket unchanged.
    #[test]
    fn the_games_texts_reach_the_socket_unchanged() {
        let info = GateInfo {
            clan_name: "Lions".to_owned(),
            faction_name: "Protean".to_owned(),
            faction_color_tag: "<Blue>".to_owned(),
            intervals: ["0-5 min", "5-10 min", "10-120 min"].map(str::to_owned),
        };
        assert_eq!(
            view(info),
            SevenfoldGateView {
                clan_name: "Lions".to_owned(),
                faction_name: "Protean".to_owned(),
                faction_color_tag: "<Blue>".to_owned(),
                intervals: ["0-5 min", "5-10 min", "10-120 min"].map(str::to_owned),
            }
        );
    }
}
