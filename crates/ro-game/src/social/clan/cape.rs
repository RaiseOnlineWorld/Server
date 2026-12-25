//! The cape of a clan (Phase 6 Task 13): the leader buys it out of the clan's balances at the client's own
//! price, checked here. Whoever sees a member sees the cape: it is part of the projection
//! ([`super::ClanTag`]), and so of the record a later joiner gets.
//!
//! A cape bought before is paid again (`guessed`): the clan keeps one number, not a wardrobe.

use jiff::Timestamp;
use ro_content::ClanCapeTable;
use ro_db::clan::{Balances, ClanChange, ClanCurrency};
use ro_protocol::enums::SpinBoardPriceType;
use ro_util::CharacterId;

use super::building::covers;
use super::rights::ClanRight;
use super::{Clans, Judged, alone};
use crate::social::SocialRefusal;

impl<R> Clans<R> {
    pub(super) fn buy_cape(
        &self,
        by: CharacterId,
        id: i16,
        at: Timestamp,
    ) -> Result<Judged, SocialRefusal> {
        let clan = &self.with_right(by, ClanRight::Look)?.clan;
        let cape = self
            .content
            .clan_capes
            .get(id)
            .filter(|cape| cape.is_sold() && ClanCapeTable::suits(id, clan.nation))
            .ok_or(SocialRefusal::NoSuchCape)?;
        if clan.cape_id == Some(id) {
            return Err(SocialRefusal::HasCape);
        }
        if clan.grade < cape.required_grade {
            return Err(SocialRefusal::GradeTooLow);
        }
        let currency = match cape.pay_type {
            SpinBoardPriceType::PriceGold => ClanCurrency::Gold,
            SpinBoardPriceType::PriceBattlePoint => ClanCurrency::BattlePoints,
            SpinBoardPriceType::PriceRiseCash => ClanCurrency::Cash,
            _ => return Err(SocialRefusal::NoSuchCape),
        };
        let price = Balances::of(currency, cape.price);
        covers(clan.balances, price)?;
        let change = ClanChange::Cape {
            clan: clan.id,
            by,
            from: clan.cape_id,
            to: id,
            price,
        };
        Ok(alone(change, at))
    }
}
