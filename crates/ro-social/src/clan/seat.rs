//! Whose clan socket it is and what it may ask (Phase 6 Task 11).
//!
//! **Identity.** The socket belongs to the character its session had selected when it connected. Before each
//! change of a clan the session is asked again ([`ActorDirectory`]): a socket that outlived its login, or
//! whose session plays another character by now, changes nothing. An id in an event names somebody else;
//! it never says who asks.
//!
//! **What is answered.** Only what a recorded official socket shows with keys of a known meaning. A request
//! whose answer nobody has seen is carried out all the same; its result reaches the player over the zone
//! connection, a refusal as a line of the chat window.

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use ro_protocol::socketio::{
    AllianceRequest, ClanDescribed, ClanInvitation, CreateClan, GetMembers, JoinClan, JoinedClan,
    KickedFromClan, LeftClan, MembersReply, QuitClan, RoleChanged, UpdateMember, UpdateMemberReply,
};
use serde_json::Value;
use socketioxide::SocketIo;
use socketioxide::extract::SocketRef;

use super::boss::{self, BossDesk, BossRoom};
use super::castle_tax::{self, CastleTaxDesk};
use super::games::{self, GameDesk};
use super::king::{self, KingDesk};
use super::lucky::{self, LuckyReply};
use super::service::{ClanAct, ClanRole, ClanService, ClanView, ClanYard};
use super::sevenfold::{self, SevenfoldDesk};
use super::{DIRECTORY_TIMEOUT, SERVICE, bank_log, buildings, nation, rename, windows, wire};
use crate::actor::{ActorDirectory, SessionKey};
use crate::auction::MarketSlot;
use crate::chat::limit::{ChatLimits, Limiter};
use crate::companions::{VERIFIED_ROOM, room};
use crate::listener::PeerAddr;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

/// The clan requests of a socket (ours, `guessed`): 2 a second on average, bursts of 12, as a window sends
/// several at once when it opens. Only the rate fields are used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 12,
    max_text_chars: 0,
};

/// The clan service, once the server has one: the clans' owner may start after the sockets are bound. Until
/// then nobody is in a clan. Beside it, who runs the lucky draw and the spin board, and who knows the kings.
#[derive(Clone, Default)]
pub(crate) struct ClanSlot(
    Arc<OnceLock<Arc<dyn ClanService>>>,
    Arc<OnceLock<Arc<dyn GameDesk>>>,
    Arc<OnceLock<Arc<dyn KingDesk>>>,
    Arc<OnceLock<Arc<dyn BossDesk>>>,
    Arc<OnceLock<Arc<dyn SevenfoldDesk>>>,
    Arc<OnceLock<Arc<dyn CastleTaxDesk>>>,
);

impl ClanSlot {
    /// The clan of `character` now.
    pub(super) async fn clan(&self, character: i64) -> Option<ClanView> {
        let clan = self.0.get()?.clan(character);
        tokio::time::timeout(DIRECTORY_TIMEOUT, clan).await.ok()?
    }

    /// Whether `character` is a king now.
    pub(super) async fn is_king(&self, character: i64) -> bool {
        let Some(desk) = self.2.get() else {
            return false;
        };
        let is_king = tokio::time::timeout(DIRECTORY_TIMEOUT, desk.is_king(character)).await;
        is_king.unwrap_or(false)
    }

    /// The buildings and the Warehouse of the clan of `character` now.
    async fn yard(&self, character: i64) -> Option<ClanYard> {
        let yard = self.0.get()?.yard(character);
        tokio::time::timeout(DIRECTORY_TIMEOUT, yard).await.ok()?
    }
}

/// The clan sockets as the clans' owner reaches them, and the place where the server puts its service.
#[derive(Clone)]
pub struct ClanSockets {
    io: SocketIo,
    slot: ClanSlot,
}

impl std::fmt::Debug for ClanSockets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClanSockets").finish_non_exhaustive()
    }
}

impl ClanSockets {
    pub(crate) fn new(io: SocketIo, slot: ClanSlot) -> Self {
        Self { io, slot }
    }

    /// Lets `service` answer from now on. Only the first one counts.
    pub fn open(&self, service: Arc<dyn ClanService>) {
        if self.slot.0.set(service).is_err() {
            tracing::error!(service = SERVICE, "a second clan service is ignored");
        }
    }

    /// Lets `desk` answer the lucky draw and the spin board from now on. Only the first one counts.
    pub fn open_games(&self, desk: Arc<dyn GameDesk>) {
        if self.slot.1.set(desk).is_err() {
            tracing::error!(service = SERVICE, "a second game desk is ignored");
        }
    }

