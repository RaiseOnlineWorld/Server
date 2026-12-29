//! Trades in the instance (Phase 4 Task 10, [`crate::trade`]): who trades with whom, the requests, the
//! offers and the end of a trade. Everything here runs in the apply phase (the requests of the inbound
//! seam, the ends the compute phase proposed) or reads in compute (`sweep.rs`).
//!
//! **One trade per player.** A player asks one other player at a time, is asked by one at a time, and a
//! player who trades is busy ([`crate::player::Player::is_busy`]): no NPC service, bank, upgrade, shop or
//! bag operation starts meanwhile, and nobody else can ask it.
//!
//! **The stages.** Asked (the question is open), Open (both windows show the offers), Committing (the
//! Exchange of both sides waits for its database commit, `commit.rs`). Until Committing nothing is written.

mod commit;
mod holders;
mod offers;
mod sweep;
mod unshown;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

use ro_db::clan::ClanAuthority;
use ro_protocol::TcpMessage;
use ro_protocol::enums::ETradeType;
use ro_protocol::facts;
use ro_protocol::ue::ObjectRef;
use tokio::sync::oneshot;

use super::Instance;
use crate::item::{ItemCall, ItemTxnFailure, TxnId};
use crate::moderation::punishment::Forbidden;
use crate::player::Player;
use crate::trade::wire::{CANCEL_REQUEST, TradeCall};
use crate::trade::{Offer, TradeRpc, event};
use crate::unit::PlayerId;
use crate::zone::channel_info::fact_i32;

pub(super) use sweep::TradeEnd;
pub(in crate::instance) use unshown::Unshown;

/// How far apart two players may be to trade, in cm (`udp.trade.request_range_cm`): they must stand
/// closer.
pub(super) const RANGE_CM: i32 = fact_i32(facts::UDP_TRADE_REQUEST_RANGE_CM);
/// How long a question waits for its answer (`udp.trade.request_timeout_s`, guessed).
pub(super) fn request_timeout() -> Duration {
    Duration::from_secs(u64::from(
        fact_i32(facts::UDP_TRADE_REQUEST_TIMEOUT_S).unsigned_abs(),
    ))
}
/// The time between two requests of one player (`udp.trade.request_cooldown_ms`, guessed).
fn request_cooldown() -> Duration {
    Duration::from_millis(u64::from(
        fact_i32(facts::UDP_TRADE_REQUEST_COOLDOWN_MS).unsigned_abs(),
    ))
}

/// Whether two players stand close enough to trade.
pub(super) fn within_range(a: &Player, b: &Player) -> bool {
    f64::from(a.unit.position.distance(b.unit.position)) < f64::from(RANGE_CM)
}

/// Where a trade is.
#[derive(Debug)]
pub(super) enum Stage {
    /// The question waits for its answer since then.
    Asked(Instant),
    /// Both windows are open.
    Open,
    /// The Exchange of both sides waits for its commit.
    Committing {
        /// The transaction id both sides carry.
        txn: TxnId,
        /// The writer's answer; taken once it arrived.
        done: Option<oneshot::Receiver<Result<(), ItemTxnFailure>>>,
        /// A first attempt was refused because a new serial was taken: this one runs with new serials.
        retried: bool,
    },
}

/// One trade: side 0 asked, side 1 was asked.
#[derive(Debug)]
pub(super) struct Trade {
    pub(super) sides: [PlayerId; 2],
    /// The window: the player trade (`Normal`) or an event window ([`crate::trade::event`]).
    pub(super) kind: ETradeType,
    pub(super) stage: Stage,
    pub(super) offers: [Offer; 2],
    /// Which side confirmed the offers as they are; a change of an offer clears both.
    pub(super) confirmed: [bool; 2],
    /// Which side of an event window pressed Ready after both confirmed (status `PVPREADY`).
    pub(super) ready: [bool; 2],
    /// A purchase at a stall (`stall.rs`, Phase 6 Task 16a): side 0 sells, side 1 buys. It has no window and
    /// goes straight to its Exchange; its end is the stall's.
    pub(super) sale: Option<Sale>,
    /// What the window of each side does not show yet.
    pub(super) unshown: [Unshown; 2],
}

