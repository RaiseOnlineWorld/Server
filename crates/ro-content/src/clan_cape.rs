//! The capes a clan can wear (`content.clan_cape`, the client's `DT_CloakSkinBonusTable`, Phase 6 Task 13;
//! `docs/data/tables/clan_cape.md`).

use std::collections::BTreeMap;

use ro_protocol::enums::{Nation, SpinBoardPriceType};

/// The numbers above this one are shown to nation 1, the others to nation 2 (client window `Cape_Wd`).
const NATION_SPLIT: i16 = 100;

/// A cape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClanCape {
    /// The lowest grade of a clan that wears it.
    pub required_grade: i16,
    /// How much it costs.
    pub price: i64,
    /// In what. `PriceNone`: nobody sells it.
    pub pay_type: SpinBoardPriceType,
}

/// The capes by number.
#[derive(Debug, Clone, Default)]
pub struct ClanCapeTable(BTreeMap<i16, ClanCape>);

impl ClanCapeTable {
    /// The table of `(cape_id, cape)` rows.
    pub fn new(rows: impl IntoIterator<Item = (i16, ClanCape)>) -> Self {
        Self(rows.into_iter().collect())
    }

    /// The cape with the number `id`.
    pub fn get(&self, id: i16) -> Option<&ClanCape> {
        self.0.get(&id)
    }

    /// The capes a clan of `nation` (`Nation`) sees and somebody sells.
    pub fn for_sale(&self, nation: i32) -> impl Iterator<Item = (i16, &ClanCape)> {
        self.0
            .iter()
            .filter(move |(id, cape)| Self::suits(**id, nation) && cape.is_sold())
            .map(|(id, cape)| (*id, cape))
    }

    /// Whether the cape `id` belongs to `nation`.
    pub fn suits(id: i16, nation: i32) -> bool {
        let of = if id > NATION_SPLIT {
            Nation::Karus
        } else {
            Nation::Elmorad
        };
        i32::from(u8::from(of)) == nation
    }

    /// Number of capes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl ClanCape {
    /// Whether a clan can pay it: a clan has no experience, and 69 of the client's rows name no price.
    pub fn is_sold(&self) -> bool {
        self.price > 0
            && matches!(
                self.pay_type,
                SpinBoardPriceType::PriceGold
                    | SpinBoardPriceType::PriceBattlePoint
                    | SpinBoardPriceType::PriceRiseCash
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nation_sees_its_own_capes_with_a_price() {
        let cape = |price, pay_type| ClanCape {
            required_grade: 1,
            price,
            pay_type,
        };
        let table = ClanCapeTable::new([
            (1, cape(100, SpinBoardPriceType::PriceGold)),
            (2, cape(0, SpinBoardPriceType::PriceNone)),
            (100, cape(5, SpinBoardPriceType::PriceExperience)),
            (101, cape(300, SpinBoardPriceType::PriceRiseCash)),
        ]);
        let of = |nation| -> Vec<i16> { table.for_sale(nation).map(|(id, _)| id).collect() };
        assert_eq!((of(1), of(2)), (vec![101], vec![1]));
        assert_eq!(table.len(), 4);
    }
}