    /// Lets `desk` answer the kingdom window from now on. Only the first one counts.
    pub fn open_kings(&self, desk: Arc<dyn KingDesk>) {
        if self.slot.2.set(desk).is_err() {
            tracing::error!(service = SERVICE, "a second desk for the kings is ignored");
        }
    }

    /// Lets `desk` run the clan boss from now on. Only the first one counts.
    pub fn open_bosses(&self, desk: Arc<dyn BossDesk>) {
        if self.slot.3.set(desk).is_err() {
            tracing::error!(
                service = SERVICE,
                "a second desk for the clan bosses is ignored"
            );
        }
    }

    /// Lets `desk` take players into the Sevenfold zone from now on. Only the first one counts.
    pub fn open_sevenfold(&self, desk: Arc<dyn SevenfoldDesk>) {
        if self.slot.4.set(desk).is_err() {
            tracing::error!(service = SERVICE, "a second Sevenfold desk is ignored");
        }
    }

    /// Lets `desk` answer the castle tax window from now on (P11-104). Only the first one counts.
    pub fn open_castle_tax(&self, desk: Arc<dyn CastleTaxDesk>) {
        if self.slot.5.set(desk).is_err() {
            tracing::error!(service = SERVICE, "a second castle tax desk is ignored");
        }
    }

    /// Shows `to` the boss room of its clan. Never waits.
    pub fn boss_room(&self, to: i64, room: BossRoom) {
        self.push(to, boss::MESSAGE, &room.message());
    }

    /// Tells every verified client of the lucky draw, as the official server does with each ticket. Never waits.
    ///
    /// The news names buyers (`name`, `character_id`), so only a socket whose `handshake_login` verified its
    /// session hears it (P9-500): a connection that proved nothing gets no player data.
    pub fn lucky_news(&self, news: &LuckyReply) {
        for socket in self.io.within(VERIFIED_ROOM).sockets() {
            if socket.connected() {
                sio::emit(
                    &SioTap::default(),
                    &socket,
                    SERVICE,
                    lucky::REPLY_EVENT,
                    news,
                );
            }
        }
    }

    /// Tells `to` that it was removed from `clan`. Never waits.
    pub fn kicked(&self, to: i64, clan: &ClanView) {
        let text = format!("You are no longer in the clan {}.", clan.name);
        let message = KickedFromClan::new(text, wire::clan(clan));
        for socket in self.of(to) {
            let event = KickedFromClan::EVENT;
            sio::emit(&SioTap::default(), &socket, SERVICE, event, &message);
        }
    }

    /// Tells `to` its new rank. Never waits.
    pub fn rank_changed(&self, to: i64, role: ClanRole) {
        let text = match role {
            ClanRole::Leader => "You lead the clan now.",
            ClanRole::Assistant => "You are an assistant of the clan now.",
            ClanRole::Member => "You are a member of the clan now.",
        };
        let message = RoleChanged::new(text.to_owned());
        for socket in self.of(to) {
            let event = RoleChanged::EVENT;
            sio::emit(&SioTap::default(), &socket, SERVICE, event, &message);
        }
    }

    /// Tells `to` that `clan` is its clan from now on. Never waits.
    pub fn joined(&self, to: i64, clan: &ClanView) {
        let text = format!("You are in the clan {} now.", clan.name);
        let message = JoinedClan::new(text, wire::clan(clan));
        self.push(to, JoinedClan::EVENT, &message);
    }

    /// Tells `to` that it is in no clan any more; `clan` was its last. Never waits.
    pub fn left(&self, to: i64, clan: &ClanView) {
        let text = format!("You are no longer in the clan {}.", clan.name);
        let message = LeftClan::new(text, wire::clan(clan));
        self.push(to, LeftClan::EVENT, &message);
    }

    /// Tells `to` what its clan says about itself and asks for now. Never waits.
    pub fn described(&self, to: i64, clan: &ClanView) {
        let message = ClanDescribed::new(
            clan.application_type,
            clan.minimum_level,
            clan.minimum_points,
            clan.description.clone(),
        );
        self.push(to, ClanDescribed::EVENT, &message);
    }

    /// Asks `to` to join `clan` for the player `by`. Never waits.
    pub fn invited(&self, to: i64, by: i64, by_name: &str, clan: &str) {
        // The player who accepts is the one of the socket, so the text only says whose invitation it is.
        let message = ClanInvitation::new(clan.to_owned(), by_name.to_owned(), by.to_string());
        self.push(to, ClanInvitation::EVENT, &message);
    }

