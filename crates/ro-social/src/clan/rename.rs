//! The window that gives a clan another name (K384 (5), K392): `clan-name-change` asks the price
//! (`{action: "price", self: "clanname"}`) or names the new name (`{name}`), which the clan pays with 2,750 of its
//! donated Rise Cash (official forum guide); `clan-name-change-item` names it with the Clan Name Change Scroll, which
//! the change uses up. The new name shows some minutes later (the clans' owner). The shape of the price answer is
//! guessed (catalog `clan_name_change_price`).

use ro_protocol::facts;
use ro_protocol::socketio::{ClanNameChange, ClanNameChangeItem, ClanNameChangePrice};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::seat::ClanSeat;
use super::service::ClanAct;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// `action` of the price question (the literal of the client's emit).
const PRICE: &str = "price";

/// Whether `event` is one of this window's.
pub(super) fn takes(event: &str) -> bool {
    event == ClanNameChange::EVENT || event == ClanNameChangeItem::EVENT
}

/// Carries out and answers one event of the window.
pub(super) async fn on_event(
    seat: &ClanSeat,
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
) {
    let act = if event == ClanNameChangeItem::EVENT {
        let Some(request) =
            sio::decode::<ClanNameChangeItem>(tap, SERVICE, ClanNameChangeItem::EVENT, payload)
        else {
            return;
        };
        ClanAct::RenameWithItem(request.name)
    } else {
        let Some(request) =
            sio::decode::<ClanNameChange>(tap, SERVICE, ClanNameChange::EVENT, payload)
        else {
            return;
        };
        match (request.action.as_deref(), request.name) {
            (Some(PRICE), _) => {
                let reply = ClanNameChangePrice::new(facts::SOCKETIO_CLAN_NAME_CHANGE_PRICE);
                sio::emit(tap, socket, SERVICE, ClanNameChangePrice::EVENT, &reply);
                return;
            }
            (None, Some(name)) => ClanAct::Rename(name),
            _ => {
                SocialViolation::Malformed.record(SERVICE, &socket.id, "clan name change");
                return;
            }
        }
    };
    seat.act(socket, Some(act)).await;
}
