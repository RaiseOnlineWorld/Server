//! The event trade windows (K398 (4), `ro_game::trade::event`): the 1vs1 PvP, clan PvP and party-versus
//! stake windows on the player trade's machine.

use super::*;

use ro_db::clan::ClanAuthority;
use ro_game::party::{PartyId, PartyTag};
use ro_game::social::ClanTag;
use ro_util::ClanId;

const PVP: ETradeType = ETradeType::PvP;
const CLAN: ETradeType = ETradeType::Clan;
const PARTY: ETradeType = ETradeType::Party;

impl Trade {
    /// The viewer asks the partner for a window of `kind`; the partner accepts.
    fn ask_kind(&mut self, kind: ETradeType) {
        self.rpc(&pawn::SendServerTradeTargetParams {
            trade_target_player: Some(self.partner_pawn.clone()),
            trade_type: Some(kind),
        });
    }

    fn open_kind(&mut self, kind: ETradeType) -> usize {
        let mark = self.mark();
        self.ask_kind(kind);
        self.partner(TradeRpc::Agree { kind });
        mark
    }

    fn decide_kind(&mut self, kind: ETradeType) {
        self.rpc(&pawn::ServerTradeDecideParams {
            trade_type: Some(kind),
            players_count: Some(2),
        });
    }

    fn ready_kind(&mut self, kind: ETradeType) {
        self.rpc(&pawn::ServerTradeReadyParams {
            trade_type: Some(kind),
        });
    }

    fn lead_clan(&mut self, who: PlayerId, clan: i32, authority: ClanAuthority) {
        self.h.instance.player_mut(who).unwrap().clan = Some(Arc::new(ClanTag {
            id: ClanId(clan),
            name: format!("Clan{clan}"),
            authority,
            grade: 1,
            cape: None,
            alliance: None,
            bonuses: Vec::new(),
        }));
    }

    fn lead_party(&mut self, who: PlayerId, party: i32, leader: bool) {
        self.h.instance.player_mut(who).unwrap().party = Some(PartyTag {
            id: PartyId(party),
            leader,
        });
    }

    /// The `ReadyDecideClinetSend` states the viewer heard since `mark`, with their kinds.
    fn states(&self, mark: usize) -> Vec<(u8, ETradeType)> {
        self.calls::<pawn::ReadyDecideClinetSendParams>(mark)
            .into_iter()
            .filter_map(|c| Some((c.type_value?, c.trade_type?)))
            .collect()
    }

    fn kind_and_ready(&self) -> Option<(ETradeType, [bool; 2])> {
        self.h.instance.trade_kind_of(self.h.viewer)
    }
}