    /// Asks `to`, who leads the clan `child`, for an alliance with `parent`. Never waits.
    pub fn ally_asked(&self, to: i64, by: i64, clan: &str, parent: i64, child: i64) {
        let question = format!("The clan {clan} asks for an alliance.");
        let (sender, parent, child) = (by.to_string(), parent.to_string(), child.to_string());
        // As above: the server looks the question up by the clan that asked.
        let message = AllianceRequest::new(question, sender, parent.clone(), parent, child);
        self.push(to, AllianceRequest::EVENT, &message);
    }

    fn push<T: serde::Serialize + std::fmt::Debug + 'static>(
        &self,
        to: i64,
        event: &'static str,
        message: &T,
    ) {
        for socket in self.of(to) {
            sio::emit(&SioTap::default(), &socket, SERVICE, event, message);
        }
    }

    /// The connected sockets verified for `character`.
    fn of(&self, character: i64) -> Vec<SocketRef> {
        let mut sockets = self.io.within(room(character)).sockets();
        sockets.retain(|socket| socket.connected());
        sockets
    }
}

/// Who a socket is.
struct Holder {
    character: i64,
    key: SessionKey,
}

/// `self` of a `get-members` of the kingdom window, which chooses the candidate of the own clan from the list.
const FOR_KINGDOM: &str = "kingdom-system";

/// What a clan socket is for the clans.
pub(super) struct ClanSeat {
    holder: OnceLock<Holder>,
    pace: Mutex<Limiter>,
    slot: ClanSlot,
    /// Knows the items nobody may order.
    pub(super) market: MarketSlot,
    directory: Arc<dyn ActorDirectory>,
}

impl ClanSeat {
    /// The seat of a new socket, whose character is not known yet.
    pub(super) fn new(
        slot: ClanSlot,
        market: MarketSlot,
        directory: Arc<dyn ActorDirectory>,
    ) -> Self {
        Self {
            holder: OnceLock::new(),
            pace: Mutex::new(Limiter::new(&RATE, Instant::now())),
            slot,
            market,
            directory,
        }
    }

    /// The socket belongs to `character` with the session `key` from now on: before the client hears of
    /// it, as it asks at once.
    pub(super) fn verified(&self, character: i64, key: SessionKey) {
        // A socket connects once.
        let _ = self.holder.set(Holder { character, key });
    }

    /// Whether `event` is one of this module's.
    pub(super) fn takes(event: &str) -> bool {
        [
            GetMembers::EVENT,
            CreateClan::EVENT,
            JoinClan::EVENT,
            QuitClan::EVENT,
            UpdateMember::EVENT,
        ]
        .contains(&event)
            || buildings::takes(event)
            || rename::takes(event)
            || nation::takes(event)
            || bank_log::takes(event)
            || windows::takes(event)
            || games::takes(event)
            || event == king::REQUEST_EVENT
            || event == boss::EVENT
            || event == boss::CONTROL_EVENT
            || event == sevenfold::EVENT
            || event == castle_tax::EVENT
    }

