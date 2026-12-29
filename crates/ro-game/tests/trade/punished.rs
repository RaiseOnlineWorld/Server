//! What a punished player may not do in an instance (Phase 6 Task 19): trades, the stall, the marketplace,
//! and to play at all. Each test does the same thing without the punishment, so it fails when the check is
//! taken out. The party is in `party_wire.rs`, the shown item and the report in `item_services/link.rs`.

use jiff::Timestamp;
use ro_db::market::{ClaimContent, ClaimId, ClaimReason, ClaimRow};
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::moderation::punishment::Punishments;
use ro_game::social::MarketCommand;
use ro_game::stall::StallRpc;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_util::CharacterId;

use super::marketplace::at_the_market;
use super::merchant::{before_a_merchant, fair};
use super::stall::{beside_a_stall, goods};
use super::*;

/// How long the punishments here last.
const LASTS: Duration = Duration::from_secs(20);

impl Trade {
    fn wall(&self) -> Timestamp {
        Timestamp::from_millisecond(self.h.clock.unix_millis()).unwrap()
    }

    /// One punishment of a player, from now on for [`LASTS`].
    fn punishments(&self, kind: Kind) -> Arc<Punishments> {
        let now = self.wall();
        Arc::new(Punishments::from_rows(&[PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(CharacterId(1)),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: Some(now + LASTS),
        }]))
    }

    pub(super) fn punish(&mut self, who: PlayerId, kind: Kind) {
        let punishments = self.punishments(kind);
        self.h.instance.player_mut(who).unwrap().punishments = punishments;
    }

    fn pardon(&mut self, who: PlayerId) {
        self.h.instance.player_mut(who).unwrap().punishments = Arc::default();
    }

    /// The kinds of the punishments the viewer's client was told of since `mark`.
    pub(super) fn told_kinds(&self, mark: usize) -> Vec<Kind> {
        self.calls::<pawn::ClientUpdatePunishmentParams>(mark)
            .iter()
            .map(|call| call.punishment_type.unwrap())
            .collect()
    }

    /// World hands over new punishments of `who`.
    fn change(&mut self, who: PlayerId, admission: AdmissionId, version: u64, kind: Kind) {
        let punishments = self.punishments(kind);
        let character = self.h.instance.player(who).unwrap().player.character;
        self.h.input(InstanceInput::Punished {
            character,
            admission,
            version,
            punishments,
        });
        self.h.ack();
    }
}

/// The one who asks reads the client's line with the end; the ban ends by itself.
// covers: rpc:ModularPlayerCharacter_C.Client_UpdatePunishment
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_player_under_a_trade_ban_asks_for_no_trade() {
    let mut t = beside_a_partner().await;
    let viewer = t.h.viewer;
    t.punish(viewer, Kind::TradePunishment);
    let end = t.wall() + LASTS;
    let mark = t.mark();
    t.ask();
    assert_eq!(t.trade_of(viewer), None);
    let told = t.calls::<pawn::ClientUpdatePunishmentParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].punishment_type, Some(Kind::TradePunishment));
    let details = told[0].punishment_details.as_ref().unwrap();
    // In the server's local time (UTC+3 by default, `ServerZone`).
    let zone = ro_game::server_zone::ServerZone::default();
    assert_eq!(
        i64::from(details.punishment_end_at),
        zone.wire_s(end.as_second())
    );
    // At its end it holds no more.
    for _ in 0..LASTS.as_secs() {
        t.h.clock.advance(Duration::from_secs(1));
        t.h.ack();
    }
    let mark = t.mark();
    t.ask();
    assert_eq!(t.trade_of(viewer), Some([viewer, t.partner]));
    assert!(t.told_kinds(mark).is_empty());
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn nobody_trades_with_a_player_under_a_trade_ban() {
    let mut t = beside_a_partner().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    t.punish(partner, Kind::TradeAndMerchantPunishment);
    let mark = t.mark();
    t.ask();
    assert_eq!(t.trade_of(viewer), None);
    assert!(t.told_kinds(mark).is_empty(), "it is not the viewer's ban");
    // Given while the question waits: it cannot be answered.
    t.pardon(partner);
    t.later();
    t.ask();
    assert!(t.trade_of(viewer).is_some(), "vacuum guard: asked");
    t.punish(partner, Kind::TradePunishment);
    t.partner(TradeRpc::Agree { kind: NORMAL });
    assert_eq!(t.trade_of(viewer), None);
    assert!(!t.viewer().trading());
}

