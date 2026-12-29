//! The event trade windows (K398 (4)): the stake windows of the 1vs1 PvP (`ETradeType::PvP`, widget
//! `PvpTrade_C`), the clan PvP (`Clan`, `ClanPVP_C`) and the party-versus fight (`Party`, `PartyVsTrade_C`).
//! Sources: `docs/phase-4/re-blueprint-server-bodies.md`, `docs/phase-4/re-player-trade.md` and the 17.0.1
//! bytecode read of `docs/phase-9/re-c7-event-trade-windows.md` (RE-C7-1 .. 7); summary in
//! `docs/phase-9/event-trade-windows.md`.
//!
//! **The flow, as the client runs it.**
//! - The request is the player trade's `SendServerTradeTarget(target, kind)`; the server half mirrors the
//!   kind to the player asked (`TradeKabulPencere(asker, kind)`), and `ExchangeAgreeTradeClinetSend(partner,
//!   kind, …)` opens the window of the kind on both sides (RE-C7-4).
//! - The window opens with both OK buttons shown and both Ready boxes hidden. Gold goes as in the player
//!   trade; the PvP and party windows offer items too, the clan window none (RE-C7-3).
//! - The OK button sends `ServerTradeDecide(kind, PlayersCount)`; each side's OK is told with
//!   `ReadyDecideClinetSend` (1 own, 2 the partner's). Once both gave theirs, both hear
//!   `ReadyActivateClinetSend(kind)`: the OK buttons hide and the Ready boxes show (RE-C7-1, RE-C7-2).
//! - The Ready box sends `ServerTradeReady(kind)`; each side's Ready is told with `ReadyDecideClinetSend`
//!   (3 own, 4 the partner's).
//! - After both Ready the client next shows the 120 s "Matching…" window (`PvpWaitingUI`); the move into the
//!   fight's room is native and not in the client (RE-C7-5): **not built**. A window ends only by a cancel or
//!   the ends of a player trade, and every offer goes back. Nothing of a stake is written or moved.
//! - The 1vs1 request may come only from a player in no room: the client's gate `canUse1v1Request` asks
//!   `CurrentRomType == RoomType::None` (5) beside two native flags the server's own checks already cover (a
//!   request or trade open, a duel; RE-C7-6, `docs/phase-9/re-r16-p9008-c7-6-native.md`). The server asks
//!   the same of the zone the player stands in ([`room_allows`]).
//! - `Dungeon` (4) never reaches the wire: the clan dungeon window is a clan group-dungeon assembly opened by
//!   `Client_AtanPlayerNotify` and sends its Ready as kind 2 without a decide (RE-C7-7); a request of kind 4
//!   is refused.
//!
//! **`guessed`** (register `docs/phase-8/guessed-values.md`, "K398 event trade"): a Clan window needs two
//! clan leaders of two clans, a Party window two party leaders of two parties; `ReadyActivateClinetSend`
//! waits for both OKs; the party window's decide checks no party size (the official server half compares
//! `PlayersCount` with the party-versus count, `re-blueprint-server-bodies.md`).

use ro_protocol::enums::{ETradeType, RoomType};
use ro_util::ClanId;

use crate::party::PartyId;

/// Whether the server opens a trade of `kind`: the player trade and the three event windows.
pub fn is_served(kind: ETradeType) -> bool {
    matches!(
        kind,
        ETradeType::Normal | ETradeType::PvP | ETradeType::Clan | ETradeType::Party
    )
}

/// Whether `kind` is an event window (a stake window, never an Exchange).
pub fn is_event(kind: ETradeType) -> bool {
    matches!(kind, ETradeType::PvP | ETradeType::Clan | ETradeType::Party)
}

/// Whether the window of `kind` offers items: not the clan window, whose widget has no item functions.
pub fn takes_items(kind: ETradeType) -> bool {
    kind != ETradeType::Clan
}