    /// Carries out the event, and answers it where the answer is known.
    pub(super) async fn on_event(
        &self,
        tap: &SioTap,
        socket: &SocketRef,
        event: &str,
        payload: Value,
    ) {
        let is_in_time = self
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, Instant::now());
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "clan requests");
            return;
        }
        if buildings::takes(event) {
            buildings::on_event(self, tap, socket, event, payload).await;
            return;
        }
        if boss::takes(event, &payload) {
            boss::on_event(self, tap, socket, event, payload).await;
            return;
        }
        if rename::takes(event) {
            rename::on_event(self, tap, socket, event, payload).await;
            return;
        }
        if nation::takes(event) {
            nation::on_event(self, tap, socket, payload).await;
            return;
        }
        if bank_log::takes(event) {
            bank_log::on_event(self, tap, socket, payload).await;
            return;
        }
        if windows::takes(event) {
            windows::on_event(self, tap, socket, event, payload).await;
            return;
        }
        if games::takes(event) {
            games::on_event(self, tap, socket, event, payload).await;
            return;
        }
        if event == king::REQUEST_EVENT {
            king::on_event(self, tap, socket, payload).await;
            return;
        }
        if event == sevenfold::EVENT {
            sevenfold::on_event(self, tap, socket, payload).await;
            return;
        }
        if event == castle_tax::EVENT {
            castle_tax::on_event(self, tap, socket, payload).await;
            return;
        }
        let act = match event {
            GetMembers::EVENT => {
                let is_for_kingdom =
                    payload.get("self").and_then(Value::as_str) == Some(FOR_KINGDOM);
                if sio::decode::<GetMembers>(tap, SERVICE, GetMembers::EVENT, payload).is_some() {
                    let marker = if is_for_kingdom { FOR_KINGDOM } else { "" };
                    self.answer_members(tap, socket, marker).await;
                }
                return;
            }
            UpdateMember::EVENT => {
                let params = payload.clone();
                let request =
                    sio::decode::<UpdateMember>(tap, SERVICE, UpdateMember::EVENT, payload);
                let act = request.as_ref().and_then(wire::new_role);
                if self.act(socket, act).await {
                    let reply = UpdateMemberReply::new("Done.".to_owned(), params);
                    sio::emit(tap, socket, SERVICE, UpdateMemberReply::EVENT, &reply);
                }
                return;
            }
            CreateClan::EVENT => {
                sio::decode::<CreateClan>(tap, SERVICE, CreateClan::EVENT, payload)
                    .and_then(wire::form)
            }
            JoinClan::EVENT => sio::decode::<JoinClan>(tap, SERVICE, JoinClan::EVENT, payload)
                .as_ref()
                .and_then(wire::join),
            QuitClan::EVENT => sio::decode::<QuitClan>(tap, SERVICE, QuitClan::EVENT, payload)
                .as_ref()
                .and_then(wire::quit),
            _ => return,
        };
        self.act(socket, act).await;
    }

    /// The members of the own clan; an empty list without one, and for a socket nobody was verified for. `marker`
    /// goes back as `self`.
    async fn answer_members(&self, tap: &SioTap, socket: &SocketRef, marker: &str) {
        let clan = match self.holder.get() {
            Some(holder) => self.slot.clan(holder.character).await,
            None => None,
        };
        let rows = clan.as_ref().map(wire::members).unwrap_or_default();
        let mut reply = MembersReply::new(rows);
        marker.clone_into(&mut reply.self_marker);
        sio::emit(tap, socket, SERVICE, MembersReply::EVENT, &reply);
    }

    /// The character of the socket and the service, when both are there.
    pub(super) fn holder(&self) -> Option<(i64, Arc<dyn ClanService>)> {
        Some((self.holder.get()?.character, Arc::clone(self.slot.0.get()?)))
    }

    /// The buildings of the own clan; an empty yard without one, and for a socket nobody was verified for.
    pub(super) async fn yard(&self) -> ClanYard {
        let yard = match self.holder.get() {
            Some(holder) => self.slot.yard(holder.character).await,
            None => None,
        };
        yard.unwrap_or_default()
    }

    /// Carries out `act` for the character of the socket; whether it was done.
    pub(super) async fn act(&self, socket: &SocketRef, act: Option<ClanAct>) -> bool {
        let Some(act) = act else {
            SocialViolation::Malformed.record(SERVICE, &socket.id, "clan request");
            return false;
        };
        let Some(service) = self.slot.0.get() else {
            return false;
        };
        match self.playing(socket).await {
            Some(character) => service.act(character, act).await,
            None => false,
        }
    }

    /// The character of the socket, for what only shows something.
    pub(super) fn character(&self) -> Option<i64> {
        self.holder.get().map(|holder| holder.character)
    }

    /// Who runs the clan boss.
    pub(super) fn bosses(&self) -> Option<Arc<dyn BossDesk>> {
        self.slot.3.get().cloned()
    }

    /// Who takes players into the Sevenfold zone.
    pub(super) fn sevenfold(&self) -> Option<Arc<dyn SevenfoldDesk>> {
        self.slot.4.get().cloned()
    }

    /// Who knows the castle's tax (P11-104).
    pub(super) fn castle_tax(&self) -> Option<Arc<dyn CastleTaxDesk>> {
        self.slot.5.get().cloned()
    }

    /// Who knows the kings.
    pub(super) fn kings(&self) -> Option<Arc<dyn KingDesk>> {
        self.slot.2.get().cloned()
    }

    /// Who runs the lucky draw and the spin board.
    pub(super) fn games(&self) -> Option<Arc<dyn GameDesk>> {
        self.slot.1.get().cloned()
    }

    /// The character of the socket, when its session still plays it.
    pub(super) async fn playing(&self, socket: &SocketRef) -> Option<i64> {
        let Some(holder) = self.holder.get() else {
            SocialViolation::Unbound.record(SERVICE, &socket.id, "clan request");
            return None;
        };
        // The session alone, not the whole character (a database read in the server, P9-594), and with the
        // client's address: a GM's session answers only at the address of the GM's login (K309 (6)).
        let peer = socket.req_parts().extensions.get::<PeerAddr>().copied();
        let peer = peer.map(|PeerAddr(peer)| peer.ip());
        let lookup = self.directory.session_plays(&holder.key, peer);
        let now = tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await;
        let plays = matches!(now, Ok(Some(character)) if character == holder.character);
        if !plays {
            SocialViolation::BindingMismatch.record(
                SERVICE,
                &socket.id,
                "clan request of a session that plays this character no more",
            );
            return None;
        }
        Some(holder.character)
    }
}