/// A ban of either side closes an open window with everything given back.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_open_trade_ends_with_a_trade_ban() {
    for of_viewer in [true, false] {
        let mut t = beside_a_partner().await;
        t.open();
        t.offer(1, 1);
        assert!(t.viewer().inventory.is_offered(inv(1)), "vacuum guard");
        let mark = t.mark();
        let who = if of_viewer { t.h.viewer } else { t.partner };
        t.punish(who, Kind::TradePunishment);
        t.h.ack();
        t.h.ack();
        assert!(t.ended_back(mark), "{of_viewer}");
        assert!(!t.viewer().inventory.has_locks(), "{of_viewer}");
    }
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_player_under_a_merchant_ban_neither_sells_nor_buys_at_a_stall() {
    let mut t = beside_a_stall().await;
    let (viewer, partner) = (t.h.viewer, t.partner);
    t.look();
    t.punish(viewer, Kind::MerchantPunishment);
    let mark = t.mark();
    t.buy(0, 4);
    assert!(t.trade_job().is_none());
    assert_eq!(t.told_kinds(mark), [Kind::MerchantPunishment]);
    t.pardon(viewer);
    t.buy(0, 4);
    let job = t.trade_job().expect("vacuum guard: it buys without one");
    job.done.send(Ok(())).unwrap();
    t.h.ack();
    // The ban of the owner closes the stall, and it opens no other one.
    t.punish(partner, Kind::MerchantPunishment);
    t.h.ack();
    assert!(t.h.instance.stall_lines(partner).is_none());
    let open = || StallRpc::Open {
        hired: false,
        goods: vec![goods(POTION, 0, 0, 1, "3")],
    };
    t.h.instance.stall_rpc(partner, open());
    t.h.ack();
    assert!(t.h.instance.stall_lines(partner).is_none());
    t.pardon(partner);
    t.h.instance.stall_rpc(partner, open());
    t.h.ack();
    assert!(t.h.instance.stall_lines(partner).is_some(), "vacuum guard");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_player_under_a_merchant_ban_makes_no_order() {
    let mut f = at_the_market().await;
    let viewer = f.t.h.viewer;
    let wares = || vec![goods(SWORD, 12, 1, 1, "90")];
    f.t.punish(viewer, Kind::MerchantPunishment);
    let mark = f.t.mark();
    f.sells(wares());
    assert!(f.asked().is_empty());
    assert_eq!(f.open_failed(mark), 1);
    assert_eq!(f.t.told_kinds(mark), [Kind::MerchantPunishment]);
    f.t.pardon(viewer);
    f.sells(wares());
    assert_eq!(f.asked().len(), 1, "vacuum guard: it sells without one");
}

/// A hired merchant is neither hired nor bought from. One that stands already may be sent away.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_player_under_a_merchant_ban_hires_none_and_buys_at_none() {
    let mut f = before_a_merchant().await;
    let viewer = f.t.h.viewer;
    let mark = f.t.mark();
    f.t.punish(viewer, Kind::MerchantPunishment);
    f.buy(0, 4);
    assert!(f.asked().is_empty());
    assert_eq!(f.t.told_kinds(mark), [Kind::MerchantPunishment]);
    f.t.pardon(viewer);
    f.buy(0, 4);
    let asked = f.asked();
    assert!(
        matches!(asked[..], [MarketCommand::Buy { count: 4, .. }]),
        "vacuum guard: {asked:?}"
    );

    let mut f = fair().await;
    let viewer = f.t.h.viewer;
    f.t.h
        .move_to(f.t.partner, VIEWER + Vec3::new(900.0, 0.0, 0.0));
    let hire = pawn::ServerPazarKurNativeV2Params {
        is_offline: true,
        new_pazar_itemler: Some(vec![goods(SWORD, 12, 1, 1, "90")]),
    };
    f.t.punish(viewer, Kind::MerchantPunishment);
    let mark = f.t.mark();
    f.t.rpc(&hire);
    assert!(f.asked().is_empty());
    assert_eq!(f.open_failed(mark), 1);
    f.t.pardon(viewer);
    f.t.rpc(&hire);
    let asked = f.asked();
    assert!(
        matches!(asked[..], [MarketCommand::Open(_)]),
        "vacuum guard: {asked:?}"
    );
}