/// Whether a request of `kind` may be made in a zone of the room category `room` (`None` for a zone without
/// a row): the 1vs1 only in no room (`canUse1v1Request`, RE-C7-6); a zone without a row refuses it, as its
/// unknown rules would. The other kinds ask nothing of the room.
pub fn room_allows(kind: ETradeType, room: Option<RoomType>) -> bool {
    kind != ETradeType::PvP || room == Some(RoomType::None)
}

/// What one side of an event window leads, as far as the window asks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Leads {
    /// The clan of the player, and whether the player leads it.
    pub clan: Option<(ClanId, bool)>,
    /// The party of the player, and whether the player leads it.
    pub party: Option<(PartyId, bool)>,
}

/// Whether two players may open a window of `kind` with each other (`guessed`): a Clan window needs two
/// leaders of two clans, a Party window two leaders of two parties; the others ask nothing of either.
pub fn leaders_fit(kind: ETradeType, a: Leads, b: Leads) -> bool {
    match kind {
        ETradeType::Clan => matches!(
            (a.clan, b.clan),
            (Some((one, true)), Some((other, true))) if one != other
        ),
        ETradeType::Party => matches!(
            (a.party, b.party),
            (Some((one, true)), Some((other, true))) if one != other
        ),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [ETradeType; 5] = [
        ETradeType::Normal,
        ETradeType::PvP,
        ETradeType::Clan,
        ETradeType::Party,
        ETradeType::Dungeon,
    ];

    /// The kinds served, the event kinds and the item rule, one row per kind.
    #[test]
    fn each_kind_has_its_rules() {
        let rows: Vec<(bool, bool, bool)> = ALL
            .iter()
            .map(|k| (is_served(*k), is_event(*k), takes_items(*k)))
            .collect();
        assert_eq!(
            rows,
            vec![
                (true, false, true),
                (true, true, true),
                (true, true, false),
                (true, true, true),
                (false, false, true),
            ]
        );
    }

    /// The 1vs1 is asked only in no room; every other kind anywhere.
    #[test]
    fn the_1vs1_is_asked_only_in_no_room() {
        let rooms = [
            RoomType::Event,
            RoomType::PvP,
            RoomType::PartyvsParty,
            RoomType::ClanvsClan,
            RoomType::Dungeon,
        ];
        assert!(room_allows(ETradeType::PvP, Some(RoomType::None)));
        for room in rooms {
            assert!(!room_allows(ETradeType::PvP, Some(room)), "{room:?}");
            assert!(room_allows(ETradeType::Clan, Some(room)), "{room:?}");
            assert!(room_allows(ETradeType::Normal, Some(room)), "{room:?}");
        }
        assert!(!room_allows(ETradeType::PvP, None), "a zone without a row");
        assert!(room_allows(ETradeType::Party, None));
    }

    /// A clan window needs two leaders of two clans, a party window two leaders of two parties.
    #[test]
    fn only_two_leaders_open_a_clan_or_party_window() {
        let leader = |clan: i32, party: i32| Leads {
            clan: Some((ClanId(clan), true)),
            party: Some((PartyId(party), true)),
        };
        let member = Leads {
            clan: Some((ClanId(1), false)),
            party: Some((PartyId(1), false)),
        };
        let nobody = Leads::default();
        assert!(leaders_fit(ETradeType::Clan, leader(1, 1), leader(2, 2)));
        assert!(leaders_fit(ETradeType::Party, leader(1, 1), leader(2, 2)));
        assert!(
            !leaders_fit(ETradeType::Clan, leader(1, 1), leader(1, 2)),
            "one clan"
        );
        assert!(
            !leaders_fit(ETradeType::Party, leader(1, 1), leader(2, 1)),
            "one party"
        );
        assert!(
            !leaders_fit(ETradeType::Clan, leader(1, 1), member),
            "a member"
        );
        assert!(
            !leaders_fit(ETradeType::Party, nobody, leader(2, 2)),
            "no party"
        );
        assert!(leaders_fit(ETradeType::PvP, nobody, nobody));
        assert!(leaders_fit(ETradeType::Normal, nobody, member));
    }
}
