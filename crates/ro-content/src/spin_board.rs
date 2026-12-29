//! The spin board (Phase 7 Task 28): what a wheel costs, who may spin it and what lies on it
//! (`content.spin_board_group`, `content.spin_board_item`).
//!
//! The tables are operator data, so every row is checked here ([`SpinBoardProblem`]); a group that is
//! switched off is checked too, so that switching it on cannot stop the server. An item's weight is
//! relative: its chance is weight / sum of the group, whatever the sum is.
//!
//! **A wheel that is on costs gold, experience or battle points and holds items for the bag, each in one slot**:
//! that is what the server can pay (experience and battle points since P9-481), and a prize that needed more room
//! than was asked for could be refused after the draw. Rise Cash is the account's and is not taken here.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use ro_protocol::enums::SpinBoardPriceType;
use ro_util::ItemId;

/// `content.spin_board_group` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpinGroupRow {
    /// The number of the group.
    pub group_type: i16,
    /// The name the window shows.
    pub group_name: String,
    /// `SpinBoardPriceType`.
    pub price_type: i16,
    /// The price of one spin.
    pub price: i64,
    /// Carrying capacity that must be free before a spin.
    pub required_empty_weight: i32,
    /// Only with a premium.
    pub requires_premium: bool,
    /// The lowest level that may spin; `None` = every level.
    pub required_level: Option<i16>,
    /// Spins of a character in one game day; `None` = no limit.
    pub daily_spin_limit: Option<i16>,
    /// `false` = not offered.
    pub is_enabled: bool,
}

/// `content.spin_board_item` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpinItemRow {
    /// The group.
    pub group_type: i16,
    /// The place on the wheel.
    pub item_number: i16,
    /// The item, or the pseudo item of an amount (gold, experience, points).
    pub item: ItemId,
    /// Pieces, or the amount of a pseudo item.
    pub item_count: i32,
    /// `Duration` of the created item; `None` = as its item row says.
    pub duration: Option<i32>,
    /// The weight of the draw.
    pub drop_weight: i32,
}

/// What is wrong with a row of the spin tables.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpinBoardProblem {
    /// Two groups or two items of a group carry one number.
    #[error("group {group}: number {number} stands twice")]
    Duplicate {
        /// The group.
        group: i16,
        /// The number that repeats.
        number: i16,
    },
    /// `price_type` is no way to pay.
    #[error("group {group}: price_type {value} is no way to pay")]
    PriceType {
        /// The group.
        group: i16,
        /// The stored number.
        value: i16,
    },
    /// A number outside its range.
    #[error("group {group}: {column} {value} is out of range")]
    OutOfRange {
        /// The group.
        group: i16,
        /// The column.
        column: &'static str,
        /// The stored number.
        value: i64,
    },
    /// An item stands in a group that does not exist.
    #[error("item {item_number} names the unknown group {group}")]
    UnknownGroup {
        /// The group it names.
        group: i16,
        /// The place on the wheel.
        item_number: i16,
    },
    /// The item is no `content.item` row.
    #[error("group {group}: item {item} is not a content.item row")]
    UnknownItem {
        /// The group.
        group: i16,
        /// The item.
        item: i32,
    },
    /// The wheel is on, but costs Rise Cash or holds amounts.
    #[error(
        "group {0} is on, but only a wheel that costs gold, experience or battle points and holds items for the bag can be spun"
    )]
    NotServed(i16),
    /// Nothing lies on the wheel.
    #[error("group {0} has no item")]
    Empty(i16),
}

/// What an item number is for a wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrizeKind {
    /// An item for the bag.
    Item {
        /// The most pieces of one slot.
        per_slot: u32,
    },
    /// A pseudo item: an amount of gold, experience or points.
    Amount,
}

/// How a spin is paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpinCurrency {
    /// Gold.
    Gold,
    /// Experience of the current level.
    Experience,
    /// Battle points.
    BattlePoint,
    /// Rise Cash of the account.
    RiseCash,
}

