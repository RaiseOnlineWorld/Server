//! Inbound messages of an instance and the input phase that drains them (spec 9.3 step 1).
//!
//! I/O tasks and World write to the bounded inbound queue; the tick only drains it with
//! `try_recv` (R-ARCH-1). Decoding happens in the I/O tasks (spec 10), so the tick receives typed
//! messages.

use super::{Instance, TickPart};
use crate::player::correction::CorrectionCandidate;
use crate::world::{AdmissionId, ChannelListUpdate, TcpAdmission, TransferAnswer};
use crate::zone::{LatencyProbe, OutboundDatagram, UdpLinkId};
use bytes::Bytes;
use glam::Vec3;
use ro_net_tcp::TcpSender;
use ro_net_ue::UeConnection;
use ro_util::CharacterId;
use ro_util::credential::SessionKey;
use std::net::SocketAddr;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::{mpsc, oneshot};

/// A message to an instance: from World, from the zone endpoints (spec 8 "Network routing") or
/// from the server wiring.
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "a decoded TCP message is moved once from the reader task into the bounded queue; \
              boxing it would allocate per message, and the queue's memory is capped by its \
              configured capacity"
)]
pub enum InstanceInput {
    /// A zone TCP login World admitted to this instance (Task 31). The apply phase turns it into a
    /// player (Task 32, `zone::tcp_session`) and calls [`TcpAdmission::hand_over`] only after the
    /// player is in; an admission the instance does not take is dropped and its guard reports
    /// `SaveCommitted::NotLoaded`.
    PlayerJoin(Box<PlayerJoin>),
    /// The UDP connection of an admitted player, handed over by the UDP endpoint after its NMT
    /// login (Task 31); the instance continues with NMT_Welcome (`zone::udp_join`).
    UdpAttach(Box<UdpAttach>),
    /// The UDP endpoint closed a link whose connection this instance owns (or was being handed):
    /// idle timeout, a new handshake from the same address, or a moved link replacing it. The
    /// engine treats a closed connection as the player leaving; here the player's UDP session ends
    /// at once, and the endpoint sends the [`InstanceInput::PlayerLeave`] of the admission
    /// `udp_lost_player_ms` after it last heard from the link (G-P8-11 (c), K275): the GuidHash is
    /// used up, so the player cannot get another link without a new login. A link that is not the
    /// player's current one is ignored, as for [`InstanceInput::Udp`]. Never dropped: the endpoint
    /// delivers it with `send().await`. The same link may be detached twice: a link closed while its
    /// attach waited for room in this queue is detached once when it closes and once more after the
    /// attach is delivered, since the first may arrive before the attach (`endpoint_udp/attach.rs`).
    UdpDetached {
        /// The character of the link.
        character: CharacterId,
        /// The link that closed.
        link: UdpLinkId,
    },
    /// A player leaves the instance.
    PlayerLeave {
        /// The leaving character.
        character: CharacterId,
        /// The admission that is leaving; a leave of an older admission of the same character
        /// (a late report of a replaced connection) is ignored.
        admission: AdmissionId,
        /// Why it leaves.
        reason: LeaveReason,
    },
    /// K423 (6), K391 (2): the clan of the player moved to the other nation. World sends it right before the
    /// [`InstanceInput::PlayerLeave`] that drops the player, so its leave saves it in Dorion when it stands on a map of
    /// the nation left. Never dropped: World delivers it with `send().await`.
    ClanNationChanged {
        /// The player's character.
        character: CharacterId,
        /// Its admission; another one was loaded with the new nation itself.
        admission: AdmissionId,
    },
    /// A decoded zone TCP message from a player's client.
    Tcp {
        /// The sending character.
        character: CharacterId,
        /// The admission of the connection that read it. A message of another admission than the
        /// player's current one (a replaced connection's last frames reaching the instance after
        /// the newer join) is dropped, as a [`InstanceInput::PlayerLeave`] of an older admission
        /// is ignored (G-P2-23).
        admission: AdmissionId,
        /// The decoded message.
        msg: ro_protocol::TcpMessage,
    },
    /// A raw UDP datagram from a player's client, after its connection was attached.
    Udp {
        /// The sending character.
        character: CharacterId,
        /// The UDP link the datagram arrived on ([`UdpAttach::link`]); a datagram of a link that
        /// is not the player's current one is ignored.
        link: UdpLinkId,
        /// The client id of the link's last handshake: a client that moved to another address (K107)
        /// may come back with another one, and the connection then takes it over (G-P8-11 (b)).
        client_id: u8,
        /// The datagram bytes.
        datagram: Bytes,
    },
    /// The UDP endpoint's latency mark behind a datagram (Phase 8 Task 6): it changes nothing and goes
    /// back behind the datagrams of this tick.
    LatencyProbe(LatencyProbe),
    /// A violation an endpoint saw on a connection that has logged in (Phase 8 Task 19); counted and
    /// logged there already. Before the login there is no admission, and so no such report. May be
    /// dropped when the queue is full.
    Violation {
        /// Whose connection it was.
        character: CharacterId,
        /// The admission of that connection; a report of an older one is dropped.
        admission: AdmissionId,
        /// What happened.
        violation: crate::violation::Violation,
        /// When.
        at: std::time::Instant,
    },
    /// World's word on a violation that many players of the server share (Phase 8 Task 19): with
    /// `is_paused` it is most likely a fault of ours and its rules stop, without it they work again.
    SharedFault {
        /// The violation.
        cause: crate::violation_policy::Signature,
        /// Whether its rules stop.
        is_paused: bool,
    },
    /// A full GM's ban or its end, for every joined player of the instance (K377 (2), World's
    /// [`crate::world::WorldHandle::announce_ban`]): the apply phase queues the record on each player's UDP session.
    BanNotice(crate::gm::BanNotice),
    /// The developer test shop opens or closes from now on (Phase 8 Task 21, G-P3-57).
    TestShop {
        /// Whether it is open.
        is_open: bool,
    },
    /// Stop the instance: every player leaves with [`LeaveReason::InstanceShutdown`] and the task
    /// ends after this tick.
    Shutdown,
    /// A development command (plan Task 37, R-04 live test): send a correction candidate to a
    /// character's client. Only the development server wiring sends it; production never
    /// registers the command.
    DevSendPosition(Box<DevSendPosition>),
    /// The zone's open channels, in channel-number order: World sends it to every instance of the
    /// zone when a channel opens or closes; the apply phase turns it into
    /// `SocialGameState_C.zoneChannelInfo` (`zone::channel_info`, Task 17).
    ChannelList(ChannelListUpdate),
    /// Which players see a character now (Phase 2 Task 18: the in-range recipients of a Say line).
    /// Answered from the observer index in the apply phase; nothing changes.
    ObserversOf(Box<ObserversOf>),
    /// A GM command for this instance (Phase 2 Task 29, [`crate::gm`]): World routes the admin
    /// API's and the other instances' GM commands here.
    Gm(Box<crate::gm::GmOrder>),
    /// World's answer to a zone transfer this instance asked for (Phase 2 Task 27,
    /// [`crate::world::TransferPort`]): the destination and its TeleportHash, or the refusal.
    Transfer(Box<TransferAnswer>),
    /// World moves a player into a room or home from one (Phase 7 Task 4a, [`crate::world::room`]);
    /// applied as the transfer answer it amounts to.
    Room(Box<crate::world::RoomOrder>),
    /// The persistence writer answered an item transaction of a player (spec 11.4, Phase 3 Task
    /// 15): committed, or why not. The instance makes this input itself, in its input phase, from
    /// the reply channel of the transaction (`instance::items`); nothing else sends it.
    ItemTxnDone {
        /// The character of the transaction.
        character: CharacterId,
        /// The transaction.
        txn: crate::item::TxnId,
        /// How its database transaction ended.
        result: Result<(), crate::item::ItemTxnFailure>,
    },
    /// The persistence writer answered the trade `trade` (Phase 4 Task 10).
    TradeDone {
        /// The trade.
        trade: u64,
        /// How its database transaction ended.
        result: Result<(), crate::item::ItemTxnFailure>,
    },
    /// A web shop purchase paid with the character's Action Points or gold (Phase 4 Task 28, K203):
    /// answered once its transaction committed or was refused.
    ShopPurchase(Box<crate::cash_shop::ShopPurchaseOrder>),
    /// A claim of a kept item (K319, [`crate::item_recovery`]) from the server wiring of the clan socket:
    /// answered once its transaction committed or was refused.
    ItemRecoveryClaim(Box<crate::item_recovery::ClaimOrder>),
    /// Rewards of a player wait in the database (Phase 7 Task 7, [`crate::reward`]): the server's own write
    /// committed them. The input phase only notes it (`instance::rewards`); the lines are read off the
    /// tick.
    RewardParked {
        /// The character they wait for.
        character: CharacterId,
    },
    /// The clan socket asks for the spin board (Phase 7 Task 28, [`crate::daily::spin_board`]). The input phase keeps
    /// it for the end of the apply phase (`instance::spin`).
    Spin(Box<crate::daily::spin_board::SpinInput>),
    /// The dungeon desk speaks (Phase 7 Task 10, [`crate::event::dungeon::port`]). The input phase keeps it for
    /// the end of the apply phase (`instance::dungeon`).
    Dungeon(Box<crate::event::dungeon::port::DungeonInput>),
    /// A social service has something for one of the players (Phase 6 Task 4, [`crate::social`]): its side
    /// of a payment, its new state, or a refusal.
    Social(Box<crate::social::SocialDelivery>),
    /// World's counts of a capped item after an instance reported a drop of it (Phase 3 Task 30,
    /// R-ARCH-3, [`crate::instance::DropLimitPort`]): sent to every instance, and to a channel when
    /// it opens (the counts so far).
    DropLimitCounts {
        /// The item.
        item: ro_util::ItemId,
        /// The server-wide counts.
        counts: crate::loot::limits::DropCounts,
        /// The answer to this instance's own report (fix round 1 of the task review, I-2: another
        /// instance's answer must not clear its pending item).
        own: bool,
    },
    /// A GM changed what a player here is punished with (Phase 6 Task 19): all its punishments, with their
    /// times. Never dropped: World delivers it with `send().await`.
    Punished {
        /// The player's character.
        character: CharacterId,
        /// Its admission; another one was loaded with the new rows itself.
        admission: AdmissionId,
        /// Counts the changes of the account; an older one comes too late.
        version: u64,
        /// Everything it is punished with.
        punishments: std::sync::Arc<crate::moderation::punishment::Punishments>,
    },
    /// What World tells the instance about the parties of its players (Phase 5 Task 7,
    /// [`crate::party`]). World queues it without waiting and in order.
    Party(crate::party::PartyInput),
    /// What the event director tells the instance (Phase 7 Task 6, [`crate::event::message`]).
    Event(crate::event::message::EventInput),
    /// The titles of a character, whenever World's boards or the king change them, and after its entry
    /// (Phase 7 Task 26). A character that left is ignored.
    Titles(Box<crate::world::ranking::title::TitleUpdate>),
    /// The bonus events that run on the server (Phase 7 Task 24): World sends the whole list to every
    /// instance when it changes, and to a channel or room when it opens.
    Bonuses(crate::event::bonus::BonusUpdate),
}

