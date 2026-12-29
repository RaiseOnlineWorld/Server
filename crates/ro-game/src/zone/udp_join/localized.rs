//! `ClientReceiveLocalizedMessage` on the player's controller (P9-509 group G12; catalog
//! `udp/rpcs/mmo_player_controller_c.toml`; `docs/phase-9/re-clientreceivelocalizedmessage-switch.md`).
//!
//! The official server sent it 746 times in the recording of 2026-12-22, always with `Switch` 4 and, in 728 calls,
//! the class `ModularPlayerCharacter_C` as the message class, right after gameplay events: a loot pick-up
//! (`DropItemSucces`, 79), an experience change (`ChangeExpClinet`, 43) and others. This server sends one call after
//! each loot pick-up and each experience change of the player, with that class and no player states. Which events
//! carry one and the empty player states are `guessed` (`docs/phase-8/guessed-values.md`); the rarer
//! `EngineMessage` calls follow no event this server sends alone, so none is sent.

use super::{SessionError, UdpSession, ZoneNet, rpc_out};

impl UdpSession {
    /// Apply phase: one more localized message is due after an event of the player.
    pub(super) fn note_localized_message(&mut self) {
        self.localized_messages = self.localized_messages.saturating_add(1);
    }

    /// Whether a localized message waits to be written (the instance gives the zone its message class first).
    pub fn has_localized_messages(&self) -> bool {
        self.localized_messages > 0
    }

    /// Replicate phase: writes the localized messages that wait, on the controller. Without the class's NetGUID
    /// (the cache refused it) they are dropped.
    pub(super) fn write_localized_messages(&mut self, zone: &ZoneNet) -> Result<(), SessionError> {
        let count = std::mem::take(&mut self.localized_messages);
        let Some(class) = zone.localized_message_class() else {
            return Ok(());
        };
        let call = rpc_out::localized_message(class);
        for _ in 0..count {
            self.write_controller_call(&call, zone)?;
        }
        Ok(())
    }
}