impl SpinCurrency {
    /// The currency of a stored `price_type`; `PriceNone` is none: a wheel without a price would give
    /// items for nothing.
    fn of(price_type: i16) -> Option<Self> {
        match SpinBoardPriceType::try_from(u8::try_from(price_type).ok()?).ok()? {
            SpinBoardPriceType::PriceNone => None,
            SpinBoardPriceType::PriceGold => Some(Self::Gold),
            SpinBoardPriceType::PriceExperience => Some(Self::Experience),
            SpinBoardPriceType::PriceBattlePoint => Some(Self::BattlePoint),
            SpinBoardPriceType::PriceRiseCash => Some(Self::RiseCash),
        }
    }
}

/// One field of a wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpinItem {
    /// The place on the wheel.
    pub number: i16,
    /// The item, or the pseudo item of an amount.
    pub item: ItemId,
    /// Pieces, or the amount of a pseudo item.
    pub count: NonZeroU32,
    /// `Duration` of the created item; `None` = as its item row says.
    pub duration: Option<i32>,
    /// The weight of the draw.
    pub weight: NonZeroU32,
}

/// One wheel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpinGroup {
    /// Its number.
    pub group_type: i16,
    /// The name the window shows.
    pub name: String,
    /// How a spin is paid.
    pub currency: SpinCurrency,
    /// The price of one spin, above 0.
    pub price: i64,
    /// Carrying capacity that must be free before a spin.
    pub required_empty_weight: u32,
    /// Only with a premium.
    pub requires_premium: bool,
    /// The lowest level that may spin.
    pub required_level: u16,
    /// Spins of a character in one game day; `None` = no limit.
    pub daily_spin_limit: Option<u16>,
    /// `false` = not offered.
    pub is_enabled: bool,
    /// The fields, by number; at least one.
    pub items: Vec<SpinItem>,
}

/// Every wheel, by its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpinBoardTable {
    groups: BTreeMap<i16, SpinGroup>,
}

fn group_of(row: SpinGroupRow) -> Result<SpinGroup, SpinBoardProblem> {
    let group = row.group_type;
    let out_of_range = |column, value| SpinBoardProblem::OutOfRange {
        group,
        column,
        value,
    };
    let small = |column, value: Option<i16>| {
        value
            .map(|v| u16::try_from(v).map_err(|_| out_of_range(column, i64::from(v))))
            .transpose()
    };
    let currency = SpinCurrency::of(row.price_type).ok_or(SpinBoardProblem::PriceType {
        group,
        value: row.price_type,
    })?;
    if row.price <= 0 {
        return Err(out_of_range("price", row.price));
    }
    let required_empty_weight = u32::try_from(row.required_empty_weight).map_err(|_| {
        out_of_range(
            "required_empty_weight",
            i64::from(row.required_empty_weight),
        )
    })?;
    Ok(SpinGroup {
        group_type: group,
        currency,
        price: row.price,
        required_empty_weight,
        requires_premium: row.requires_premium,
        required_level: small("required_level", row.required_level)?.unwrap_or(0),
        daily_spin_limit: small("daily_spin_limit", row.daily_spin_limit)?,
        is_enabled: row.is_enabled,
        name: row.group_name,
        items: Vec::new(),
    })
}

fn item_of(row: &SpinItemRow) -> Result<SpinItem, SpinBoardProblem> {
    let above_zero = |column, value: i32| {
        u32::try_from(value)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(SpinBoardProblem::OutOfRange {
                group: row.group_type,
                column,
                value: i64::from(value),
            })
    };
    Ok(SpinItem {
        number: row.item_number,
        item: row.item,
        count: above_zero("item_count", row.item_count)?,
        duration: row.duration,
        weight: above_zero("drop_weight", row.drop_weight)?,
    })
}