/// Asks for the characters whose players see `character`'s pawn now (the observer index, Task 14).
#[derive(Debug)]
pub struct ObserversOf {
    /// The character whose observers are asked for.
    pub character: CharacterId,
    /// The observers' characters, in player order; `None` when the character is not in this
    /// instance or interest management is off.
    pub reply: oneshot::Sender<Option<Vec<CharacterId>>>,
}

/// Send `candidate` towards `target` to `character`'s client (Task 37). The player entity writes
/// the message (R-PROTO-6); a candidate that moves the pawn also places the server's unit at
/// `target` and re-seeds its speed anchor there, as a server-side position set does (K94 P7), so
/// the client's next moves are measured from the target. A player without a zone TCP connection
/// (test support) gets nothing: no message, no position set ([`DevSendOutcome::NoConnection`]).
#[derive(Debug)]
pub struct DevSendPosition {
    /// The character whose client gets it.
    pub character: CharacterId,
    /// The candidate.
    pub candidate: CorrectionCandidate,
    /// The 0x05 selector byte or the 0x02/0x01 actor kind.
    pub selector: u8,
    /// Where the candidate points.
    pub target: Vec3,
    /// What became of it.
    pub reply: oneshot::Sender<DevSendOutcome>,
}

/// The answer to a [`DevSendPosition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevSendOutcome {
    /// The message is queued on the player's connection (sent in this tick's replicate phase).
    Sent {
        /// The player's actor id (the message's `actor_id`).
        actor_id: u64,
    },
    /// The player has no zone TCP connection: nothing was sent and the server position is
    /// unchanged.
    NoConnection,
    /// The character is not in this instance.
    NotHere,
}

