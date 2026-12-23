//! The places of the login listeners' connections: the login's of each listener, the web shop's of all
//! listeners together (area review C-1), and a cap for each client address.
//!
//! Lock order: none; no lock is taken while another one is held.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::config::ConnectionLimits;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The places of one listener's connections.
#[derive(Clone)]
pub(crate) struct Slots {
    login: Arc<Semaphore>,
    shop: Arc<Semaphore>,
    addresses: Arc<Addresses>,
}

/// Why a new connection gets no place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoPlace {
    /// Every place of the login is taken.
    Full,
    /// Its address holds as many connections as it may.
    Address {
        /// The first refusal since the address had no connection: worth a log line, the next are not.
        first: bool,
    },
}

impl Slots {
    /// The places of the first listener.
    pub(crate) fn new(limits: ConnectionLimits) -> Self {
        Self {
            login: Arc::new(Semaphore::new(limits.login)),
            shop: Arc::new(Semaphore::new(limits.shop)),
            addresses: Arc::new(Addresses {
                limit: limits.per_address,
                open: Mutex::default(),
            }),
        }
    }

    /// The places of another listener: its own for the login, the shop's and the addresses' shared.
    pub(crate) fn another_listener(&self, limits: ConnectionLimits) -> Self {
        Self {
            login: Arc::new(Semaphore::new(limits.login)),
            ..self.clone()
        }
    }

    /// A place among the login's for a new connection from `peer`.
    pub(crate) fn connection(&self, peer: IpAddr) -> Result<Arc<ConnectionSlot>, NoPlace> {
        let of_address = self.addresses.enter(peer)?;
        let permit = Arc::clone(&self.login)
            .try_acquire_owned()
            .map_err(|_| NoPlace::Full)?;
        Ok(Arc::new(ConnectionSlot {
            held: Mutex::new(HeldPlace {
                _permit: permit,
                of_shop: false,
            }),
            shop: Arc::clone(&self.shop),
            _of_address: of_address,
        }))
    }
}

/// The place one connection holds until it ends. Its requests carry it as an extension.
pub(crate) struct ConnectionSlot {
    held: Mutex<HeldPlace>,
    shop: Arc<Semaphore>,
    _of_address: Option<AddressPlace>,
}

struct HeldPlace {
    /// Freed when the connection ends or moves.
    _permit: OwnedSemaphorePermit,
    of_shop: bool,
}

impl ConnectionSlot {
    /// Moves the connection from the login's places to the web shop's, where it stays; `false`
    /// when the shop has none free.
    pub(crate) fn move_to_shop(&self) -> bool {
        let mut held = locked(&self.held);
        if held.of_shop {
            return true;
        }
        match Arc::clone(&self.shop).try_acquire_owned() {
            Ok(permit) => {
                *held = HeldPlace {
                    _permit: permit,
                    of_shop: true,
                };
                true
            }
            Err(_) => false,
        }
    }
}

/// The open connections of each client address; an address without any has no entry. The key comes
/// from the client, so the table keeps the standard hasher (R-SEC-4).
struct Addresses {
    limit: usize,
    open: Mutex<HashMap<IpAddr, OpenConnections>>,
}

#[derive(Default)]
struct OpenConnections {
    count: usize,
    refused: bool,
}

/// One connection of an address; dropped with it.
struct AddressPlace {
    addresses: Arc<Addresses>,
    address: IpAddr,
}

impl Addresses {
    /// Counts a connection from `peer`; `None` for loopback, which is not counted.
    fn enter(self: &Arc<Self>, peer: IpAddr) -> Result<Option<AddressPlace>, NoPlace> {
        let Some(address) = counted_address(peer) else {
            return Ok(None);
        };
        let mut open = locked(&self.open);
        let connections = open.entry(address).or_default();
        if connections.count >= self.limit {
            let first = !connections.refused;
            connections.refused = true;
            return Err(NoPlace::Address { first });
        }
        connections.count = connections.count.saturating_add(1);
        Ok(Some(AddressPlace {
            addresses: Arc::clone(self),
            address,
        }))
    }
}

