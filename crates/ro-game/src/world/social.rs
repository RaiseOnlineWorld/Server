//! World as the way of the social services into the instances (Phase 6 Task 4, [`crate::social`]). World
//! knows where a character plays and nothing of clans or markets but who is in which clan, which it notes
//! from the projections that pass (`placement.rs`, K298 (3)).

use ro_db::CharacterRepo;
use ro_util::CharacterId;

use super::{AdmissionId, World};
use crate::instance::{Delivery, InstanceInput};
use crate::social::{Asker, SocialDelivery, SocialInput};

impl<C: CharacterRepo + 'static> World<C> {
    /// Puts `input` into the queue of the instance that plays `to`, from World's own task and with
    /// `try_send`, so the inputs of a service arrive in the order it sent them. A character that is not in
    /// the game, between two instances included, is absent: that is an answer, not a loss.
    pub(super) fn pass_social(
        &mut self,
        to: CharacterId,
        admission: Option<AdmissionId>,
        input: SocialInput,
    ) {
        // Also for a character that does not play: its clan counts at its next entry.
        self.note_clan(to, &input);
        let place = self
            .in_game
            .values()
            .find(|player| player.character == to)
            .filter(|player| admission.is_none_or(|asked| asked == player.admission))
            .and_then(|player| Some((player.admission, self.registry.get(player.instance)?)));
        let Some((admission, registered)) = place else {
            input.absent();
            return;
        };
        let to = Asker {
            character: to,
            admission,
        };
        let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
        if registered.handle.try_submit(delivery) != Delivery::Sent {
            tracing::warn!(
                character_id = to.character.0,
                instance_id = registered.handle.id.0,
                "inbound queue full or closed: social input dropped"
            );
        }
    }
}