/// Which line of which stall a purchase is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sale {
    /// The number of the stall.
    pub(super) stall: u64,
    /// The line.
    pub(super) line: usize,
    /// Pieces.
    pub(super) count: u32,
}

impl Trade {
    /// The side of `player` and of its partner.
    fn side_of(&self, player: PlayerId) -> Option<(usize, usize)> {
        let [a, b] = self.sides;
        if player == a {
            Some((0, 1))
        } else if player == b {
            Some((1, 0))
        } else {
            None
        }
    }

    /// The player of `side`.
    fn player(&self, side: usize) -> PlayerId {
        if side == 0 {
            self.sides[0]
        } else {
            self.sides[1]
        }
    }
}

/// The trades of an instance.
#[derive(Debug, Default)]
pub(super) struct Trades {
    next: u64,
    pub(super) open: BTreeMap<u64, Trade>,
    of: HashMap<PlayerId, u64>,
    last_request: HashMap<PlayerId, Instant>,
    /// The players whose option refuses every request (`SendServerTradeBLock`).
    blocked: HashSet<PlayerId>,
}

impl Trades {
    /// The trade of `player`, if it has one.
    pub(super) fn key_of(&self, player: PlayerId) -> Option<u64> {
        self.of.get(&player).copied()
    }

    /// Adds `trade` under a new key; gives it back, nothing added, when one of its players has a trade
    /// already (one trade per player).
    fn insert(&mut self, trade: Trade) -> Result<u64, Box<Trade>> {
        if trade
            .sides
            .iter()
            .any(|player| self.of.contains_key(player))
        {
            return Err(Box::new(trade));
        }
        self.next = self.next.saturating_add(1);
        for player in trade.sides {
            self.of.insert(player, self.next);
        }
        self.open.insert(self.next, trade);
        Ok(self.next)
    }

    /// Adds the purchase `sale`: its two players are in no trade, so either can have others beside it.
    pub(super) fn insert_sale(&mut self, sale: Trade) -> u64 {
        self.next = self.next.saturating_add(1);
        self.open.insert(self.next, sale);
        self.next
    }

    /// Takes the trade `key` out.
    pub(super) fn remove(&mut self, key: u64) -> Option<Trade> {
        let trade = self.open.remove(&key)?;
        for player in trade.sides {
            if self.of.get(&player) == Some(&key) {
                self.of.remove(&player);
            }
        }
        Some(trade)
    }

    /// A player left the instance: its option and its request time go with it.
    fn forget(&mut self, player: PlayerId) {
        self.blocked.remove(&player);
        self.last_request.remove(&player);
    }
}

/// Whether `player` may ask for a trade or accept one: [`may_trade`], no exchange of its waits for its commit,
/// and it is registered for no event and no dungeon group (G-P4-79).
fn may_start_trade(placed: &super::InstancePlayer) -> bool {
    may_trade(placed)
        && !placed.player.has_pending_txn()
        && !placed.is_registered
        && !placed.is_in_pool
}

/// Whether `player` may go on with the trade it is in, up to its confirmation: alive, no stall, no
/// gathering, no zone transfer and no leave under way. An exchange that waits beside the window (a pick-up,
/// the removal of an ended item) does not end it: an offered slot and the offered gold are held against
/// every other transaction ([`crate::item::Inventory::is_locked`]), so it touches none of them, and the
/// trade's own Exchange is planned beside its locks, its room and its gold as any two exchanges are.
fn may_trade(placed: &super::InstancePlayer) -> bool {
    let player = &placed.player;
    !player.is_dead() && !player.is_occupied() && !placed.transfer_pending() && !placed.is_leaving()
}

impl Instance {
    /// Apply phase: one trade request of the player `id` (the inbound seam).
    pub(super) fn on_trade_rpc(&mut self, id: PlayerId, rpc: TradeRpc) {
        match rpc {
            TradeRpc::Request { target, kind } => self.trade_request(id, target, kind),
            TradeRpc::Agree { kind } => self.trade_agree(id, kind),
            TradeRpc::CancelWait => {
                if let Some(key) = self.trades.key_of(id)
                    && matches!(
                        self.trades.open.get(&key).map(|t| &t.stage),
                        Some(Stage::Asked(_))
                    )
                {
                    self.end_trade(key, TradeEnd::Cancelled);
                }
            }
            TradeRpc::Cancel => {
                if let Some(key) = self.trades.key_of(id) {
                    self.end_trade(key, TradeEnd::Cancelled);
                }
            }
            TradeRpc::Block { blocked } => {
                if blocked {
                    self.trades.blocked.insert(id);
                } else {
                    self.trades.blocked.remove(&id);
                }
            }
            TradeRpc::Item { slot, count } => self.trade_item(id, slot, count),
            TradeRpc::Gold { amount } => self.trade_gold(id, amount),
            TradeRpc::Decide { kind } => self.trade_decide(id, kind),
            TradeRpc::Ready { kind } => self.trade_ready(id, kind),
        }
    }