/// The box stays closed while the ban holds, also for an entry that was asked for before it began and waits
/// for its turn.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_player_under_a_merchant_ban_takes_nothing_from_the_box() {
    let mut f = fair().await;
    let viewer = f.t.h.viewer;
    f.tell(|own| {
        for (id, gold) in [(41, 87), (42, 50)] {
            let claim = ClaimRow {
                id: ClaimId(id),
                owner: CharacterId(1),
                reason: ClaimReason::Sold,
                content: ClaimContent::Gold { gold, tax: 1 },
                listing: None,
                sold: None,
                created_at: Timestamp::UNIX_EPOCH,
            };
            own.claims.insert(claim.id, claim);
        }
    });
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerGetofflineinventoryParams {});
    let lists =
        f.t.calls::<pawn::ClientNativeOfflineShopInventortyParams>(mark);
    let list = lists[0].inventory_list.clone().unwrap();
    let take = |place: usize, amount: i32| pawn::ServerGetOfflineInventorySlotItemParams {
        npc: None,
        itemslot: Some(i32::try_from(place).unwrap()),
        item_id: Some(list[place].ivn_item.item_num),
        amount: Some(amount),
        is_action_house: true,
    };
    let collect = |id| MarketCommand::Collect { claim: ClaimId(id) };
    f.t.punish(viewer, Kind::MerchantPunishment);
    let mark = f.t.mark();
    f.t.rpc(&take(0, 87));
    assert!(f.asked().is_empty());
    assert_eq!(f.t.told_kinds(mark), [Kind::MerchantPunishment]);
    f.t.pardon(viewer);
    f.t.rpc(&take(0, 87));
    f.t.rpc(&take(1, 50));
    assert_eq!(f.asked(), [collect(41)], "vacuum guard; the second waits");
    f.t.punish(viewer, Kind::MerchantPunishment);
    f.tell(|own| {
        own.claims.remove(&ClaimId(41));
    });
    assert!(f.asked().is_empty(), "the ban came before its turn");
}

/// A ban given while the player is in the game ends its stay; a mute does not. An older change and one for
/// another admission change nothing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_banned_player_is_disconnected() {
    let mut t = beside_a_partner().await;
    let (partner, admission) = (t.partner, t.partner_admission);
    t.change(partner, admission, 2, Kind::ChatPunishment);
    t.change(partner, admission, 1, Kind::LoginPunishment);
    let other = AdmissionId::new(admission.get() + 1_000);
    t.change(partner, other, 3, Kind::LoginPunishment);
    let player = t.h.instance.player(partner).expect("still here");
    let kinds: Vec<_> = player.player.punishments.rows().iter().collect();
    assert_eq!(kinds.len(), 1);
    assert_eq!(kinds[0].kind, Kind::ChatPunishment);
    t.change(partner, admission, 3, Kind::LoginPunishment);
    assert!(t.h.instance.player(partner).is_none());
    assert!(t.h.instance.player(t.h.viewer).is_some());
}

/// A ban with a later start takes effect without another word from World.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_later_ban_starts_by_itself() {
    let mut t = beside_a_partner().await;
    let partner = t.partner;
    let start = t.wall() + Duration::from_secs(30);
    let ban = Punishments::from_rows(&[PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(CharacterId(1)),
        kind: i16::from(u8::from(Kind::LoginPunishment)),
        starts_at: start,
        ends_at: None,
    }]);
    t.h.instance.player_mut(partner).unwrap().punishments = Arc::new(ban);
    for _ in 0..29 {
        t.h.clock.advance(Duration::from_secs(1));
        t.h.ack();
    }
    assert!(t.h.instance.player(partner).is_some());
    t.h.clock.advance(Duration::from_secs(2));
    t.h.ack();
    assert!(t.h.instance.player(partner).is_none());
}

/// Phase 8 Task 19: a basic attack under kind 5 (`/DisableAttack`) and a town return under kind 9 (the jail's)
/// are refused, and the client is told the punishment's own line once; without it nothing is told.
// covers: rpc:ModularPlayerCharacter_C.Client_UpdatePunishment
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_refused_attack_or_teleport_tells_the_punishments_line() {
    use ro_protocol::TcpMessage;
    use ro_protocol::enums::ReplicationType;
    use ro_protocol::tcp::{BasicAttackRequest, TownReturnRequest};
    type Request = (Kind, fn(u64) -> TcpMessage);
    let requests: [Request; 2] = [
        (Kind::AttackAndSkillPunishment, |target| {
            TcpMessage::BasicAttackRequest(BasicAttackRequest {
                request_flag: 1,
                target_registry: ReplicationType::PlayerRep,
                target_actor_id: target,
            })
        }),
        (Kind::TeleportPunishment, |_| {
            TcpMessage::TownReturnRequest(TownReturnRequest {})
        }),
    ];
    for (kind, request) in requests {
        let mut t = beside_a_partner().await;
        let viewer = t.h.viewer;
        let target =
            t.h.instance
                .player(t.partner)
                .unwrap()
                .player
                .actor_id
                .get();
        let mark = t.mark();
        t.h.send_tcp(request(target));
        t.h.ack();
        assert!(t.told_kinds(mark).is_empty(), "vacuum guard: {kind:?}");
        t.punish(viewer, kind);
        let mark = t.mark();
        t.h.send_tcp(request(target));
        t.h.ack();
        assert_eq!(t.told_kinds(mark), [kind]);
    }
}
