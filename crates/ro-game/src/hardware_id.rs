//! The machine a client says it runs on (Phase 8 Task 20, `Server_SetMyMacAddressAndHardwareID` after each
//! join). A claim of the client as well: it helps against an honest client on a banned machine, not against a
//! changed one.
//!
//! **The ids themselves are kept nowhere** (K234 (2)): here they become keyed hashes, and only those leave the
//! instance. Without the operator's key (`RO_HARDWARE_KEY`) nothing leaves it at all.

use hmac::{Hmac, KeyInit as _, Mac as _};
use ro_util::AccountId;
use sha2::Sha256;
use tokio::sync::mpsc;

/// The longest value that is looked at; the client's have 32 and 36 characters. Guessed.
const LONGEST: usize = 128;

/// The operator's secret under which the ids are hashed.
#[derive(Clone)]
pub struct HardwareKey(Vec<u8>);

impl HardwareKey {
    /// The least bytes of a key.
    pub const SHORTEST: usize = 32;

    /// `None` for a key that is too short.
    pub fn new(secret: &str) -> Option<Self> {
        (secret.len() >= Self::SHORTEST).then(|| Self(secret.as_bytes().to_vec()))
    }

    /// The hash of a value of `kind`; `None` for one that names no machine: empty, longer than any, or one
    /// character repeated, as machines without a serial number report it.
    fn hash(&self, kind: &[u8], value: &str) -> Option<[u8; 32]> {
        let value = value.trim().to_ascii_lowercase();
        let mut letters = value.chars().filter(|c| c.is_ascii_alphanumeric());
        let first = letters.next()?;
        if value.len() > LONGEST || letters.all(|letter| letter == first) {
            return None;
        }
        // HMAC takes a key of any length.
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).ok()?;
        mac.update(kind);
        mac.update(value.as_bytes());
        Some(mac.finalize().into_bytes().into())
    }
}

impl std::fmt::Debug for HardwareKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HardwareKey(<redacted>)")
    }
}

/// What the client reported. Its `Debug` shows no value.
#[derive(Clone, PartialEq, Eq)]
pub struct HardwareClaim {
    /// A digest of the network adapter's address.
    pub mac: String,
    /// The hardware id.
    pub hardware_id: String,
}

impl std::fmt::Debug for HardwareClaim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HardwareClaim(<redacted>)")
    }
}

/// A machine to note for an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MachineSeen {
    /// Who plays on it.
    pub account: AccountId,
    /// The keyed hash of its hardware id.
    pub hardware_hash: [u8; 32],
    /// The keyed hash of its adapter's value.
    pub mac_hash: Option<[u8; 32]>,
}

/// Where an instance sends the machines, and the key it hashes with.
#[derive(Debug, Clone)]
pub struct HardwareDesk {
    /// The operator's key.
    pub key: HardwareKey,
    /// `ro-server` writes them down.
    pub tx: mpsc::Sender<MachineSeen>,
}

impl HardwareDesk {
    /// Hands `claim` of `account` over without waiting; a full queue drops it, the next stay reports it again.
    /// Whether it names a machine.
    pub fn note(&self, account: AccountId, claim: &HardwareClaim) -> bool {
        let Some(hardware_hash) = self.key.hash(b"id:", &claim.hardware_id) else {
            return false;
        };
        let seen = MachineSeen {
            account,
            hardware_hash,
            mac_hash: self.key.hash(b"mac:", &claim.mac),
        };
        if self.tx.try_send(seen).is_err() {
            tracing::debug!(
                account_id = account.0,
                "machine not noted: queue full or closed"
            );
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const ID: &str = "deadbeef-1234-5678-9abc-def012345678";

    fn key(letter: &str) -> HardwareKey {
        HardwareKey::new(&letter.repeat(32)).unwrap()
    }

    #[test]
    fn an_empty_hardware_id_bans_nobody() {
        for nothing in [
            "",
            "   ",
            "-",
            "00000000-0000-0000-0000-000000000000",
            "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF",
            &"ab".repeat(65),
        ] {
            assert_eq!(key("a").hash(b"id:", nothing), None, "{nothing:?}");
        }
        assert!(key("a").hash(b"id:", ID).is_some(), "vacuum guard");
    }

    #[test]
    fn the_hash_depends_on_the_key_the_kind_and_the_value() {
        let hash = key("a").hash(b"id:", ID);
        assert_eq!(key("a").hash(b"id:", &ID.to_uppercase()), hash);
        assert_ne!(key("b").hash(b"id:", ID), hash);
        assert_ne!(key("a").hash(b"mac:", ID), hash);
        assert_ne!(key("a").hash(b"id:", &ID.replace('d', "e")), hash);
        assert!(HardwareKey::new(&"a".repeat(31)).is_none());
    }

    #[test]
    fn the_raw_hardware_id_is_never_shown() {
        let claim = HardwareClaim {
            mac: "0123".to_owned(),
            hardware_id: ID.to_owned(),
        };
        let shown = format!("{claim:?} {:?}", key("k"));
        assert_eq!(shown, "HardwareClaim(<redacted>) HardwareKey(<redacted>)");
    }
}
