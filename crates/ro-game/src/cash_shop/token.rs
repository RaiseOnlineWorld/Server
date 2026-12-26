//! The token of a waiting order (Phase 4 Task 28, K204 (4)): what the shop's page hands the client
//! as `HASH` and `SECRET` of `ServerSendWebShop(ID, HASH, SECRET)` (`re-premium.md` B9). The page is
//! ours, so the fields are ours to define:
//! - `ID`: the order number (`cash_shop_order_id`);
//! - `HASH`: the order's product number in decimal, for a free piece of a premium with its item behind a
//!   `/` ([`WaitingOrder::hash`]), then what the order gives ([`super::contents`]); not secret;
//! - `SECRET`: the HMAC-SHA256, in lower-case hex, of the order, the whole `HASH`, the account and the
//!   session key, under a key the server draws at boot ([`ShopKey`]).
//!
//! The instance checks the token against the account and the session key of the player that sent
//! it, so a token cannot be replayed by another account or after a new login. The delivery itself
//! is still the database's conditional update: a token of an order delivered already changes
//! nothing. A token is never logged (R-SEC-1).

use std::fmt::Write as _;

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

use ro_util::AccountId;

use super::WaitingOrder;

type HmacSha256 = Hmac<Sha256>;

/// Bytes of the key.
pub const KEY_BYTES: usize = 32;

/// The key of the order tokens, drawn at boot and shared read-only by the shop and the instances.
#[derive(Clone)]
pub struct ShopKey([u8; KEY_BYTES]);

impl std::fmt::Debug for ShopKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ShopKey(<redacted>)")
    }
}

impl ShopKey {
    /// The key of `bytes` (from the injected RNG, R-ARCH-8).
    pub const fn new(bytes: [u8; KEY_BYTES]) -> Self {
        Self(bytes)
    }

    /// `None` only if HMAC refused the key, which it does for no length.
    fn mac(
        &self,
        order: i64,
        hash: &str,
        account: AccountId,
        session_key: &str,
    ) -> Option<HmacSha256> {
        let mut mac = HmacSha256::new_from_slice(&self.0).ok()?;
        for part in [
            order.to_string(),
            hash.to_owned(),
            account.0.to_string(),
            session_key.to_owned(),
        ] {
            mac.update(part.as_bytes());
            mac.update(b"|");
        }
        Some(mac)
    }

    /// [`ShopKey::secret_of`] for the `HASH` of `order` without what it gives ([`WaitingOrder::hash`]).
    pub fn secret(
        &self,
        order: &WaitingOrder,
        account: AccountId,
        session_key: &str,
    ) -> Option<String> {
        self.secret_of(order.order, &order.hash(), account, session_key)
    }

    /// The `SECRET` of `order` with the `HASH` `hash` for `account` in the session `session_key`; `None`
    /// only if HMAC refused the key.
    pub fn secret_of(
        &self,
        order: i64,
        hash: &str,
        account: AccountId,
        session_key: &str,
    ) -> Option<String> {
        let bytes = self
            .mac(order, hash, account, session_key)?
            .finalize()
            .into_bytes();
        let mut text = String::with_capacity(bytes.len().saturating_mul(2));
        for byte in bytes {
            // Writing into a String cannot fail.
            let _ = write!(text, "{byte:02x}");
        }
        Some(text)
    }

    /// [`ShopKey::verify_of`] for the `HASH` of `order` without what it gives ([`WaitingOrder::hash`]).
    pub fn verify(
        &self,
        secret: &str,
        order: &WaitingOrder,
        account: AccountId,
        session_key: &str,
    ) -> bool {
        self.verify_of(secret, order.order, &order.hash(), account, session_key)
    }

    /// Whether `secret` is the `SECRET` of the order with the `HASH` `hash` (a comparison in constant
    /// time).
    pub fn verify_of(
        &self,
        secret: &str,
        order: i64,
        hash: &str,
        account: AccountId,
        session_key: &str,
    ) -> bool {
        let Some(bytes) = decode_hex(secret) else {
            return false;
        };
        self.mac(order, hash, account, session_key)
            .is_some_and(|mac| mac.verify_slice(&bytes).is_ok())
    }
}

/// The radix of the token's text.
const HEX_RADIX: u32 = 16;

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            let high = char::from(*pair.first()?).to_digit(HEX_RADIX)?;
            let low = char::from(*pair.get(1)?).to_digit(HEX_RADIX)?;
            u8::try_from(high.checked_mul(HEX_RADIX)?.checked_add(low)?).ok()
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    fn order(number: i64, hash: &str) -> WaitingOrder {
        WaitingOrder::parse(number, hash).unwrap()
    }

    #[test]
    fn a_hash_names_the_product_or_its_free_piece_and_nothing_else() {
        for hash in ["54", "307/389001"] {
            assert_eq!(order(41, hash).hash(), hash);
        }
        assert_eq!(order(41, "54").reward, None);
        assert_eq!(order(41, "54/7").reward, Some(ro_util::ItemId(7)));
        for hash in ["", "x", "0", "-5", "54/", "/7", "54/0", "54/x", "54/7/7"] {
            assert_eq!(WaitingOrder::parse(41, hash), None, "{hash}");
        }
    }

    #[test]
    fn a_secret_fits_only_its_own_order_account_and_session() {
        let key = ShopKey::new([7; KEY_BYTES]);
        let secret = key
            .secret(&order(41, "54"), AccountId(3), "session-a")
            .unwrap();
        assert_eq!(secret.len(), 64);
        assert!(key.verify(&secret, &order(41, "54"), AccountId(3), "session-a"));
        assert!(!key.verify(&secret, &order(42, "54"), AccountId(3), "session-a"));
        assert!(!key.verify(&secret, &order(41, "55"), AccountId(3), "session-a"));
        assert!(!key.verify(&secret, &order(41, "54/7"), AccountId(3), "session-a"));
        assert!(!key.verify(&secret, &order(41, "54"), AccountId(4), "session-a"));
        assert!(!key.verify(&secret, &order(41, "54"), AccountId(3), "session-b"));
        assert!(!ShopKey::new([8; KEY_BYTES]).verify(
            &secret,
            &order(41, "54"),
            AccountId(3),
            "session-a"
        ));
        assert!(!key.verify("zz", &order(41, "54"), AccountId(3), "session-a"));
        assert!(!key.verify("abc", &order(41, "54"), AccountId(3), "session-a"));
        // What the order gives is covered too: another count is another text.
        let sold = key
            .secret_of(41, "54;i7,1,-,-", AccountId(3), "session-a")
            .unwrap();
        assert!(key.verify_of(&sold, 41, "54;i7,1,-,-", AccountId(3), "session-a"));
        assert!(!key.verify_of(&sold, 41, "54;i7,9,-,-", AccountId(3), "session-a"));
        assert!(!key.verify(&sold, &order(41, "54"), AccountId(3), "session-a"));
        assert_eq!(format!("{key:?}"), "ShopKey(<redacted>)");
    }
}
