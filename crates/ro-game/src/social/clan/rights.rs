//! Who may do what in a clan: the list of the client's `ClanManage` window (C15 of
//! `docs/phase-6/client-texts.md`).
//!
//! The client asks for the leader before it invites, and the native requests to remove a member, change the
//! leader, appoint an assistant and disband are the leader's (`docs/phase-6/re-clan.md`, P6-R3). The
//! official texts give an assistant the buildings, their bonuses and the way out of the Clan Bank (F 17974,
//! PN 17.0.0). Everything else is the leader's alone until the client's window is read (R11, `guessed`).

use ro_db::clan::ClanAuthority;

/// Something not every member may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanRight {
    /// Invite a player.
    Invite,
    /// Remove a member.
    Kick,
    /// Accept or refuse an application.
    Applications,
    /// Change the notice, the description and the join rule.
    Notice,
    /// Appoint and dismiss assistants, name another leader.
    Roles,
    /// Start, repair and stop a building.
    Buildings,
    /// Activate the bonus of a building.
    Bonuses,
    /// Take items and coins out of the Clan Bank; putting in is every member's (PN 17.0.0). `ClanManage` names
    /// both apart from the rights of the Warehouse.
    BankWithdraw,
    /// Ask for an ally, answer, and end an alliance.
    Alliance,
    /// Buy in the clan shop: Clan Premium, blueprints (PN 17.0.0).
    Shop,
    /// Rally for the clan boss.
    Boss,
    /// Change the name, the emblem and the cape.
    Look,
    /// End the clan.
    Disband,
}

/// Whether `rank` has `right`.
pub const fn may(rank: ClanAuthority, right: ClanRight) -> bool {
    match rank {
        ClanAuthority::Leader => true,
        ClanAuthority::Assistant => matches!(
            right,
            ClanRight::Buildings | ClanRight::Bonuses | ClanRight::BankWithdraw
        ),
        ClanAuthority::Member => false,
    }
}
