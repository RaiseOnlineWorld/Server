//! The figures that stand in the world without their players (Phase 6 Tasks 16b and 17;
//! `docs/phase-6/re-market.md`): their actors, and their goods as a viewer and a passer-by see them.
//!
//! | What | Actor | A click |
//! |---|---|---|
//! | a hired merchant | `MerchantProxy_C`, a child of `BP_NPC_Base_C`, NPC [`HIRED_NPC`] | asks for its goods (`GetPazarOflineServer`) |
//! | the orders of the marketplace | `MerchantProxyLite_C` | opens the marketplace's window for that player |
//!
//! No capture shows a `MerchantProxy_C`: its layout is computed from the client files, and what it sends
//! beside its goods is what every captured actor of its parent class sends (`guessed`). It has no actor id of
//! the zone's TCP records: nothing attacks it and no record names it.

use std::sync::Arc;

use glam::Vec3;
use jiff::SignedDuration;
use ro_content::{ItemDef, ItemTable, PremiumKind};
use ro_net_ue::NetGuid;
use ro_protocol::FString;
use ro_protocol::enums::{ClassRace, EMovementMode, ENetRole, EPazarOpType, EPremiumType};
use ro_protocol::facts;
use ro_protocol::rpcs::{merchant_proxy_c as hired, merchant_proxy_lite_c as lite};
use ro_protocol::structs::PazarPreview;
use ro_protocol::udp::{MerchantProxyCRep, MerchantProxyLiteCRep};
use ro_protocol::ue::ObjectRef;
use ro_util::NpcId;

use super::Line;
use super::wire::{StallCall, preview};
use crate::item::{Container, SlotRef};
use crate::npc::NpcNet;
use crate::player::PlayerError;
use crate::premium::Premiums;
use crate::social::market::{Merchant, MerchantKind, MerchantLine};

/// The NPC a hired merchant is (`SpawnSSid`, server half of `ServerPazarKurNative` in the client).
pub const HIRED_NPC: NpcId = NpcId(8032);

/// How long a hired merchant stands with a premium that extends it, in hours (PN 14.0.0).
const LONG_HOURS: i64 = 24;
/// With the Elite premium or none (PN 14.0.0).
const SHORT_HOURS: i64 = 8;

/// How long a merchant stands whose owner has the premium `active`: 24 hours with Craft, Battle, Farm and
/// XP (PN 14.0.0) and with Royal (`guessed`), 8 hours with Elite, none, or one of the old premiums the
/// client's enum lacks (`guessed`).
pub fn merchant_time(active: Option<PremiumKind>) -> SignedDuration {
    let kind = active.and_then(|kind| EPremiumType::try_from(kind.0).ok());
    let hours = match kind {
        Some(
            EPremiumType::RoyalPremium
            | EPremiumType::FarmPremium
            | EPremiumType::XpPremium
            | EPremiumType::BattlePremium
            | EPremiumType::CraftPremium,
        ) => LONG_HOURS,
        Some(EPremiumType::ElitePremium | EPremiumType::None) | None => SHORT_HOURS,
    };
    SignedDuration::from_hours(hours)
}

/// How long a merchant of an owner with `premiums` stands when it is hired at `now_s` (Unix seconds): its
/// active premium counts only while it has not ended, also before the pass that removes it (P9-436, as the
/// marketplace's order terms).
pub fn merchant_time_of(premiums: &Premiums, now_s: i64) -> SignedDuration {
    let active = premiums
        .active()
        .filter(|entry| !entry.has_ended(now_s))
        .map(|entry| entry.kind);
    merchant_time(active)
}

/// The line `line` of a merchant for the records of a stall. Its slot means nothing: the records number
/// the lines by their place.
pub fn shown_line(line: &MerchantLine, items: &ItemTable) -> Option<Line> {
    let is_stack = items
        .get(line.item.item)
        .and_then(ItemDef::stack_limit)
        .is_some();
    Some(Line {
        at: SlotRef::new(Container::Inventory, 0)?,
        item: line.item,
        is_stack,
        left: line.item.amount,
        price: line.price,
    })
}

/// The network side of a figure.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// A hired merchant: an NPC's NetGUIDs and its health, if the content knows it.
    Hired(NpcNet, Option<i32>),
    /// The figure of orders: its NetGUID.
    Orders(NetGuid),
}

impl Body {
    /// The NetGUID of the actor; [`NetGuid::NULL`] in an instance without a world.
    pub fn net_guid(&self) -> NetGuid {
        match self {
            Self::Hired(net, _) => net.net_guid,
            Self::Orders(guid) => *guid,
        }
    }
}

