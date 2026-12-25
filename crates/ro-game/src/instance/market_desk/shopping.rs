//! Looking at a hired merchant and buying from it.
//!
//! **The list keeps its lines.** The client buys by the place of a line, so a viewer's list has the lines
//! it was opened with; one that is sold out becomes an empty record. A new list is sent when somebody else
//! bought, and never between a purchase of the viewer and its answer: the client takes the bought pieces
//! off the list it has by itself.

use jiff::Timestamp;
use ro_db::market::ListingId;
use ro_protocol::enums::EAuctionHouseErrorCode as Code;
use ro_protocol::ue::ObjectRef;
use ro_util::CharacterId;

use super::super::Instance;
use super::super::trade::RANGE_CM;
use super::{Asked, Paying};
use crate::server_zone::ServerZone;
use crate::social::market::{MerchantKey, MerchantKind};
use crate::social::{MarketCommand, SocialRefusal};
use crate::stall::Line;
use crate::stall::merchant::shown_line;
use crate::stall::wire::{StallCall, buy_failed, shown};
use crate::unit::PlayerId;

/// The merchant a player looks at.
#[derive(Debug)]
pub(super) struct View {
    owner: CharacterId,
    /// Which merchant of that owner.
    since: Timestamp,
    /// The listing at every place of the list.
    listings: Vec<ListingId>,
    /// The list as it was last sent.
    lines: Vec<Option<Line>>,
}

fn hired(owner: CharacterId) -> MerchantKey {
    MerchantKey {
        owner,
        kind: MerchantKind::Hired,
    }
}

/// The code a buyer hears.
pub(super) fn code_of(reason: SocialRefusal) -> Code {
    match reason {
        SocialRefusal::NotEnoughGold => Code::InsufficientBalance,
        SocialRefusal::NoListing => Code::ItemAlreadySolid,
        SocialRefusal::TooFewLeft => Code::ItemAmountInsufficient,
        SocialRefusal::PriceChanged => Code::ItemPriceIncorrect,
        SocialRefusal::OwnListing => Code::UserIncorrect,
        _ => Code::UpdatePazar,
    }
}

impl Instance {
    /// Whether the player `id` looks at a hired merchant.
    pub(in crate::instance) fn views_merchant(&self, id: PlayerId) -> bool {
        self.market
            .desks
            .get(&id)
            .is_some_and(|desk| desk.view.is_some())
    }

    /// Whether the player `id` lives and stands close enough to the merchant of `owner` (10 m, as for a
    /// trade).
    fn reaches_merchant(&self, id: PlayerId, owner: CharacterId) -> bool {
        let (Some(placed), Some(standing)) = (
            self.players.get(id),
            self.market.standing.get(&hired(owner)),
        ) else {
            return false;
        };
        let distance = placed.player.unit.position.distance(standing.position());
        !placed.player.is_dead()
            && !placed.is_leaving()
            && !placed.transfer_pending()
            && f64::from(distance) < f64::from(RANGE_CM)
    }

    /// `GetPazarOflineServer`: the player `id` looks at the merchant whose actor is `actor`. Nothing is
    /// answered where none is within reach, for the own one, and for the figure of orders, whose goods the
    /// marketplace lists.
    pub(in crate::instance) fn view_merchant(&mut self, id: PlayerId, actor: Option<&ObjectRef>) {
        let owner = actor.and_then(|actor| {
            self.market
                .standing
                .iter()
                .find(|(key, standing)| {
                    let guid = standing.net_guid();
                    key.kind == MerchantKind::Hired && guid.is_dynamic() && guid.0 == actor.net_guid
                })
                .map(|(key, _)| key.owner)
        });
        let may_view = owner.is_some_and(|owner| {
            self.reaches_merchant(id, owner)
                && self
                    .players
                    .get(id)
                    .is_some_and(|p| !p.player.is_busy() && p.player.character != owner)
        });
        let standing = owner
            .filter(|_| may_view)
            .and_then(|owner| self.market.standing.get(&hired(owner)));
        let Some(standing) = standing else {
            tracing::debug!(?id, "no merchant to look at");
            return;
        };
        let merchant = &standing.merchant;
        let items = &self.session.content.items;
        let (listings, lines): (Vec<_>, Vec<_>) = merchant
            .lines
            .iter()
            .filter_map(|line| Some((line.listing?, shown_line(line, items))))
            .unzip();
        let view = View {
            owner: merchant.key.owner,
            since: merchant.since,
            listings,
            lines: lines.clone(),
        };
        self.stop_viewing(id);
        self.market.desk(id).view = Some(view);
        let zone = self.server_zone_of(id);
        self.stall_record(id, shown(&lines, true, zone));
    }

