//! The shop's carts (Phase 4 Task 36, K212): the products an account means to buy with Rise Cash, in
//! server memory only (K171; a restart empties them). One line per product, at most [`LINE_LIMIT`]
//! pieces in a line (the official page's script caps its quantity field there) and [`CART_LIMIT`] in
//! a cart (`guessed`).
//!
//! A purchase **takes** its lines out first ([`Carts::take`]), so the same lines are never paid twice
//! by two requests at once; a refused purchase puts them back. A purchase whose outcome is not known
//! leaves them out: the orders box tells.

use std::collections::HashMap;

use ro_content::CashShopProductId;
use ro_util::AccountId;

/// Pieces of one product at most.
pub const LINE_LIMIT: u16 = 20;
/// Pieces in a cart at most.
pub const CART_LIMIT: u16 = 50;
/// Carts kept at most: the longest untouched half is dropped beyond it.
pub const MAX_CARTS: usize = 4096;

/// One line of a cart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CartLine {
    /// The product.
    pub product: CashShopProductId,
    /// How many, 1 to [`LINE_LIMIT`].
    pub quantity: u16,
}

/// Why a cart was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CartRefusal {
    /// The line would pass [`LINE_LIMIT`] (or the quantity asked for is 0).
    #[error("the line's quantity is out of range")]
    LineLimit,
    /// The cart would pass [`CART_LIMIT`].
    #[error("the cart is full")]
    CartLimit,
    /// The cart has no such line.
    #[error("the cart has no such line")]
    NoLine,
}

/// The pieces in `lines`.
pub fn pieces(lines: &[CartLine]) -> u16 {
    lines
        .iter()
        .fold(0, |sum, line| sum.saturating_add(line.quantity))
}

#[derive(Debug)]
struct Cart {
    lines: Vec<CartLine>,
    /// The order of the last change, for the bound.
    touched: u64,
}

/// Every account's cart.
#[derive(Debug, Default)]
pub struct Carts {
    carts: HashMap<AccountId, Cart>,
    changes: u64,
}

impl Carts {
    /// The lines of `account`, in the order they were added.
    pub fn lines(&self, account: AccountId) -> &[CartLine] {
        self.carts
            .get(&account)
            .map_or(&[], |cart| cart.lines.as_slice())
    }

    /// The cart of `account`, touched now.
    fn touch(&mut self, account: AccountId) -> &mut Vec<CartLine> {
        self.changes = self.changes.saturating_add(1);
        let touched = self.changes;
        if !self.carts.contains_key(&account) && self.carts.len() >= MAX_CARTS {
            let mut ages: Vec<u64> = self.carts.values().map(|cart| cart.touched).collect();
            ages.sort_unstable();
            let cut = ages.get(MAX_CARTS / 2).copied().unwrap_or(touched);
            self.carts.retain(|_, cart| cart.touched >= cut);
        }
        let cart = self.carts.entry(account).or_insert(Cart {
            lines: Vec::new(),
            touched,
        });
        cart.touched = touched;
        &mut cart.lines
    }

    /// Adds one piece of `product`.
    ///
    /// # Errors
    /// [`CartRefusal`]; nothing changed.
    pub fn add(
        &mut self,
        account: AccountId,
        product: CashShopProductId,
    ) -> Result<(), CartRefusal> {
        let held = self
            .lines(account)
            .iter()
            .find(|line| line.product == product)
            .map_or(0, |line| line.quantity);
        self.write(account, product, held.saturating_add(1))
    }

    /// Sets the quantity of the line of `product`.
    ///
    /// # Errors
    /// [`CartRefusal`]; nothing changed.
    pub fn set(
        &mut self,
        account: AccountId,
        product: CashShopProductId,
        quantity: u16,
    ) -> Result<(), CartRefusal> {
        if !self.lines(account).iter().any(|l| l.product == product) {
            return Err(CartRefusal::NoLine);
        }
        self.write(account, product, quantity)
    }

    fn write(
        &mut self,
        account: AccountId,
        product: CashShopProductId,
        quantity: u16,
    ) -> Result<(), CartRefusal> {
        if !(1..=LINE_LIMIT).contains(&quantity) {
            return Err(CartRefusal::LineLimit);
        }
        let others = self
            .lines(account)
            .iter()
            .filter(|line| line.product != product)
            .fold(0_u16, |sum, line| sum.saturating_add(line.quantity));
        if others.saturating_add(quantity) > CART_LIMIT {
            return Err(CartRefusal::CartLimit);
        }
        let lines = self.touch(account);
        match lines.iter_mut().find(|line| line.product == product) {
            Some(line) => line.quantity = quantity,
            None => lines.push(CartLine { product, quantity }),
        }
        Ok(())
    }

