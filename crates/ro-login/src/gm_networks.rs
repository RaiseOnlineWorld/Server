//! From where a GM may log in (Phase 8 Task 21, K234 (4)): a stolen GM password is worth nothing outside the
//! allowed networks, at the game's login and at the account web panel alike.

use std::net::IpAddr;

use ro_db::AccountRow;
use ro_protocol::enums::AuthorityTypes;

use crate::state::Inner;

/// Logins with the right password of a GM's account, by what came of them.
const GM_LOGINS_TOTAL: &str = "ro_gm_logins_total";

/// Which login it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Door {
    /// `/login` of the game.
    Game,
    /// The account web panel, and its password checks before a change.
    Panel,
    /// The content editor, for full GMs only. It listens on the machine itself (`panel::editor`), so
    /// whoever reaches it has a way in already, and every address is the machine's own: the networks say
    /// nothing here.
    Editor,
}

impl Door {
    const ALL: [Self; 3] = [Self::Game, Self::Panel, Self::Editor];

    const fn as_str(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Panel => "panel",
            Self::Editor => "editor",
        }
    }
}

fn count(door: Door, result: &'static str, by: u64) {
    metrics::counter!(GM_LOGINS_TOTAL, "kind" => door.as_str(), "result" => result).increment(by);
}

/// Lets the counters exist from the start: an alert sees a number rise, not one that appears.
pub(crate) fn register() {
    for door in Door::ALL {
        count(door, "accepted", 0);
        count(door, "refused", 0);
    }
}

/// A full or a limited GM.
fn is_gm(authority: i32) -> bool {
    authority == i32::from(u8::from(AuthorityTypes::AuthorityGameMaster))
        || authority == i32::from(u8::from(AuthorityTypes::AuthorityLimitedGameMaster))
}

/// Whether the password of `account` may be reset by e-mail from `peer` (K308 (7)): a GM's only from the
/// allowed networks, so a GM's mailbox alone opens nothing elsewhere. Logs nothing: no login happens here.
pub(crate) fn may_reset(inner: &Inner, account: &AccountRow, peer: IpAddr) -> bool {
    !is_gm(account.authority) || inner.gm_networks.allows(peer)
}

/// Whether `account`, whose password was just right, may log in from `peer`. When not, the caller answers
/// and counts it as a **wrong password**: a stranger must not learn that it was the right one.
pub(crate) fn admits(inner: &Inner, account: &AccountRow, peer: IpAddr, door: Door) -> bool {
    let is_editor = door == Door::Editor;
    if !is_gm(account.authority) {
        return !is_editor;
    }
    let is_allowed = if is_editor {
        account.authority == i32::from(u8::from(AuthorityTypes::AuthorityGameMaster))
    } else {
        inner.gm_networks.allows(peer)
    };
    if is_allowed {
        count(door, "accepted", 1);
        tracing::info!(account_id = account.id.0, door = door.as_str(), "GM login");
    } else {
        count(door, "refused", 1);
        tracing::warn!(
            account_id = account.id.0,
            door = door.as_str(),
            %peer,
            "the right password of a GM where this GM may not log in: refused as a wrong one"
        );
    }
    is_allowed
}
