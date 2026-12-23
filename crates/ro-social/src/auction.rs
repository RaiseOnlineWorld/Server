//! The auction (pazar) half of the chat+auction listener (K22 stub; routed here by the `Host`
//! header, see [`crate::chat`]).
//!
//! `pazarItems` (the socket's session binding; `binds_session` by `session_key` is our choice, the
//! prototype binds by `character_id`) is checked against its cataloged shape and logged by shape:
//! the stub keeps no binding. `pazarMessage` with `MessageType` open is answered with the empty
//! stall list for a known `PazarType`; close gets no reply. Every other event is logged by name.

use ro_protocol::socketio::{PazarItems, PazarMessage, PazarMessageReply, Service};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use crate::sio::{self, SioTap};

/// The service name of auction log lines.
pub(crate) const SERVICE: &str = "auction";

/// Handles one auction event.
pub(crate) fn on_event(tap: &SioTap, socket: &SocketRef, event: &str, payload: Value) {
    match event {
        PazarItems::EVENT => {
            // The shape names the session_key key, never its value (R-SEC-1).
            if sio::decode::<PazarItems>(tap, SERVICE, PazarItems::EVENT, payload.clone()).is_some()
            {
                sio::accepted(SERVICE, PazarItems::EVENT, &payload);
            }
        }
        PazarMessage::EVENT => {
            if let Some(message) =
                sio::decode::<PazarMessage>(tap, SERVICE, PazarMessage::EVENT, payload)
            {
                pazar_message(tap, socket, &message);
            }
        }
        other => sio::ignored(
            tap,
            SERVICE,
            Service::ChatAuction.client_events(),
            other,
            &payload,
        ),
    }
}

fn pazar_message(tap: &SioTap, socket: &SocketRef, message: &PazarMessage) {
    match message.message_type {
        PazarMessage::MESSAGE_TYPE_OPEN => match message.pazar_type {
            Some(
                pazar_type @ (PazarMessage::PAZAR_TYPE_OWN_STALL
                | PazarMessage::PAZAR_TYPE_PLAYER_STALL),
            ) => {
                let reply = PazarMessageReply::new(Vec::new(), pazar_type);
                sio::emit(tap, socket, SERVICE, PazarMessageReply::EVENT, &reply);
            }
            _ => tracing::debug!(
                service = SERVICE,
                pazar_type = ?message.pazar_type,
                "pazarMessage open without a known PazarType, no reply"
            ),
        },
        PazarMessage::MESSAGE_TYPE_CLOSE => {}
        other => tracing::debug!(
            service = SERVICE,
            message_type = other,
            "pazarMessage with an unknown MessageType, no reply"
        ),
    }
}
