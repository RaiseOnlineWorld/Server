//! The spin board's wheels over the zone UDP: `Server_GetSpinboardGroups`, which the GameRAP self page sends when
//! it opens (RE 7-32, `docs/phase-7/re-events.md`), is answered with `Client_GetSpinboardGroups`. Its
//! `GroupDetails` are `SpinBoardSpinGroupInfo` (`docs/phase-9/re-g3-g4-luckydraw-spinboard-gifts.md`): each offered
//! wheel with its number, name, currency and the price of one spin, as `content.spin_board_group` holds them.

use ro_content::spin_board::{SpinBoardTable, SpinCurrency, SpinGroup};
use ro_protocol::FString;
use ro_protocol::enums::SpinBoardPriceType;
use ro_protocol::rpcs::social_system_component_c::ClientGetSpinboardGroupsParams;
use ro_protocol::structs::SpinBoardSpinGroupInfo;

/// The client's currency of a wheel.
const fn price_type(currency: SpinCurrency) -> SpinBoardPriceType {
    match currency {
        SpinCurrency::Gold => SpinBoardPriceType::PriceGold,
        SpinCurrency::Experience => SpinBoardPriceType::PriceExperience,
        SpinCurrency::BattlePoint => SpinBoardPriceType::PriceBattlePoint,
        SpinCurrency::RiseCash => SpinBoardPriceType::PriceRiseCash,
    }
}

fn group(wheel: &SpinGroup) -> SpinBoardSpinGroupInfo {
    SpinBoardSpinGroupInfo {
        group_type: i32::from(wheel.group_type),
        group_name: FString::new(&wheel.name),
        req_price_type: price_type(wheel.currency),
        // A price beyond the wire's `i32` is shown as the largest one; the spin itself takes the stored price.
        req_price: i32::try_from(wheel.price).unwrap_or(i32::MAX),
    }
}

/// The answer to `Server_GetSpinboardGroups`: the offered wheels by number; none when the board is off.
pub fn groups_answer(table: &SpinBoardTable) -> ClientGetSpinboardGroupsParams {
    ClientGetSpinboardGroupsParams {
        group_details: Some(table.offered().map(group).collect()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    /// Every currency has its client value, and a price beyond the wire is shown as the largest.
    #[test]
    fn a_wheel_is_shown_with_its_currency_and_price() {
        for (currency, shown) in [
            (SpinCurrency::Gold, SpinBoardPriceType::PriceGold),
            (
                SpinCurrency::Experience,
                SpinBoardPriceType::PriceExperience,
            ),
            (
                SpinCurrency::BattlePoint,
                SpinBoardPriceType::PriceBattlePoint,
            ),
            (SpinCurrency::RiseCash, SpinBoardPriceType::PriceRiseCash),
        ] {
            assert_eq!(price_type(currency), shown);
        }
        let wheel = SpinGroup {
            group_type: 5,
            name: "Coin Spin".to_owned(),
            currency: SpinCurrency::Gold,
            price: 5_000_000,
            required_empty_weight: 0,
            requires_premium: false,
            required_level: 80,
            daily_spin_limit: Some(50),
            is_enabled: true,
            items: Vec::new(),
        };
        let shown = group(&wheel);
        assert_eq!(
            (shown.group_type, shown.req_price, shown.req_price_type),
            (5, 5_000_000, SpinBoardPriceType::PriceGold)
        );
        assert_eq!(shown.group_name, FString::new("Coin Spin"));
        let rich = SpinGroup {
            price: i64::MAX,
            ..wheel
        };
        assert_eq!(group(&rich).req_price, i32::MAX);
    }

    /// An empty board answers with an empty list, never an unset one.
    #[test]
    fn an_empty_board_answers_with_no_wheel() {
        let answer = groups_answer(&SpinBoardTable::default());
        assert_eq!(answer.group_details.unwrap().len(), 0);
    }
}