    /// A trade request of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn trade_rpc(&mut self, id: PlayerId, rpc: TradeRpc) {
        self.on_trade_rpc(id, rpc);
    }

    /// The two players of the trade (a question or a window) of `player`, the asker first. Test support only.
    #[doc(hidden)]
    pub fn trade_of(&self, player: PlayerId) -> Option<[PlayerId; 2]> {
        let key = self.trades.key_of(player)?;
        self.trades.open.get(&key).map(|trade| trade.sides)
    }

    /// The kind of the trade of `player` and which of its sides pressed Ready. Test support only.
    #[doc(hidden)]
    pub fn trade_kind_of(&self, player: PlayerId) -> Option<(ETradeType, [bool; 2])> {
        let key = self.trades.key_of(player)?;
        self.trades
            .open
            .get(&key)
            .map(|trade| (trade.kind, trade.ready))
    }

    /// What `player` leads, as an event window asks ([`event::leaders_fit`]).
    fn leads(&self, player: PlayerId) -> event::Leads {
        let Some(placed) = self.players.get(player) else {
            return event::Leads::default();
        };
        let player = &placed.player;
        event::Leads {
            clan: player
                .clan
                .as_ref()
                .map(|clan| (clan.id, clan.authority == ClanAuthority::Leader)),
            party: player.party.map(|party| (party.id, party.leader)),
        }
    }

    /// The pawn of `player` as a client names it, once it has one. Test support only.
    #[doc(hidden)]
    pub fn pawn_ref(&self, player: PlayerId) -> Option<ObjectRef> {
        self.pawn_of(player)
    }

    /// The player `id` dropped the player `removed` from its clan PvP roster (`Server_ClanMemberRemoved`, R20):
    /// the partner of its trade window, when it has one, hears that the player leaves its clan PvP list (K403
    /// (1), R15: [`crate::trade::wire::member_removed`]).
    pub(in crate::instance) fn tell_partner_member_removed(&mut self, id: PlayerId, removed: i32) {
        let Some(sides) = self.trade_of(id) else {
            return;
        };
        let partner = if sides[0] == id { sides[1] } else { sides[0] };
        let row = crate::trade::wire::member_removed(removed);
        self.trade_call(partner, TradeCall::AcceptedList(Box::new(row)));
    }

    /// Queues a trade record for `player`.
    pub(super) fn trade_call(&mut self, player: PlayerId, call: TradeCall) {
        self.queue_item_call(player, ItemCall::Trade(Box::new(call)));
    }

    /// The pawn of `player`, as another client names it.
    fn pawn_of(&self, player: PlayerId) -> Option<ObjectRef> {
        let ids = self.players.get(player)?.actor_ids()?;
        Some(ObjectRef::new(ids.pawn.0))
    }

    /// The player whose pawn `pawn` is.
    pub(in crate::instance) fn player_of_pawn(&self, pawn: &ObjectRef) -> Option<PlayerId> {
        self.players
            .iter()
            .find(|(_, placed)| {
                placed
                    .actor_ids()
                    .is_some_and(|ids| ids.pawn.0 == pawn.net_guid)
            })
            .map(|(id, _)| id)
    }

    /// Whether `a` and `b` stand close enough to trade and are no enemies.
    pub(super) fn may_trade_together(&self, a: &Player, b: &Player) -> bool {
        let rules = self.event_rules().zone;
        let enemies = if a.nation == b.nation {
            rules.attack_same_nation
        } else {
            rules.attack_other_nation
        };
        within_range(a, b) && !enemies
    }

    /// `SendServerTradeTarget`: the checks of the official server half (`docs/phase-4/re-player-trade.md`),
    /// then the question to the player asked. A refused request is answered with
    /// `ClinetTradeBaslatilmadi`, which closes the asker's waiting message (`guessed`).
    fn trade_request(&mut self, id: PlayerId, target: Option<ObjectRef>, kind: ETradeType) {
        if self.is_refused(id, Forbidden::Trade) {
            self.trade_call(id, TradeCall::NotStarted);
            return;
        }
        let now = self.tick_at;
        let asked = target.as_ref().and_then(|pawn| self.player_of_pawn(pawn));
        let refused = self.request_refused(id, asked, kind, now);
        if let Some(why) = refused {
            tracing::debug!(?id, why, "trade request refused");
            if why == BLOCKED {
                self.trade_text(id, facts::UDP_TRADE_TEXT_BLOCKED);
            }
            self.trade_call(id, TradeCall::NotStarted);
            return;
        }
        let Some(asked) = asked else {
            return;
        };
        self.trades.last_request.insert(id, now);
        // The player asked asks back: that is its answer.
        if let Some(key) = self.trades.key_of(asked)
            && self
                .trades
                .open
                .get(&key)
                .is_some_and(|t| t.sides == [asked, id])
        {
            self.trade_agree(id, kind);
            return;
        }
        let Some(pawn) = self.pawn_of(id) else {
            self.trade_call(id, TradeCall::NotStarted);
            return;
        };
        let inserted = self.trades.insert(Trade {
            sides: [id, asked],
            kind,
            stage: Stage::Asked(now),
            offers: [Offer::default(), Offer::default()],
            confirmed: [false, false],
            ready: [false, false],
            sale: None,
            unshown: [Unshown::default(), Unshown::default()],
        });
        if inserted.is_err() {
            self.trade_call(id, TradeCall::NotStarted);
            return;
        }
        if let Some(placed) = self.players.get(asked) {
            let call = placed.player.trade_asked(pawn, kind);
            self.trade_call(asked, call);
        }
    }

    /// Why the request of `id` to `asked` is refused; `None` when it is not.
    fn request_refused(
        &self,
        id: PlayerId,
        asked: Option<PlayerId>,
        kind: ETradeType,
        now: Instant,
    ) -> Option<&'static str> {
        if !event::is_served(kind) {
            return Some("a trade of a kind not served (kind 4 never reaches the wire, RE-C7-7)");
        }
        let Some(asker) = self.players.get(id) else {
            return Some("no such player");
        };
        if !may_start_trade(asker) || asker.player.trading() {
            return Some("the asker is busy");
        }
        // The official request refuses while either side has a `ComBatPlayer` (G-P4-79).
        if self.duels.is_busy(id) || asked.is_some_and(|asked| self.duels.is_busy(asked)) {
            return Some("a duel");
        }
        let too_soon = self
            .trades
            .last_request
            .get(&id)
            .is_some_and(|at| now.saturating_duration_since(*at) < request_cooldown());
        if too_soon {
            return Some("the asker asked a moment ago");
        }
        let Some(asked) = asked.filter(|asked| *asked != id) else {
            return Some("no other player of the instance");
        };
        let Some(target) = self.players.get(asked) else {
            return Some("no such player");
        };
        if target.player.unit.hidden_from(&asker.player.unit) {
            return Some("the player asked is hidden");
        }
        let asked_back = self
            .trades
            .key_of(asked)
            .and_then(|key| self.trades.open.get(&key))
            .is_some_and(|t| t.sides == [asked, id] && matches!(t.stage, Stage::Asked(_)));
        // One trade per player: a question waiting for its answer counts as a trade (the official
        // `SendServerTradeTarget` refuses while either side has a trade status, set at the question).
        if !may_start_trade(target)
            || self.forbids(asked, Forbidden::Trade)
            || (self.trades.key_of(asked).is_some() && !asked_back)
            || (self.trades.key_of(id).is_some() && !asked_back)
        {
            return Some("the player asked is busy");
        }
        if !self.may_trade_together(&asker.player, &target.player) {
            return Some("too far or an enemy");
        }
        let room = self
            .session
            .content
            .zones
            .definition(self.def.zone)
            .map(|zone| zone.room_type);
        if !event::room_allows(kind, room) {
            return Some("the 1vs1 is asked only in no room (canUse1v1Request)");
        }
        if !event::leaders_fit(kind, self.leads(id), self.leads(asked)) {
            return Some("the event window needs two leaders");
        }
        if self.trades.blocked.contains(&asked) {
            return Some(BLOCKED);
        }
        None
    }

    /// `ServerTradeAgree`: the player asked accepts, both windows open (`ExchangeAgreeTradeClinetSend`).
    fn trade_agree(&mut self, id: PlayerId, kind: ETradeType) {
        let Some(key) = self.trades.key_of(id) else {
            return;
        };
        let Some(trade) = self.trades.open.get(&key) else {
            return;
        };
        if kind != trade.kind || !matches!(trade.stage, Stage::Asked(_)) || trade.sides[1] != id {
            tracing::debug!(?id, "trade agree out of place: ignored");
            return;
        }
        let [a, b] = trade.sides;
        let is_banned = self.is_refused(id, Forbidden::Trade) || self.forbids(a, Forbidden::Trade);
        let fits = match (self.players.get(a), self.players.get(b)) {
            (Some(pa), Some(pb)) => {
                may_start_trade(pa)
                    && may_start_trade(pb)
                    && !self.duels.is_busy(a)
                    && !self.duels.is_busy(b)
                    && self.may_trade_together(&pa.player, &pb.player)
            }
            _ => false,
        };
        if is_banned || !fits {
            self.end_trade(key, TradeEnd::Cancelled);
            return;
        }
        if let Some(trade) = self.trades.open.get_mut(&key) {
            trade.stage = Stage::Open;
            trade.unshown = [Unshown::window(), Unshown::window()];
        }
        for player in [a, b] {
            if let Some(placed) = self.players.get_mut(player) {
                placed.player.set_trading(true);
            }
        }
    }

    /// A refusal text (s2c 0x27/0x15, as the server half's `ClinetWriteLogFromServer(16, …)`).
    fn trade_text(&mut self, id: PlayerId, text: &str) {
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.bag_refusal(text);
            self.queue_tcp(id, TcpMessage::WriteLogFromServer(line));
        }
    }

    /// The question of a request ends: both hear `ExchangeCancelClinetSend(3)`.
    fn request_ended(&mut self, trade: &Trade) {
        for player in trade.sides {
            if let Some(placed) = self.players.get(player) {
                let call = placed.player.trade_cancelled(CANCEL_REQUEST);
                self.trade_call(player, call);
            }
        }
    }

    /// Apply phase: `player` leaves the instance; a trade it is part of ends unless its Exchange waits for
    /// its commit.
    pub(super) fn trade_left(&mut self, player: PlayerId) {
        if let Some(key) = self.trades.key_of(player) {
            let committing = matches!(
                self.trades.open.get(&key).map(|t| &t.stage),
                Some(Stage::Committing { .. })
            );
            if !committing {
                self.end_trade(key, TradeEnd::Left(player));
            }
        }
        self.trades.forget(player);
        self.stall_left(player);
        self.market_left(player);
        self.clan_member_gone(player);
    }
}