    /// The server's local time of the player `id`, in which its records name the end of a timed item.
    fn server_zone_of(&self, id: PlayerId) -> ServerZone {
        self.players
            .get(id)
            .map(|placed| placed.player.server_zone)
            .unwrap_or_default()
    }

    /// The player `id` no longer looks at a merchant. A purchase under way goes on.
    pub(in crate::instance) fn stop_viewing_merchant(&mut self, id: PlayerId) {
        if let Some(desk) = self.market.desks.get_mut(&id) {
            desk.view = None;
        }
    }

    /// The list of the merchant the player `id` looks at follows what others bought; the view ends with the
    /// merchant and when the player walks away.
    pub(super) fn refresh_view(&mut self, id: PlayerId) {
        let Some(desk) = self.market.desks.get(&id) else {
            return;
        };
        let Some(view) = &desk.view else {
            return;
        };
        if matches!(desk.asked, Some(Asked::Buy(_))) {
            return;
        }
        let items = &self.session.content.items;
        let now: Option<Vec<Option<Line>>> = self
            .market
            .standing
            .get(&hired(view.owner))
            .filter(|standing| standing.merchant.since == view.since)
            .filter(|_| self.reaches_merchant(id, view.owner))
            .map(|standing| {
                let line_of = |listing: &ListingId| {
                    let mut lines = standing.merchant.lines.iter();
                    let line = lines.find(|line| line.listing == Some(*listing))?;
                    shown_line(line, items)
                };
                view.listings.iter().map(line_of).collect()
            });
        match now {
            None => {
                self.stop_viewing_merchant(id);
                self.stall_call(id, StallCall::ViewEnded);
            }
            Some(lines) if lines != view.lines => {
                let zone = self.server_zone_of(id);
                self.stall_record(id, shown(&lines, true, zone));
                if let Some(view) = &mut self.market.desk(id).view {
                    view.lines = lines;
                }
            }
            Some(_) => {}
        }
    }

    /// `ServerPazarSatinAlNative` of a player who looks at a hired merchant.
    pub(in crate::instance) fn buy_from_merchant(&mut self, id: PlayerId, line: i32, count: i32) {
        if let Err(code) = self.try_buy_from_merchant(id, line, count) {
            tracing::debug!(?id, line, count, ?code, "purchase at a merchant refused");
            self.stall_call(id, buy_failed(code));
        }
    }

    fn try_buy_from_merchant(&mut self, id: PlayerId, line: i32, count: i32) -> Result<(), Code> {
        let desk = self.market.desks.get(&id).ok_or(Code::ItemNotFound)?;
        let view = desk.view.as_ref().ok_or(Code::ItemNotFound)?;
        // Prices may only be agreed to by who has seen them (module documentation of `crate::stall`).
        let has_seen = self
            .udp_session(id)
            .is_none_or(|session| session.stall_list_seen());
        if desk.asked.is_some() || !has_seen {
            return Err(Code::UpdatePazar);
        }
        let index = usize::try_from(line).map_err(|_| Code::ItemNotFound)?;
        let count = u32::try_from(count).map_err(|_| Code::ItemAmountInsufficient)?;
        let listing = *view.listings.get(index).ok_or(Code::ItemNotFound)?;
        let line = view
            .lines
            .get(index)
            .copied()
            .flatten()
            .ok_or(Code::ItemAlreadySolid)?;
        if count == 0 || count > line.left {
            return Err(Code::ItemAmountInsufficient);
        }
        let placed = self.players.get(id).ok_or(Code::ItemNotFound)?;
        if !self.reaches_merchant(id, view.owner) {
            return Err(Code::ItemNotFound);
        }
        if placed.player.is_busy() {
            return Err(Code::UpdatePazar);
        }
        let seen = placed.social.market_version();
        let command = MarketCommand::Buy {
            listing,
            count,
            unit_price: line.price,
        };
        let paying = Paying {
            seen,
            is_paying: false,
        };
        if !self.ask(id, command, Asked::Buy(paying)) {
            return Err(Code::UpdatePazar);
        }
        Ok(())
    }

    /// The place in the list of the player `id` of the listing it is about to pay for.
    pub(in crate::instance) fn line_viewed(
        &self,
        id: PlayerId,
        listing: ListingId,
    ) -> Option<usize> {
        let view = self.market.desks.get(&id)?.view.as_ref()?;
        view.listings.iter().position(|other| *other == listing)
    }
}