impl SpinBoardTable {
    /// Checks the stored rows. `kind_of` reads `content.item`; `None` = it has no row, or the client does not know it.
    ///
    /// # Errors
    /// The first row that is wrong.
    pub fn new(
        groups: Vec<SpinGroupRow>,
        items: &[SpinItemRow],
        kind_of: impl Fn(ItemId) -> Option<PrizeKind>,
    ) -> Result<Self, SpinBoardProblem> {
        let mut table = BTreeMap::new();
        for row in groups {
            let group = group_of(row)?;
            let number = group.group_type;
            if table.insert(number, group).is_some() {
                return Err(SpinBoardProblem::Duplicate {
                    group: number,
                    number,
                });
            }
        }
        for row in items {
            let group = table
                .get_mut(&row.group_type)
                .ok_or(SpinBoardProblem::UnknownGroup {
                    group: row.group_type,
                    item_number: row.item_number,
                })?;
            let kind = kind_of(row.item).ok_or(SpinBoardProblem::UnknownItem {
                group: row.group_type,
                item: row.item.0,
            })?;
            if group.items.iter().any(|i| i.number == row.item_number) {
                return Err(SpinBoardProblem::Duplicate {
                    group: row.group_type,
                    number: row.item_number,
                });
            }
            let field = item_of(row)?;
            match kind {
                PrizeKind::Item { per_slot } if field.count.get() > per_slot => {
                    return Err(SpinBoardProblem::OutOfRange {
                        group: row.group_type,
                        column: "item_count",
                        value: i64::from(row.item_count),
                    });
                }
                PrizeKind::Amount if group.is_enabled => {
                    return Err(SpinBoardProblem::NotServed(row.group_type));
                }
                PrizeKind::Item { .. } | PrizeKind::Amount => {}
            }
            group.items.push(field);
        }
        for group in table.values_mut() {
            if group.items.is_empty() {
                return Err(SpinBoardProblem::Empty(group.group_type));
            }
            if group.is_enabled && group.currency == SpinCurrency::RiseCash {
                return Err(SpinBoardProblem::NotServed(group.group_type));
            }
            group.items.sort_by_key(|item| item.number);
        }
        Ok(Self { groups: table })
    }

    /// The group `group_type`, offered or not.
    pub fn get(&self, group_type: i16) -> Option<&SpinGroup> {
        self.groups.get(&group_type)
    }

