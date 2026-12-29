//! The message class of `ClientReceiveLocalizedMessage` (P9-509 group G12; catalog
//! `udp/rpcs/mmo_player_controller_c.toml`; `docs/phase-9/re-clientreceivelocalizedmessage-switch.md`): the class
//! object `ModularPlayerCharacter_C`, Rise's own provider of these strings in 728 of the 746 official calls. Its
//! NetGUID is assigned on the first tick a session has such a call to write, after that tick's joins, so the
//! NetGUIDs a join assigns keep the order of the official server.

use ro_net_ue::NetGuid;

use super::ZoneNet;
use super::setup::class_object;

impl ZoneNet {
    /// The NetGUID of the class object `ModularPlayerCharacter_C`, assigned now if it has none yet. `None` when the
    /// cache refuses it (logged); the calls are then not written.
    pub(crate) fn ensure_localized_message_class(&mut self) -> Option<NetGuid> {
        if self.localized_message_class.is_none() {
            let assigned = class_object(&ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C)
                .map_err(|error| error.to_string())
                .and_then(|path| {
                    self.cache
                        .assign_static(&path)
                        .map_err(|error| error.to_string())
                });
            match assigned {
                Ok(guid) => self.localized_message_class = Some(guid),
                Err(error) => tracing::error!(
                    %error,
                    "the class of the localized messages has no NetGUID; none is sent"
                ),
            }
        }
        self.localized_message_class
    }

    /// The NetGUID of the class object `ModularPlayerCharacter_C`, once assigned.
    pub(crate) fn localized_message_class(&self) -> Option<NetGuid> {
        self.localized_message_class
    }
}