/// The position of an input among the inputs of the current tick. Only the instance creates it
/// ([`Effect::Admit`](crate::effect::Effect::Admit)), so a system cannot name an input it does not
/// own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputIndex(usize);

impl InputIndex {
    pub(super) const fn new(index: usize) -> Self {
        Self(index)
    }

    pub(super) const fn get(self) -> usize {
        self.0
    }
}

/// A zone TCP login, delivered to the instance its credential was bound to.
#[derive(Debug)]
pub struct PlayerJoin {
    /// What World admitted: account, character, row, GuidHash and the leave-report guard.
    pub admission: TcpAdmission,
    /// The `SessionKey` of the zone login (the 0x31 `SessionKey` the player carries). A credential:
    /// never logged (R-SEC-1).
    pub session_key: SessionKey,
    /// The connection's outbound queue; the tick writes it with `try_send` only (R-ARCH-1). The
    /// endpoint's reader task keeps delivering the connection's messages as
    /// [`InstanceInput::Tcp`] and reports its end as [`InstanceInput::PlayerLeave`].
    pub tcp_out: TcpSender,
}

/// A UDP connection that finished its NMT login at the endpoint (NMT_Hello, NMT_Challenge,
/// NMT_Login with the GuidHash), moved to the instance World resolved it to.
#[derive(Debug)]
pub struct UdpAttach {
    /// The character the GuidHash was issued for.
    pub character: CharacterId,
    /// The TCP admission the GuidHash was issued with.
    pub admission: AdmissionId,
    /// The endpoint's id of this connection: outbound datagrams name it, and every later
    /// [`InstanceInput::Udp`] of the connection carries it. The endpoint keeps the address, so
    /// a client whose address changes (K107 restart) keeps its link.
    pub link: UdpLinkId,
    /// The client's address at the attach, for logs.
    pub addr: SocketAddr,
    /// The connection the NMT login ran on: packet notify, channels, reliability. The instance
    /// drives it from now on (Task 33, `zone::udp_join`).
    pub conn: Box<UeConnection>,
    /// The endpoint's outbound datagram queue (bounded; wrap it in
    /// [`Outbound`](super::Outbound) to write it from the tick).
    pub out: mpsc::Sender<OutboundDatagram>,
}