    /// The groups that are offered, by number.
    pub fn offered(&self) -> impl Iterator<Item = &SpinGroup> {
        self.groups.values().filter(|group| group.is_enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECE: PrizeKind = PrizeKind::Item { per_slot: 1 };

    fn group(group_type: i16) -> SpinGroupRow {
        SpinGroupRow {
            group_type,
            group_name: "Wheel".to_owned(),
            price_type: 1,
            price: 5_000_000,
            required_empty_weight: 0,
            requires_premium: false,
            required_level: Some(80),
            daily_spin_limit: Some(50),
            is_enabled: true,
        }
    }

    fn item(group_type: i16, item_number: i16) -> SpinItemRow {
        SpinItemRow {
            group_type,
            item_number,
            item: ItemId(205_001_001),
            item_count: 1,
            duration: None,
            drop_weight: 1000,
        }
    }

    fn problem(groups: Vec<SpinGroupRow>, items: &[SpinItemRow]) -> SpinBoardProblem {
        SpinBoardTable::new(groups, items, |_| Some(PIECE)).unwrap_err()
    }

    fn out_of_range(column: &'static str, value: i64) -> SpinBoardProblem {
        SpinBoardProblem::OutOfRange {
            group: 1,
            column,
            value,
        }
    }

    #[test]
    fn a_wheel_is_read_with_its_fields_in_order() {
        let table = SpinBoardTable::new(vec![group(1)], &[item(1, 2), item(1, 1)], |_| Some(PIECE))
            .unwrap();
        let wheel = table.get(1).unwrap();
        assert_eq!(
            (wheel.currency, wheel.price, wheel.required_level),
            (SpinCurrency::Gold, 5_000_000, 80)
        );
        assert_eq!(wheel.daily_spin_limit, Some(50));
        let numbers: Vec<i16> = wheel.items.iter().map(|i| i.number).collect();
        assert_eq!(numbers, [1, 2]);
        assert_eq!(table.get(2), None);
    }

    #[test]
    fn a_wheel_that_is_off_is_known_but_not_offered() {
        let off = SpinGroupRow {
            is_enabled: false,
            ..group(2)
        };
        let table = SpinBoardTable::new(vec![group(1), off], &[item(1, 1), item(2, 1)], |_| {
            Some(PIECE)
        })
        .unwrap();
        assert!(table.get(2).is_some());
        let offered: Vec<i16> = table.offered().map(|g| g.group_type).collect();
        assert_eq!(offered, [1]);
    }

    #[test]
    fn a_wheel_without_a_price_is_refused() {
        for (price_type, price, expected) in [
            (0, 5, SpinBoardProblem::PriceType { group: 1, value: 0 }),
            (9, 5, SpinBoardProblem::PriceType { group: 1, value: 9 }),
            (1, 0, out_of_range("price", 0)),
            (1, -1, out_of_range("price", -1)),
        ] {
            let row = SpinGroupRow {
                price_type,
                price,
                ..group(1)
            };
            assert_eq!(problem(vec![row], &[item(1, 1)]), expected);
        }
    }

    #[test]
    fn a_field_without_a_weight_or_a_count_is_refused() {
        for (row, expected) in [
            (
                SpinItemRow {
                    drop_weight: 0,
                    ..item(1, 1)
                },
                out_of_range("drop_weight", 0),
            ),
            (
                SpinItemRow {
                    item_count: -3,
                    ..item(1, 1)
                },
                out_of_range("item_count", -3),
            ),
        ] {
            assert_eq!(problem(vec![group(1)], &[row]), expected);
        }
    }

    #[test]
    fn a_wheel_that_is_on_costs_gold_or_points_and_holds_what_fits_a_slot() {
        let of = |row: SpinGroupRow, count, kind| {
            let field = SpinItemRow {
                item_count: count,
                ..item(1, 1)
            };
            SpinBoardTable::new(vec![row], &[field], |_| Some(kind)).map(|_| ())
        };
        let stack = PrizeKind::Item { per_slot: 9_999 };
        assert_eq!(of(group(1), 9_999, stack), Ok(()));
        assert_eq!(
            of(group(1), 10_000, stack),
            Err(out_of_range("item_count", 10_000))
        );
        assert_eq!(
            of(group(1), 5, PrizeKind::Amount),
            Err(SpinBoardProblem::NotServed(1))
        );
        // Experience and battle points are paid since P9-481; Rise Cash is not.
        for (price_type, served) in [(2, true), (3, true), (4, false)] {
            let priced = SpinGroupRow {
                price_type,
                ..group(1)
            };
            let expected = if served {
                Ok(())
            } else {
                Err(SpinBoardProblem::NotServed(1))
            };
            assert_eq!(of(priced, 1, PIECE), expected, "price_type {price_type}");
        }
        // A wheel that is off may wait for what the server cannot pay yet.
        let off = SpinGroupRow {
            is_enabled: false,
            price_type: 4,
            ..group(1)
        };
        assert_eq!(of(off, 5, PrizeKind::Amount), Ok(()));
    }

    #[test]
    fn limits_below_zero_are_refused() {
        let row = SpinGroupRow {
            daily_spin_limit: Some(-1),
            ..group(1)
        };
        assert_eq!(
            problem(vec![row], &[item(1, 1)]),
            out_of_range("daily_spin_limit", -1)
        );
        let row = SpinGroupRow {
            required_empty_weight: -1,
            ..group(1)
        };
        assert_eq!(
            problem(vec![row], &[item(1, 1)]),
            out_of_range("required_empty_weight", -1)
        );
    }

    #[test]
    fn an_empty_wheel_is_refused_also_when_it_is_off() {
        let off = SpinGroupRow {
            is_enabled: false,
            ..group(1)
        };
        assert_eq!(problem(vec![off], &[]), SpinBoardProblem::Empty(1));
    }

    #[test]
    fn numbers_that_repeat_and_unknown_names_are_refused() {
        assert_eq!(
            problem(vec![group(1), group(1)], &[item(1, 1)]),
            SpinBoardProblem::Duplicate {
                group: 1,
                number: 1
            }
        );
        assert_eq!(
            problem(vec![group(1)], &[item(1, 4), item(1, 4)]),
            SpinBoardProblem::Duplicate {
                group: 1,
                number: 4
            }
        );
        assert_eq!(
            problem(vec![group(1)], &[item(3, 4)]),
            SpinBoardProblem::UnknownGroup {
                group: 3,
                item_number: 4
            }
        );
        assert_eq!(
            SpinBoardTable::new(vec![group(1)], &[item(1, 1)], |_| None).unwrap_err(),
            SpinBoardProblem::UnknownItem {
                group: 1,
                item: 205_001_001
            }
        );
    }
}
