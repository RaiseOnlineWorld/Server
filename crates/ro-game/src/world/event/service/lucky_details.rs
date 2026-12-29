//! The details window of the lucky draw in the event service (K363): a player's instance asks, the service answers
//! with the round that sells tickets ([`super::super::lucky_draw::details`]). Nothing is read from the database:
//! the round in memory holds every number the window shows.

use ro_util::CharacterId;

use super::EventService;
use super::instances::{event, send};
use crate::event::message::{EventInput, LuckyInput};

impl EventService {
    /// A player's window asks for the details of the running round. One that is not in the game is not answered.
    /// `&mut self` as every report: the service's dependencies are not `Sync`.
    pub(super) async fn lucky_details(&mut self, by: CharacterId, is_refresh: bool) {
        let details = self.lucky.details(&self.deps.content.items).map(Box::new);
        if let Ok(Some(instance)) = self.deps.world.instance_of(by).await {
            let answer = LuckyInput::Details {
                character: by,
                details,
                is_refresh,
            };
            send(&instance, event(EventInput::Lucky(answer))).await;
        }
    }
}