/// Why a player leaves an instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeaveReason {
    /// The player logged out.
    Logout,
    /// The connection was lost.
    Disconnected,
    /// A newer login of the same account replaced this session (spec 8, single active session).
    Replaced,
    /// The instance shuts down.
    InstanceShutdown,
    /// A GM or the admin API disconnected the player (Phase 2 Task 29).
    Kicked,
    /// The player moves to another zone (Phase 2 Task 27): its final save writes the destination.
    Transfer,
}

impl LeaveReason {
    /// The log value of the reason.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logout => "logout",
            Self::Disconnected => "disconnected",
            Self::Replaced => "replaced",
            Self::InstanceShutdown => "instance_shutdown",
            Self::Kicked => "kicked",
            Self::Transfer => "transfer",
        }
    }
}

impl InstanceInput {
    /// The character the input concerns, if it concerns one.
    pub(super) fn character(&self) -> Option<CharacterId> {
        match self {
            Self::PlayerJoin(join) => Some(join.admission.character),
            Self::UdpAttach(attach) => Some(attach.character),
            Self::UdpDetached { character, .. }
            | Self::PlayerLeave { character, .. }
            | Self::ClanNationChanged { character, .. }
            | Self::Tcp { character, .. }
            | Self::Udp { character, .. }
            | Self::Violation { character, .. }
            | Self::RewardParked { character }
            | Self::ItemTxnDone { character, .. }
            | Self::Punished { character, .. } => Some(*character),
            Self::DevSendPosition(dev) => Some(dev.character),
            Self::ObserversOf(ask) => Some(ask.character),
            Self::ShopPurchase(order) => Some(order.character),
            Self::ItemRecoveryClaim(order) => Some(order.character),
            Self::Social(delivery) => Some(delivery.to.character),
            Self::Transfer(answer) => Some(answer.character),
            Self::Room(order) => Some(order.character),
            // A question about a player that joins in this tick waits behind the join.
            Self::Dungeon(input) => input.character(),
            Self::Spin(input) => Some(input.character()),
            Self::Titles(update) => Some(update.character),
            Self::Shutdown
            | Self::ChannelList(_)
            | Self::Gm(_)
            | Self::Party(_)
            | Self::Event(_)
            | Self::Bonuses(_)
            | Self::DropLimitCounts { .. }
            | Self::SharedFault { .. }
            | Self::TestShop { .. }
            | Self::BanNotice(_)
            | Self::LatencyProbe(_)
            | Self::TradeDone { .. } => None,
        }
    }
}