/// The 1vs1 window (RE-C7-1 .. 4): the question and the window carry the kind, gold and an item are staked,
/// each OK is told as `ReadyDecideClinetSend` 1 (own) and 2 (the partner's), both OKs open the ready step
/// (`ReadyActivateClinetSend`), each Ready is told as 3 and 4, and nothing is exchanged; the cancel gives
/// every offer back.
// covers: rpc:ModularPlayerCharacter_C.ServerTradeReady rpc:ModularPlayerCharacter_C.ReadyActivateClinetSend
// covers: rpc:ModularPlayerCharacter_C.ReadyDecideClinetSend
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_pvp_window_stakes_decides_and_readies_without_an_exchange() {
    let mut t = beside_a_partner().await;
    let mark = t.open_kind(PVP);
    let opened = t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark);
    assert_eq!(opened.len(), 1, "vacuum guard: the window opened");
    assert_eq!(opened[0].trade_type, Some(PVP));
    assert_eq!(t.kind_and_ready(), Some((PVP, [false, false])));
    let mark = t.mark();
    t.offer(1, 1);
    t.rpc(&pawn::ServerTradeGoldParams {
        new_exchange_gold: Some(60),
    });
    t.partner(TradeRpc::Gold { amount: 200 });
    assert_eq!(
        t.calls::<pawn::ClinetTradeItemSuccesOwnerParams>(mark)
            .len(),
        1,
        "the 1vs1 window takes an item"
    );
    // A Ready before both decided counts for nothing.
    t.ready_kind(PVP);
    assert_eq!(t.kind_and_ready(), Some((PVP, [false, false])));
    // The partner's gold reaches the client, then both decide.
    let partner_gold = |t: &Trade| {
        t.calls::<pawn::TradeRecvGoldChangeSuccesClinetParams>(mark)
            .iter()
            .any(|g| g.type_value == Some(2) && g.new_exchange_gold == Some(200))
    };
    for _ in 0..100 {
        if partner_gold(&t) {
            break;
        }
        t.h.clock.advance(Duration::from_millis(50));
        t.h.ack();
    }
    assert!(
        partner_gold(&t),
        "vacuum guard: the window shows the partner's stake"
    );
    let mark = t.mark();
    t.decide_kind(PVP);
    t.partner(TradeRpc::Decide { kind: PVP });
    assert_eq!(t.states(mark), vec![(1, PVP), (2, PVP)]);
    assert!(
        t.calls::<pawn::ExchangeDecideClinetSendParams>(mark)
            .is_empty(),
        "the event window hears its OKs as ready states"
    );
    let activated = t.calls::<pawn::ReadyActivateClinetSendParams>(mark);
    assert_eq!(activated.len(), 1);
    assert_eq!(activated[0].trade_type, Some(PVP));
    assert!(t.trade_job().is_none(), "a stake window is no Exchange");
    // The viewer was the asker (side 0), the partner side 1.
    t.ready_kind(CLAN);
    assert_eq!(
        t.kind_and_ready(),
        Some((PVP, [false, false])),
        "another kind"
    );
    let mark = t.mark();
    t.ready_kind(PVP);
    assert_eq!(t.kind_and_ready(), Some((PVP, [true, false])));
    t.ready_kind(PVP);
    t.partner(TradeRpc::Ready { kind: PVP });
    assert_eq!(t.kind_and_ready(), Some((PVP, [true, true])));
    assert_eq!(
        t.states(mark),
        vec![(3, PVP), (4, PVP)],
        "a second press changes nothing"
    );
    assert!(t.trade_job().is_none());
    // The cancel gives everything back.
    let mark = t.mark();
    t.rpc(&pawn::ServerTradeCancelParams {});
    assert!(t.ended_back(mark));
    assert_eq!(t.trade_of(t.h.viewer), None);
    assert_eq!(t.viewer().gold, Gold(100));
    assert_eq!(t.partner_player().gold, Gold(500));
    assert!(!t.viewer().inventory.is_offered(inv(1)));
}

/// The 1vs1 is asked only by a player in no room (`canUse1v1Request`, RE-C7-6): in a room zone the request
/// is not started; the clan window asks nothing of the room.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_1vs1_is_refused_in_a_room() {
    let mut t = beside_a_partner_with(|deps| {
        let zone = ro_content::ZoneDefinition {
            room_type: ro_protocol::enums::RoomType::PvP,
            ..common::dorion()
        };
        deps.session.content = Arc::new(content_in(zone));
    })
    .await;
    let mark = t.mark();
    t.ask_kind(PVP);
    assert_eq!(
        t.calls::<pawn::ClinetTradeBaslatilmadiParams>(mark).len(),
        1
    );
    assert_eq!(t.trade_of(t.h.viewer), None);
    t.later();
    let (viewer, partner) = (t.h.viewer, t.partner);
    t.lead_clan(viewer, 1, ClanAuthority::Leader);
    t.lead_clan(partner, 2, ClanAuthority::Leader);
    let mark = t.open_kind(CLAN);
    assert_eq!(
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .len(),
        1,
        "vacuum guard: the clan window opens in the room"
    );
}

/// The clan window opens only between two clan leaders of two clans, and takes no item.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_clan_window_needs_two_leaders_and_takes_no_item() {
    let mut t = beside_a_partner().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    let not_started = |t: &Trade, mark| t.calls::<pawn::ClinetTradeBaslatilmadiParams>(mark).len();
    let mark = t.mark();
    t.ask_kind(CLAN);
    assert_eq!(not_started(&t, mark), 1, "no clans");
    t.later();
    t.lead_clan(viewer, 1, ClanAuthority::Leader);
    t.lead_clan(partner, 2, ClanAuthority::Member);
    let mark = t.mark();
    t.ask_kind(CLAN);
    assert_eq!(not_started(&t, mark), 1, "the partner leads nothing");
    t.later();
    t.lead_clan(partner, 1, ClanAuthority::Leader);
    let mark = t.mark();
    t.ask_kind(CLAN);
    assert_eq!(not_started(&t, mark), 1, "one clan");
    t.later();
    t.lead_clan(partner, 2, ClanAuthority::Leader);
    let mark = t.open_kind(CLAN);
    let opened = t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark);
    assert_eq!(opened.len(), 1, "vacuum guard: two leaders open it");
    assert_eq!(opened[0].trade_type, Some(CLAN));
    let mark = t.mark();
    t.offer(1, 1);
    assert_eq!(
        t.calls::<pawn::ServerTradeItemFailedClinetParams>(mark)
            .len(),
        1
    );
    assert!(!t.viewer().inventory.is_offered(inv(1)));
}