/// The refusal of a request to a player whose option refuses them.
const BLOCKED: &str = "the player asked refuses requests";

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(sides: [PlayerId; 2]) -> Trade {
        Trade {
            sides,
            kind: ETradeType::Normal,
            stage: Stage::Asked(Instant::now()),
            offers: [Offer::default(), Offer::default()],
            confirmed: [false, false],
            ready: [false, false],
            sale: None,
            unshown: [Unshown::default(), Unshown::default()],
        }
    }

    /// The backstop of one trade per player: a trade of a player that has one is not added, and the
    /// first one keeps its players.
    #[test]
    fn a_player_with_a_trade_gets_no_second_one() {
        let mut keys: slotmap::SlotMap<PlayerId, ()> = slotmap::SlotMap::with_key();
        let [p1, p2, p3, p4] = [(); 4].map(|()| keys.insert(()));
        let mut trades = Trades::default();
        let first = trades.insert(asked([p1, p2])).ok();
        assert!(first.is_some(), "vacuum guard");
        assert!(trades.insert(asked([p3, p2])).is_err());
        assert!(trades.insert(asked([p1, p4])).is_err());
        assert_eq!(trades.key_of(p2), first);
        assert_eq!(trades.open.len(), 1);
        assert!(trades.insert(asked([p3, p4])).is_ok());
    }
}