impl Instance {
    /// Input phase: moves the queued messages into this tick's input list without waiting.
    ///
    /// At most the queue capacity is taken per tick, so producers refilling the queue during the
    /// drain cannot stretch one tick without bound; the rest waits for the next tick.
    ///
    /// A join enters the instance in the apply phase, after compute has read this tick's
    /// messages. So the drain stops at the first input of a character whose join it took in this
    /// tick: that input opens the next tick (it is kept, not re-queued, so the queue order holds)
    /// and then finds the player in. A join alone does not stop the drain, but every input behind a
    /// carried one waits for the next tick too: at most one tick (about 33 ms), accepted (a
    /// reconnect storm whose follow-ups land in their join's tick admits about one join per tick,
    /// Task 32 review M1).
    ///
    /// The drain also stops at a `Shutdown`: the task ends after this tick, so nothing behind it
    /// is taken.
    pub(super) fn input_phase(&mut self) {
        self.mark(TickPart::Input);
        self.joining.clear();
        if let Some(input) = self.carried.take() {
            self.take_input(input);
        }
        let limit = self.inbound.max_capacity();
        while self.inputs.len() < limit {
            match self.inbound.try_recv() {
                Ok(input) => {
                    if input.character().is_some_and(|c| self.joining.contains(&c)) {
                        self.carried = Some(input);
                        break;
                    }
                    self.take_input(input);
                    if self.stopping {
                        // Nothing behind a shutdown is taken: the task ends after this tick, and a
                        // join left in the queue is dropped with it (its guard reports NotLoaded).
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // Every sender is gone (World and the endpoints dropped their handles):
                    // nothing can reach this instance any more, so it stops like a shutdown.
                    if !self.stopping {
                        tracing::info!("inbound queue closed; stopping the instance");
                        self.stopping = true;
                        self.inputs.push(Some(InstanceInput::Shutdown));
                    }
                    break;
                }
            }
        }
        self.take_answers_first();
    }

    /// The answers of the persistence writer come first: a commit reported by now is applied before any
    /// request of this tick. They are read last, so that a join is never read without the answer it
    /// followed: World loads a character after its earlier commits, and the items those gave to another
    /// player must have left its old place in memory before they enter (the serial registry, Phase 4
    /// Task 9).
    fn take_answers_first(&mut self) {
        let requests = self.inputs.len();
        self.poll_txn_replies();
        self.inputs.rotate_left(requests);
    }

    fn take_input(&mut self, input: InstanceInput) {
        let input = match input {
            InstanceInput::Dungeon(input) => {
                self.keep_dungeon_input(*input);
                return;
            }
            InstanceInput::Spin(input) => {
                self.keep_spin_input(*input);
                return;
            }
            input => input,
        };
        match &input {
            // Lifecycle, not game state: the task ends after this tick.
            InstanceInput::Shutdown => self.stopping = true,
            InstanceInput::PlayerJoin(join) => self.joining.push(join.admission.character),
            // A question to ask, not game state.
            InstanceInput::RewardParked { character } => {
                self.reward_parked(*character);
                return;
            }
            _ => {}
        }
        self.inputs.push(Some(input));
    }
}
