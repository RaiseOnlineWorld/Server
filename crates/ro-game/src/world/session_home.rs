//! A session key taken from a GM who is logged in (P9-288, K309 (6)). The GM networks (K234 (4)) guard the
//! password, but are not enforced for now (K305 (1)), and they do not guard the session key that a login
//! hands out: whoever reads it (a screen share, a log of the GM's own machine, a captured request) could
//! select a character and enter the game as the GM from anywhere, and every GM call there would pass the
//! authority check (K240 (5)), which looks at the account, not at the person.
//!
//! So the session of a GM, full or limited, is bound to the address its login came from
//! ([`super::session::Sessions::is_elsewhere`]). From any other address its key is refused like a key that
//! is not live at every door that takes it ([`SessionDoor`]): the zone logins (TCP first and after a
//! transfer, and the UDP login of the GuidHash the TCP login handed out), every request of the login API,
//! the web shop and the clan socket. The stranger learns nothing. The refused attempt **ends the GM's
//! session** (K309 (6)): its key, its tickets and hashes die, and its player leaves the game with its final
//! save, as when a newer login replaces it; the GM logs in again. `ro_gm_session_elsewhere_total{kind}`
//! with the alert `GmSessionElsewhere` tells the operators. A GM whose address changes logs in again. A
//! player's session is not bound: the change is for GMs only.
//!
//! It is not a violation of the GM: the GM is who was robbed, and nothing before a login counts against
//! anybody (`docs/phase-8/violation-policy.md`).

use super::World;
use ro_db::CharacterRepo;
use ro_util::credential::SessionKey;
use std::net::IpAddr;

/// The keys of GM sessions refused because they came from another address than the login's, by door.
const GM_SESSION_ELSEWHERE_TOTAL: &str = "ro_gm_session_elsewhere_total";

/// Where a GM's session key (or a credential issued to its session) was presented: the `kind` of
/// `ro_gm_session_elsewhere_total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionDoor {
    /// A zone TCP login, first or after a transfer.
    Zone,
    /// A zone UDP login (`GuidHash` of NMT_Login), from the datagram's source address.
    ZoneUdp,
    /// A request of the login API (`/characters`, `/select-character`, `/logout`, ...).
    LoginApi,
    /// A page or call of the web shop (and of its support ticket pages).
    WebShop,
    /// The handshake of the clan socket.
    Clan,
}

impl SessionDoor {
    const ALL: [Self; 5] = [
        Self::Zone,
        Self::ZoneUdp,
        Self::LoginApi,
        Self::WebShop,
        Self::Clan,
    ];

    /// The `kind` label value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zone => "zone",
            Self::ZoneUdp => "zone_udp",
            Self::LoginApi => "login_api",
            Self::WebShop => "web_shop",
            Self::Clan => "clan",
        }
    }
}

/// Lets the counters exist from the start: an alert sees a number rise, not one that appears.
pub(super) fn register() {
    for door in SessionDoor::ALL {
        metrics::counter!(GM_SESSION_ELSEWHERE_TOTAL, "kind" => door.as_str()).increment(0);
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    /// Whether `key` is the session of a GM presented from `from`, another address than its login's. Then
    /// it is logged (the account and the address, never the key, R-SEC-1) and counted, the session ends
    /// with everything it holds ([`Self::end_account`], K309 (6)), and the caller refuses the attempt as a
    /// key that is not live. Without an address (a caller that does not know it) nothing is compared.
    pub(super) fn refuses_elsewhere(
        &mut self,
        key: &SessionKey,
        from: Option<IpAddr>,
        door: SessionDoor,
    ) -> bool {
        let Some(from) = from else {
            return false;
        };
        if !self.sessions.is_elsewhere(key, from) {
            return false;
        }
        metrics::counter!(GM_SESSION_ELSEWHERE_TOTAL, "kind" => door.as_str()).increment(1);
        let account = self.sessions.holder(key);
        tracing::warn!(
            account_id = account.map(|account| account.0),
            door = door.as_str(),
            %from,
            "the session key of a GM came from another address than its login: refused, the session ends"
        );
        if let Some(account) = account {
            self.end_account(account, "a GM's session key came from elsewhere");
        }
        true
    }
}
