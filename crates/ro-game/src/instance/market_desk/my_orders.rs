//! The window of the My Orders box ([`crate::stall::my_orders`]): its list, and taking entries out of it.
//!
//! "Take all" sends one request per entry at once. They wait here in their order, and each goes to the
//! market when the one before it has ended, so a full bag refuses one entry and not the rest: gold needs no
//! place.

use ro_protocol::ue::ObjectRef;

use super::super::Instance;
use super::Asked;
use crate::moderation::punishment::Forbidden;
use crate::npc_interaction::{NpcActorRef, NpcFunction, gate};
use crate::social::{MarketCommand, SocialRefusal};
use crate::stall::my_orders::{Told, box_list};
use crate::unit::PlayerId;

/// A request to take an entry, as the client sent it.
#[derive(Debug, Clone, Copy)]
pub(in crate::instance) struct TakeRequest<'r> {
    pub(in crate::instance) npc: Option<&'r ObjectRef>,
    pub(in crate::instance) place: i32,
    pub(in crate::instance) item: i32,
    pub(in crate::instance) amount: i32,
    pub(in crate::instance) is_marketplace: bool,
}

impl Instance {
    /// `ServerGetofflineinventory`.
    pub(in crate::instance) fn ask_box(&mut self, id: PlayerId) {
        self.market.desk(id).wants_box = true;
    }

    /// The list holds a part of a very full box: once everything in it is taken, the next part comes.
    pub(super) fn show_rest_of_box(&mut self, id: PlayerId) {
        let (Some(placed), Some(desk)) = (self.players.get(id), self.market.desks.get(&id)) else {
            return;
        };
        let claims = &placed.social.market().claims;
        let is_through = !desk
            .told
            .iter()
            .any(|told| claims.contains_key(&told.claim));
        if is_through && !claims.is_empty() {
            self.show_box(id);
        }
    }

    /// The player `id` sees its box. The places of an older list mean nothing from now on.
    pub(super) fn show_box(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let (call, told) = box_list(
            placed.social.market(),
            &self.session.content.items,
            placed.player.server_zone,
        );
        let desk = self.market.desk(id);
        // What it still wants to take is found again in the new list.
        let wanted: Vec<_> = desk
            .takes
            .iter()
            .filter_map(|place| desk.told.get(*place).map(|told| told.claim))
            .collect();
        desk.takes = wanted
            .into_iter()
            .filter_map(|claim| told.iter().position(|told| told.claim == claim))
            .collect();
        desk.told = told;
        self.stall_call(id, call);
    }

    /// `ServerGetOfflineInventorySlotItem`: the player `id` wants the entry it saw at a place of the list.
    pub(in crate::instance) fn take_from_box(&mut self, id: PlayerId, request: TakeRequest<'_>) {
        if let Err(why) = self.try_take_from_box(id, request) {
            self.service_line(id, why, false);
        }
    }

    fn try_take_from_box(
        &mut self,
        id: PlayerId,
        request: TakeRequest<'_>,
    ) -> Result<(), &'static str> {
        let placed = self.players.get(id).ok_or("You are not here.")?;
        if request.is_marketplace {
            // Only the client says which window it is; the NPC's gate asks the same.
            let player = &placed.player;
            if player.is_dead() || player.is_occupied() || player.trading() {
                return Err("You cannot take this here.");
            }
        } else {
            let npc = request.npc.cloned().unwrap_or_else(|| ObjectRef::new(0));
            let mechanics = &self.session.content.mechanics;
            let function = NpcFunction::MyOrders;
            // A take under way makes the player busy; the requests of one burst wait for it.
            let is_burst = self.waits_for_market(id) || placed.player.has_pending_txn();
            let served = gate(placed, &NpcActorRef(npc), function, &self.view(), mechanics);
            if let Err(refusal) = served {
                let is_busy = matches!(refusal, crate::npc_interaction::InteractionRefusal::Busy);
                if !(is_busy && is_burst) {
                    tracing::debug!(?id, %refusal, "box not opened");
                    return Err("You cannot take this here.");
                }
            }
        }
        let gone = SocialRefusal::NoClaim.text();
        let desk = self.market.desks.get_mut(&id).ok_or(gone)?;
        let place = usize::try_from(request.place).map_err(|_| gone)?;
        let told = desk.told.get(place).ok_or(gone)?;
        // The client says what it saw there; an older list than the last one sent is no agreement.
        if (told.item.item_num, told.item.amount) != (request.item, request.amount) {
            return Err(gone);
        }
        let is_under_way = matches!(&desk.asked, Some(Asked::Take(now)) if now.claim == told.claim);
        if is_under_way || desk.takes.contains(&place) {
            return Ok(());
        }
        desk.takes.push_back(place);
        Ok(())
    }

    /// The next entry the player `id` wants, once nothing else of it is under way.
    pub(super) fn next_take(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.player.has_pending_txn() || placed.transfer_pending() || placed.is_leaving() {
            return;
        }
        let is_banned = self.forbids(id, Forbidden::Merchant);
        let own = placed.social.market();
        let Some(desk) = self.market.desks.get_mut(&id) else {
            return;
        };
        if is_banned {
            // Asked for before the punishment began.
            desk.takes.clear();
        }
        if desk.asked.is_some() {
            return;
        }
        let mut next: Option<(usize, Told)> = None;
        while let Some(place) = desk.takes.pop_front() {
            // Gone meanwhile (its time was over): nothing to ask for.
            let told = desk.told.get(place);
            if let Some(told) = told.filter(|told| own.claims.contains_key(&told.claim)) {
                next = Some((place, told.clone()));
                break;
            }
        }
        let Some((place, told)) = next else {
            return;
        };
        let command = MarketCommand::Collect { claim: told.claim };
        if !self.ask(id, command, Asked::Take(told)) {
            // The queue of the market is full: again on the next tick.
            self.market.desk(id).takes.push_front(place);
        }
    }
}