/// A figure of this instance.
#[derive(Debug)]
pub struct Standing {
    /// What the market published of it.
    pub merchant: Arc<Merchant>,
    /// Its actor.
    pub body: Body,
    /// The goods above it.
    pub preview: Vec<PazarPreview>,
    /// The pawn of its owner while that plays in this instance; else [`NetGuid::NULL`].
    pub owner_pawn: NetGuid,
}

impl Standing {
    /// The merchant `merchant` as the actor `body`.
    pub fn new(merchant: Arc<Merchant>, body: Body, items: &ItemTable) -> Self {
        let mut standing = Self {
            preview: Vec::new(),
            merchant,
            body,
            owner_pawn: NetGuid::NULL,
        };
        standing.preview = standing.goods(items);
        standing
    }

    /// The NetGUID of its actor.
    pub fn net_guid(&self) -> NetGuid {
        self.body.net_guid()
    }

    /// Whether `now` is the same figure with other goods, and no new one of the same player. The oldest open
    /// order may go; a merchant opened anew is another one.
    pub fn is_still(&self, now: &Merchant) -> bool {
        let then = &self.merchant;
        let same_time = then.key.kind == MerchantKind::Orders || then.since == now.since;
        same_time && (then.key, then.is_buying) == (now.key, now.is_buying) && then.spot == now.spot
    }

    /// The call that tells who sees it of its goods.
    pub fn preview_call(&self) -> StallCall {
        let (owner, goods) = (self.merchant.key.owner, Some(self.preview.clone()));
        match self.body {
            Body::Hired(..) => StallCall::HiredPreview(
                owner,
                hired::MultiCastPazarPreviewParams {
                    pazar_preview_item: goods,
                },
            ),
            Body::Orders(_) => StallCall::OrdersPreview(
                owner,
                lite::UpdatePazarPreviewParams {
                    new_pazar_preview: goods,
                },
            ),
        }
    }

    /// What stands above it now.
    pub fn goods(&self, items: &ItemTable) -> Vec<PazarPreview> {
        let lines: Vec<_> = self
            .merchant
            .lines
            .iter()
            .map(|line| shown_line(line, items))
            .collect();
        preview(&lines).unwrap_or_else(|error: PlayerError| {
            // A price is far below the field's limit (`MarketRules::total_max`).
            tracing::error!(%error, "goods of a merchant not shown");
            Vec::new()
        })
    }

    /// Where it stands.
    pub fn position(&self) -> Vec3 {
        self.merchant.spot.position.as_vec3()
    }

    /// Its facing in degrees.
    pub fn yaw_deg(&self) -> f32 {
        self.merchant.spot.yaw
    }

    /// Writes the state of a hired merchant (R-ARCH-4): what a spawned NPC of its parent class sends
    /// ([`crate::npc::Npc::replicate`]) and the goods, which only the open carries (`COND_InitialOnly`).
    pub fn replicate_hired(&self, rep: &mut MerchantProxyCRep) {
        let Body::Hired(net, health) = &self.body else {
            return;
        };
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.owner.set(ObjectRef::new(net.controller.0));
        rep.controller.set(ObjectRef::new(net.controller.0));
        rep.instigator.set(ObjectRef::new(net.net_guid.0));
        rep.b_proxy_is_character_movement_active
            .set(facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE);
        rep.replicated_movement_mode
            .set(u8::from(EMovementMode::MoveWalking));
        rep.spawn_s_sid.set(HIRED_NPC.0);
        if let Some(health) = health {
            rep.hp.set(*health);
            rep.max_hp.set(*health);
        }
        if rep.pazar_preview_item.value() != Some(&self.preview) {
            rep.pazar_preview_item.set(self.preview.clone());
        }
    }

