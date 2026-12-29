//! The Clan Faction Change window (K384 (5), built by best guess from the research K384.2,
//! `docs/phase-9/re-k384-2-clan-nation-name-change.md`; replaces K376 (3)'s refusal): `nation-change {action:
//! "price"}` is answered with the cost in the clan's donated Rise Cash and what the clan holds (catalog
//! `nation_change_price`, both guessed). Any other action (`confirm` by the research's guess) asks the clans' owner
//! for the change itself (K391 (2)): every member account moves to the other nation with the clan, all or nothing.

use ro_protocol::facts;
use ro_protocol::socketio::{NationChange, NationChangePrice};
use serde_json::Value;
use socketioxide::extract::SocketRef;

use super::SERVICE;
use super::seat::ClanSeat;
use super::service::ClanAct;
use crate::sio::{self, SioTap};

/// `action` of the price question (the literal of the client's emit).
const PRICE: &str = "price";

/// Whether `event` is this window's.
pub(super) fn takes(event: &str) -> bool {
    event == NationChange::EVENT
}

/// Carries out and answers one event of the window.
pub(super) async fn on_event(seat: &ClanSeat, tap: &SioTap, socket: &SocketRef, payload: Value) {
    let Some(request) = sio::decode::<NationChange>(tap, SERVICE, NationChange::EVENT, payload)
    else {
        return;
    };
    if request.action != PRICE {
        // The owner judges it; a refusal is a line of the game's chat window.
        seat.act(socket, Some(ClanAct::ChangeNation)).await;
        return;
    }
    let Some((character, service)) = seat.holder() else {
        return;
    };
    // Without a clan there is nothing to change: no answer, as the other clan windows.
    if let Some(clan) = service.clan(character).await {
        let reply =
            NationChangePrice::new(facts::SOCKETIO_CLAN_NATION_CHANGE_PRICE, clan.balances.cash);
        sio::emit(tap, socket, SERVICE, NationChangePrice::EVENT, &reply);
    }
}
