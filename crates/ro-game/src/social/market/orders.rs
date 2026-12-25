//! The orders of the marketplace (Phase 6 Task 17): sales and buy orders a player makes in the window of
//! the marketplace, all of one kind and at once.
//!
//! **They stand in the world** like a merchant: the official server puts a figure of the player where it
//! made them (`MerchantProxyLite_C`), which stays when the player goes on and shows what is still open. The
//! place is stored with the orders; the figure is published with the merchants ([`super::merchant`]).
//!
//! **How many** is a matter of the premium at the moment they are made ([`OrderTerms`], which the instance
//! gives); when the premium ends, open orders stay.

use jiff::Timestamp;
use ro_db::MarketRepo;
use ro_db::market::{ListingKind, ListingRow, MarketChange, PlaceRow};
use ro_util::CharacterId;

use super::judge::{Judged, pays};
use super::listing::{Draft, NewLines, ends};
use super::merchant::Spot;
use super::{Market, MarketNote, OrderTerms};
use crate::social::SocialRefusal;

/// Orders to make.
#[derive(Debug, Clone, PartialEq)]
pub struct NewOrders {
    /// What is sold or wanted.
    pub lines: NewLines,
    /// Where the player stands.
    pub spot: Spot,
    /// The conditions.
    pub terms: OrderTerms,
}

impl<R: MarketRepo + 'static> Market<R> {
    pub(super) fn offer(&self, by: CharacterId, new: NewOrders, at: Timestamp) -> Judged {
        let NewOrders { lines, spot, terms } = new;
        let kind = match lines {
            NewLines::Sells(_) => ListingKind::Sale,
            NewLines::Buys(_) => ListingKind::BuyOrder,
        };
        let ends = ends(at, terms.lasts).ok_or(SocialRefusal::Invalid)?;
        let own = self.own(by);
        let open: Vec<&ListingRow> = own.orders(kind).collect();
        let Draft { lines, goods, side } = self.draft(by, lines, &open, ends)?;
        if open.len().saturating_add(lines.len()) > terms.open_limit {
            return Err(SocialRefusal::TooManyOrders);
        }
        let place = PlaceRow {
            owner: by,
            zone_id: spot.zone.0,
            channel: spot.channel,
            position: spot.position,
            yaw: spot.yaw,
            name: spot.name,
            race: spot.race,
        };
        let change = MarketChange::List {
            stall: None,
            place: Some(place),
            lines,
        };
        let note = MarketNote {
            by,
            at,
            change,
            goods,
        };
        pays(side, note)
    }
}