    /// Writes the state of the figure of orders (R-ARCH-4): the fields and only the fields the captured opens
    /// carry, in both builds. `Instigator` is the pawn of the owner while that is in the world, else null
    /// (recording of 2026-12-22: 50 of 387 name one).
    pub fn replicate_orders(&self, rep: &mut MerchantProxyLiteCRep) {
        let spot = &self.merchant.spot;
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.instigator.set(ObjectRef::new(self.owner_pawn.0));
        rep.player_id
            .set(i32::try_from(self.merchant.key.owner.0).unwrap_or_default());
        let race = u8::try_from(spot.race)
            .ok()
            .and_then(|race| ClassRace::try_from(race).ok());
        // The engine sends no value equal to the class default: race 0 (`HumanWarriorFemale`) is in none of
        // the recorded opens, every other one is.
        if let Some(race) = race
            && (race != ClassRace::HumanWarriorFemale || rep.player_race.value().is_some())
        {
            rep.player_race.set(race);
        }
        rep.player_name.set(FString::new(&spot.name));
        if rep.pazar_preview_item.value() != Some(&self.preview) {
            rep.pazar_preview_item.set(self.preview.clone());
        }
        rep.pazar_type.set(if self.merchant.is_buying {
            EPazarOpType::BuyPazar
        } else {
            EPazarOpType::SellPazar
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::market::{MerchantKey, Spot};

    #[test]
    fn the_premium_decides_how_long_a_merchant_stands() {
        let hours = |kind| merchant_time(kind).as_hours();
        assert_eq!(hours(None), 8);
        // Elite 1; Royal, Farm, XP, Battle, Craft 2 to 6; the old ones 200 and 201.
        assert_eq!(hours(Some(PremiumKind(1))), 8);
        for kind in 2..=6 {
            assert_eq!(hours(Some(PremiumKind(kind))), 24, "{kind}");
        }
        assert_eq!(hours(Some(PremiumKind(200))), 8);
    }

    /// P9-436: a premium past its end gives the short time, also before the pass that removes it.
    #[test]
    fn an_ended_premium_gives_the_short_time() {
        use jiff::Timestamp;
        use ro_db::AccountPremium;
        const NOW: i64 = 1_000_000;
        let craft = Premiums::from_stored(
            &[AccountPremium {
                premium_type: 6,
                active_server: 0,
                expires_at: Timestamp::from_second(NOW + 60).unwrap_or(Timestamp::UNIX_EPOCH),
                is_active: true,
            }],
            NOW,
            crate::server_number::ServerNumber::DEVELOPMENT,
        );
        assert_eq!(merchant_time_of(&craft, NOW).as_hours(), 24);
        assert_eq!(merchant_time_of(&craft, NOW + 60).as_hours(), 8);
        assert_eq!(merchant_time_of(&Premiums::default(), NOW).as_hours(), 8);
    }

    /// As recorded: 5 opens of 2026-12-22 come without the race, all others with it.
    #[test]
    fn the_race_that_is_the_default_is_not_sent() {
        for (race, sent) in [
            (0, None),
            (1, Some(ClassRace::HumanWarriorMale)),
            (10, Some(ClassRace::HumanWarriorBarbar)),
        ] {
            let standing = figure(MerchantKind::Orders, race, Body::Orders(NetGuid(12)));
            let mut rep = MerchantProxyLiteCRep::default();
            standing.replicate_orders(&mut rep);
            assert_eq!(rep.player_race.value(), sent.as_ref(), "{race}");
        }
    }

    /// A new merchant on the same spot is another actor; an order fewer is not.
    #[test]
    fn a_figure_is_known_again() {
        let later = |of: &Standing| Merchant {
            since: jiff::Timestamp::from_second(9).unwrap_or_default(),
            ..Merchant::clone(&of.merchant)
        };
        let orders = figure(MerchantKind::Orders, 1, Body::Orders(NetGuid(12)));
        assert!(orders.is_still(&later(&orders)));
        let hired = figure(MerchantKind::Hired, 1, Body::Hired(NpcNet::default(), None));
        assert!(!hired.is_still(&later(&hired)));
        assert!(hired.is_still(&hired.merchant));
        let buying = Merchant {
            is_buying: true,
            ..Merchant::clone(&orders.merchant)
        };
        assert!(!orders.is_still(&buying));
    }

    #[test]
    fn a_hired_merchant_is_an_npc_with_goods() {
        let net = NpcNet {
            net_guid: NetGuid(12),
            controller: NetGuid(14),
            behavior: NetGuid(16),
            ..NpcNet::default()
        };
        let standing = figure(MerchantKind::Hired, 1, Body::Hired(net, Some(500)));
        let mut rep = MerchantProxyCRep::default();
        standing.replicate_hired(&mut rep);
        assert_eq!(rep.spawn_s_sid.value(), Some(&8032));
        assert_eq!(rep.owner.value(), Some(&ObjectRef::new(14)));
        assert_eq!(
            (rep.hp.value(), rep.max_hp.value()),
            (Some(&500), Some(&500))
        );
        assert_eq!(rep.pazar_preview_item.value(), Some(&Vec::new()));
        assert_eq!(rep.i_rep.value(), None, "no actor id");
    }

    fn figure(kind: MerchantKind, race: i32, body: Body) -> Standing {
        let owner = ro_util::CharacterId(7);
        let merchant = Merchant {
            key: MerchantKey { owner, kind },
            spot: Spot {
                zone: ro_util::ZoneId(1),
                channel: 1,
                position: glam::IVec3::ZERO,
                yaw: 0.0,
                name: "Seller".to_owned(),
                race,
            },
            is_buying: false,
            since: jiff::Timestamp::UNIX_EPOCH,
            lines: Vec::new(),
        };
        Standing::new(Arc::new(merchant), body, &ItemTable::default())
    }
}