/// The party window opens between two party leaders of two parties and runs the same OK and ready steps.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_party_window_opens_between_two_leaders_and_runs_the_ready_step() {
    let mut t = beside_a_partner().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    t.lead_party(viewer, 7, true);
    t.lead_party(partner, 7, true);
    let mark = t.mark();
    t.ask_kind(PARTY);
    assert_eq!(
        t.calls::<pawn::ClinetTradeBaslatilmadiParams>(mark).len(),
        1,
        "one party"
    );
    t.later();
    t.lead_party(partner, 8, true);
    let mark = t.open_kind(PARTY);
    let opened = t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark);
    assert_eq!(opened.len(), 1, "vacuum guard: the window opened");
    assert_eq!(opened[0].trade_type, Some(PARTY));
    let mark = t.mark();
    t.decide_kind(PARTY);
    t.partner(TradeRpc::Decide { kind: PARTY });
    assert_eq!(
        t.calls::<pawn::ReadyActivateClinetSendParams>(mark).len(),
        1
    );
    t.partner(TradeRpc::Ready { kind: PARTY });
    t.ready_kind(PARTY);
    assert_eq!(
        t.states(mark),
        vec![(1, PARTY), (2, PARTY), (4, PARTY), (3, PARTY)]
    );
    assert_eq!(t.kind_and_ready(), Some((PARTY, [true, true])));
    assert!(t.trade_job().is_none());
}

/// A window answers only its own kind: an agree, a decide or a Ready of another kind is ignored, and the
/// Normal window has no ready step.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_window_answers_only_its_own_kind() {
    let mut t = beside_a_partner().await;
    let mark = t.mark();
    t.ask_kind(PVP);
    t.partner(TradeRpc::Agree { kind: NORMAL });
    assert!(
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .is_empty(),
        "a Normal agree to a 1vs1 question"
    );
    t.partner(TradeRpc::Agree { kind: PVP });
    assert_eq!(
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
            .len(),
        1,
        "vacuum guard: its own kind opens it"
    );
    let mark = t.mark();
    t.decide();
    assert!(
        t.calls::<pawn::ExchangeDecideClinetSendParams>(mark)
            .is_empty(),
        "a Normal decide in the 1vs1 window"
    );
    t.rpc(&pawn::ServerTradeCancelParams {});
    t.later();
    t.open();
    t.decide();
    t.partner(TradeRpc::Ready { kind: NORMAL });
    t.ready_kind(NORMAL);
    assert_eq!(t.kind_and_ready(), Some((NORMAL, [false, false])));
}

/// K403 (1), R15, R20: a clan PvP roster removal of a player in a trade window (`Server_ClanMemberRemoved`)
/// tells the partner that the player leaves its clan PvP list: `Client_UpdateAcceptedListTarget('', 101, 0, id, true)`,
/// as the official body sends it to the caller's trade target. Without a window nobody hears it.
// covers: rpc:ModularPlayerCharacter_C.Client_UpdateAcceptedListTarget
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_member_removal_in_a_clan_window_tells_the_partner() {
    use ro_game::social::clan::wire::ClanRequest;
    let mut t = beside_a_partner().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    let removed = 77;
    let rows = |t: &Trade, mark| t.calls::<pawn::ClientUpdateAcceptedListTargetParams>(mark);

    // Vacuum guard: no window, no row.
    let mark = t.mark();
    t.h.instance
        .on_clan_request(partner, ClanRequest::PvpRosterRemove(removed));
    t.h.ack();
    assert!(rows(&t, mark).is_empty(), "no trade window");

    t.later();
    t.lead_clan(viewer, 1, ClanAuthority::Leader);
    t.lead_clan(partner, 2, ClanAuthority::Leader);
    let opened = t.open_kind(CLAN);
    assert_eq!(
        t.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(opened)
            .len(),
        1,
        "the clan window is open"
    );
    let mark = t.mark();
    t.h.instance
        .on_clan_request(partner, ClanRequest::PvpRosterRemove(removed));
    t.h.ack();
    let told = rows(&t, mark);
    let [row] = &told[..] else {
        panic!("one row: {told:?}");
    };
    assert_eq!(
        (
            row.player_id,
            row.player_job,
            row.player_lvl.unwrap_or(0),
            row.is_removed
        ),
        // A zero level is not sent (the engine's send rule).
        (
            Some(77),
            Some(ro_game::trade::wire::REMOVED_ROW_CLASS),
            0,
            true
        )
    );
}