impl Drop for AddressPlace {
    fn drop(&mut self) {
        if let Entry::Occupied(mut entry) = locked(&self.addresses.open).entry(self.address) {
            let left = entry.get().count.saturating_sub(1);
            if left == 0 {
                entry.remove();
            } else {
                entry.get_mut().count = left;
            }
        }
    }
}

/// The address `peer` counts as: an IPv4 address itself, an IPv6 address its /64 network (one
/// customer has at least that many addresses); `None` for loopback.
fn counted_address(peer: IpAddr) -> Option<IpAddr> {
    match peer.to_canonical() {
        address if address.is_loopback() => None,
        address @ IpAddr::V4(_) => Some(address),
        IpAddr::V6(address) => {
            let network = address.to_bits() & (u128::MAX << 64);
            Some(IpAddr::V6(Ipv6Addr::from_bits(network)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(login: usize, shop: usize, per_address: usize) -> Slots {
        Slots::new(ConnectionLimits {
            login,
            shop,
            per_address,
        })
    }

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    /// C-1: a connection of the shop gives the login's place back; without a free place of the shop it
    /// keeps the login's and is told so.
    #[test]
    fn a_shop_connection_leaves_the_logins_places() {
        let slots = slots(2, 1, 9);
        let peer = ip("127.0.0.1");
        let (first, second) = (
            slots.connection(peer).unwrap(),
            slots.connection(peer).unwrap(),
        );
        assert_eq!(slots.connection(peer).err(), Some(NoPlace::Full));
        assert!(first.move_to_shop());
        assert!(first.move_to_shop(), "it stays there for its next request");
        assert_eq!(slots.login.available_permits(), 1);
        assert_eq!(slots.shop.available_permits(), 0);
        assert!(!second.move_to_shop(), "the shop is full");
        assert_eq!(slots.login.available_permits(), 1);
        drop(first);
        assert!(second.move_to_shop());
        drop(second);
        assert_eq!(slots.login.available_permits(), 2);
        assert_eq!(slots.shop.available_permits(), 1);
    }

    #[test]
    fn an_address_holds_so_many_connections_on_all_listeners_and_hosts() {
        let first = slots(9, 9, 2);
        let limits = ConnectionLimits {
            login: 9,
            shop: 9,
            per_address: 2,
        };
        let second = first.another_listener(limits);
        let peer = ip("203.0.113.7");
        let one = first.connection(peer).unwrap();
        assert!(one.move_to_shop(), "a shop connection counts on");
        let two = second.connection(peer).unwrap();
        for (listener, first) in [(&first, true), (&second, false)] {
            let refused = listener.connection(peer).err();
            assert_eq!(refused, Some(NoPlace::Address { first }));
        }
        assert_eq!(
            first.login.available_permits(),
            9,
            "a refused connection takes no place"
        );
        assert!(
            first.connection(ip("203.0.113.8")).is_ok(),
            "another address"
        );
        drop(one);
        let three = first.connection(peer).unwrap();
        drop((two, three));
        assert!(
            locked(&first.addresses.open).is_empty(),
            "no entry without a connection"
        );
    }

    #[test]
    fn loopback_is_not_counted_and_an_ipv6_network_is_one_address() {
        for loopback in ["127.0.0.1", "127.8.9.1", "::1", "::ffff:127.0.0.1"] {
            assert_eq!(counted_address(ip(loopback)), None, "{loopback}");
        }
        let counted = |text: &str| counted_address(ip(text)).unwrap();
        assert_eq!(counted("::ffff:203.0.113.7"), ip("203.0.113.7"));
        assert_eq!(counted("2001:db8:0:1:2:3:4:5"), counted("2001:db8:0:1::9"));
        assert_ne!(counted("2001:db8:0:1::9"), counted("2001:db8:0:2::9"));
    }

    #[test]
    fn a_connection_the_login_has_no_place_for_does_not_count_for_its_address() {
        let slots = slots(1, 1, 5);
        let held = slots.connection(ip("203.0.113.7")).unwrap();
        assert!(slots.connection(ip("203.0.113.8")).is_err());
        assert_eq!(locked(&slots.addresses.open).len(), 1);
        drop(held);
    }
}