    /// Takes the lines of `products` out of the cart, in the cart's order; a product without a line
    /// gives none.
    pub fn take(&mut self, account: AccountId, products: &[CashShopProductId]) -> Vec<CartLine> {
        let Some(cart) = self.carts.get_mut(&account) else {
            return Vec::new();
        };
        let (taken, kept) = cart
            .lines
            .iter()
            .copied()
            .partition(|line| products.contains(&line.product));
        cart.lines = kept;
        if cart.lines.is_empty() {
            self.carts.remove(&account);
        }
        taken
    }

    /// Puts lines taken by a purchase that was refused back. What was added meanwhile stays; a line
    /// that no longer fits the limits keeps the larger quantity that does.
    pub fn put_back(&mut self, account: AccountId, taken: &[CartLine]) {
        for line in taken {
            let held = self
                .lines(account)
                .iter()
                .find(|l| l.product == line.product)
                .map_or(0, |l| l.quantity);
            let free = CART_LIMIT.saturating_sub(pieces(self.lines(account)));
            let quantity = held.saturating_add(line.quantity.min(free)).min(LINE_LIMIT);
            // Within both limits by construction; a quantity of 0 (a full cart) writes nothing.
            let _ = self.write(account, line.product, quantity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: AccountId = AccountId(1);
    const BOB: AccountId = AccountId(2);

    fn id(product: i32) -> CashShopProductId {
        CashShopProductId(product)
    }

    fn held(carts: &Carts, account: AccountId) -> Vec<(i32, u16)> {
        carts
            .lines(account)
            .iter()
            .map(|line| (line.product.0, line.quantity))
            .collect()
    }

    #[test]
    fn a_product_has_one_line_and_each_account_its_own_cart() {
        let mut carts = Carts::default();
        for product in [5, 3, 5] {
            carts.add(ANN, id(product)).unwrap();
        }
        carts.add(BOB, id(9)).unwrap();
        assert_eq!(held(&carts, ANN), [(5, 2), (3, 1)]);
        assert_eq!(held(&carts, BOB), [(9, 1)]);
        carts.set(ANN, id(3), 7).unwrap();
        assert_eq!(held(&carts, ANN), [(5, 2), (3, 7)]);
        assert_eq!(carts.set(ANN, id(9), 1), Err(CartRefusal::NoLine));
    }

    #[test]
    fn a_line_holds_20_pieces_and_a_cart_50() {
        let mut carts = Carts::default();
        for _ in 0..LINE_LIMIT {
            carts.add(ANN, id(1)).unwrap();
        }
        assert_eq!(carts.add(ANN, id(1)), Err(CartRefusal::LineLimit));
        assert_eq!(carts.set(ANN, id(1), 21), Err(CartRefusal::LineLimit));
        assert_eq!(carts.set(ANN, id(1), 0), Err(CartRefusal::LineLimit));
        carts.add(ANN, id(2)).unwrap();
        carts.set(ANN, id(2), 20).unwrap();
        carts.add(ANN, id(3)).unwrap();
        assert_eq!(carts.set(ANN, id(3), 11), Err(CartRefusal::CartLimit));
        carts.set(ANN, id(3), 10).unwrap();
        assert_eq!(carts.add(ANN, id(4)), Err(CartRefusal::CartLimit));
        assert_eq!(held(&carts, ANN), [(1, 20), (2, 20), (3, 10)]);
        assert_eq!(pieces(carts.lines(ANN)), CART_LIMIT);
    }

    #[test]
    fn taken_lines_are_gone_for_a_second_purchase_and_come_back_within_the_limits() {
        let mut carts = Carts::default();
        for product in [1, 2, 3] {
            carts.add(ANN, id(product)).unwrap();
        }
        carts.set(ANN, id(1), 15).unwrap();
        let taken = carts.take(ANN, &[id(1), id(3), id(8)]);
        assert_eq!(taken.len(), 2);
        assert_eq!(held(&carts, ANN), [(2, 1)]);
        assert!(carts.take(ANN, &[id(1), id(3)]).is_empty(), "taken once");
        // Ten more of product 1 were added while the purchase ran.
        carts.add(ANN, id(1)).unwrap();
        carts.set(ANN, id(1), 10).unwrap();
        carts.put_back(ANN, &taken);
        assert_eq!(held(&carts, ANN), [(2, 1), (1, 20), (3, 1)]);
    }

    #[test]
    fn the_number_of_carts_is_bounded_and_the_newest_stay() {
        let mut carts = Carts::default();
        let all = i64::try_from(MAX_CARTS).unwrap();
        for account in 0..all {
            carts.add(AccountId(account), id(1)).unwrap();
        }
        // The first account changes its cart, so it is not among the oldest any more.
        carts.add(AccountId(0), id(1)).unwrap();
        carts.add(AccountId(all), id(1)).unwrap();
        assert!(carts.carts.len() <= MAX_CARTS);
        assert_eq!(held(&carts, AccountId(0)), [(1, 2)]);
        assert_eq!(held(&carts, AccountId(all)), [(1, 1)]);
        assert!(carts.lines(AccountId(1)).is_empty());
    }
}
