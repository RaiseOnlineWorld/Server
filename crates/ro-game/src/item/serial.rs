//! Where item serials come from (K58, R-ARCH-8; `docs/data/tables/item_instance.md` "Serial
//! rule").
//!
//! A serial is a random number in 1 ..= 2^63 - 1 from a CSPRNG: never 0 (0 means "no serial" on the
//! wire), never negative. There is no sequence and no counter, so nothing has to be restored after
//! a restart. Uniqueness is the primary key of `game.item_instance`: a collision is reported as
//! `SerialTaken` and the instance draws again (spec 11.4).
//!
//! Inspiration (K138, K40): HDKO's `ItemSerialAllocator` (`docs/server/ItemSerial.md`) is the model
//! for "the server makes the serial"; its date-and-counter form is not taken.

use rand::{CryptoRng, RngExt};
use ro_util::ItemSerial;

/// The source of new item serials. Injected (R-ARCH-8); drawn from in the apply phase only.
pub trait SerialSource: Send {
    /// A new serial, 1 ..= 2^63 - 1.
    fn draw(&mut self) -> ItemSerial;
}

/// The production source: 63 random bits from a CSPRNG, 0 rejected.
pub struct CsprngSerials {
    rng: Box<dyn CryptoRng + Send>,
}

impl CsprngSerials {
    /// A source that draws from `rng`, which must be a CSPRNG seeded from the operating system.
    pub fn new(rng: Box<dyn CryptoRng + Send>) -> Self {
        Self { rng }
    }
}

impl std::fmt::Debug for CsprngSerials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CsprngSerials").finish_non_exhaustive()
    }
}

impl SerialSource for CsprngSerials {
    fn draw(&mut self) -> ItemSerial {
        // The range excludes 0 and every negative value by construction.
        ItemSerial(self.rng.random_range(1..=i64::MAX))
    }
}

/// A source for tests: 1, 2, 3, ... from its start, wrapping from `i64::MAX` back to 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountingSerials {
    next: i64,
}

impl CountingSerials {
    /// A source whose first serial is `first` (1 when `first` is not a valid serial).
    pub fn starting_at(first: i64) -> Self {
        Self { next: first.max(1) }
    }
}

impl Default for CountingSerials {
    fn default() -> Self {
        Self::starting_at(1)
    }
}

impl SerialSource for CountingSerials {
    fn draw(&mut self) -> ItemSerial {
        let serial = ItemSerial(self.next);
        self.next = self.next.checked_add(1).unwrap_or(1);
        serial
    }
}
