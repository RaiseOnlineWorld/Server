//! NPC shop prices, ported from the client's bodies (K141; `docs/phase-3/formulas-progression-loot.md`
//! §6.1, §6.3, §6.5; `docs/data/economy-client-evidence.md` E-5, E-6). Status `verified`.
//!
//! - **Sell unit** (`0x1457CA9B0`): `p = BuyPrice / 5` in `i32` (truncation toward zero); with a
//!   non-zero premium `ItemSellPercent` `s`: `(u32(s) × u32(p)) / 100 + p` in unsigned arithmetic.
//!   An item whose `SellPrice` is 1 sells at its `BuyPrice` instead (§6.2, §6.3 type 1).
//! - **Buy price** (`GetShopGold` type 2, `0x145790220`; `IsBuyingSucces` `0x145798D70`): the item
//!   row's `BuyPrice` × pieces, no tax, no discount; `SELLINGITEM.BuyPrice` and `SellPrice` are not
//!   read.
//!
//! **No copied wrap (R-RUST-3; porting rule 3).** The client forms `unit × pieces` and `u32(s) ×
//! u32(p)` in 32 bits and wraps (1,400,000 × 3,068 → 232,704, E-5). The port computes every
//! product in 64 bits and returns `None` where the client's 32-bit value would not be the true one;
//! the caller refuses the request.
//!
//! HDKO's divisor 6 and premium divisor 4 are not taken (`npcst` §9 item 12).

/// The divisor of the sell unit: an immediate of the body `0x1457CA9B0` (`p = BuyPrice / 5`), part
/// of the verified formula, not a setting (D-7, formula amendment F6: `ShopSellDivisor` withdrawn).
pub const SELL_DIVISOR: i32 = 5;

/// The base of the premium sell percent: the `/ 100` of the body `0x1457CA9B0`.
const PERCENT_BASE: u64 = 100;

/// The sell price of one piece of an item whose row `BuyPrice` is `buy_price`, with the premium's
/// `ItemSellPercent` `item_sell_percent` (`PremiumRow.ItemSellPercent`, 0 without a premium).
/// `None` where the client's unsigned 32-bit arithmetic would wrap: a negative unit
/// (the `u32` cast of a negative `p`), a product above `u32`, or a result above `i32`.
///
/// Deviation from the plan's signature (`-> i32`): the body's `u32` product can wrap, and porting
/// rule 3 makes that a refusal, which an `i32` cannot carry.
pub fn sell_unit(buy_price: i32, item_sell_percent: u16) -> Option<i32> {
    let p = buy_price.checked_div(SELL_DIVISOR)?;
    if item_sell_percent == 0 {
        return Some(p);
    }
    let unsigned_p = u32::try_from(p).ok()?;
    let product = u64::from(item_sell_percent).checked_mul(u64::from(unsigned_p))?;
    u32::try_from(product).ok()?;
    let bonus = product.checked_div(PERCENT_BASE)?;
    let total = bonus.checked_add(u64::from(unsigned_p))?;
    u32::try_from(total).ok()?;
    i32::try_from(total).ok()
}

/// The sell price of one piece of an item row: its `BuyPrice` when it sells at full price
/// (`SellPrice` 1), else [`sell_unit`]. `None` for a `BuyPrice` outside `i32` (the client keeps it
/// in an `int`) or where [`sell_unit`] refuses.
pub fn sell_unit_of(
    buy_price: i64,
    sells_at_full_price: bool,
    item_sell_percent: u16,
) -> Option<i32> {
    let buy_price = i32::try_from(buy_price).ok()?;
    if sells_at_full_price {
        Some(buy_price)
    } else {
        sell_unit(buy_price, item_sell_percent)
    }
}

/// `unit × pieces` as the client forms it in 32 bits, computed exactly: `None` when the true
/// product does not fit `i32`, where the client's value would be a wrap (E-5's 1,400,000 × 3,068).
pub fn line_price(unit: i32, pieces: i32) -> Option<i64> {
    let product = i64::from(unit).checked_mul(i64::from(pieces))?;
    i32::try_from(product).ok()?;
    Some(product)
}

/// The price of `pieces` pieces of an item whose row `BuyPrice` is `buy_price` (`GetShopGold` type
/// 2): `BuyPrice × pieces`, `None` where the 32-bit product would wrap or `BuyPrice` lies outside
/// `i32`.
pub fn buy_price(buy_price: i64, pieces: i32) -> Option<i64> {
    line_price(i32::try_from(buy_price).ok()?, pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_premium_product_that_wraps_in_u32_is_refused() {
        // 65535 × 429,496,729 does not fit u32: the client would wrap.
        assert_eq!(sell_unit(i32::MAX, u16::MAX), None);
        // A negative BuyPrice makes a negative unit: its u32 cast is a wrap.
        assert_eq!(sell_unit(-500, 10), None);
        assert_eq!(sell_unit(-500, 0), Some(-100));
    }
}
