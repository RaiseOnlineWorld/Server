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

use super::service::{ClanAct, ClanRole, ClanService, ClanView, ClanYard};
use super::{DIRECTORY_TIMEOUT, SERVICE, buildings, windows, wire};
use crate::actor::{ActorDirectory, SessionKey};
use crate::auction::MarketSlot;
use crate::chat::limit::{ChatLimits, Limiter};
use crate::companions::room;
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
/// then nobody is in a clan.
#[derive(Clone, Default)]
pub(crate) struct ClanSlot(Arc<OnceLock<Arc<dyn ClanService>>>);

impl ClanSlot {
    /// The clan of `character` now.
    pub(super) async fn clan(&self, character: i64) -> Option<ClanView> {
        let clan = self.0.get()?.clan(character);
        tokio::time::timeout(DIRECTORY_TIMEOUT, clan).await.ok()?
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
            || windows::takes(event)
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
        if windows::takes(event) {
            windows::on_event(self, tap, socket, event, payload).await;
            return;
        }
        let act = match event {
            GetMembers::EVENT => {
                if sio::decode::<GetMembers>(tap, SERVICE, GetMembers::EVENT, payload).is_some() {
                    self.answer_members(tap, socket).await;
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

    /// The members of the own clan; an empty list without one, and for a socket nobody was verified for.
    async fn answer_members(&self, tap: &SioTap, socket: &SocketRef) {
        let clan = match self.holder.get() {
            Some(holder) => self.slot.clan(holder.character).await,
            None => None,
        };
        let rows = clan.as_ref().map(wire::members).unwrap_or_default();
        let reply = MembersReply::new(rows);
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
        let (Some(holder), Some(service)) = (self.holder.get(), self.slot.0.get()) else {
            SocialViolation::Unbound.record(SERVICE, &socket.id, "clan request");
            return false;
        };
        let lookup = self.directory.session_character(&holder.key);
        let now = tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await;
        let plays = matches!(now, Ok(Some(character)) if character.id == holder.character);
        if !plays {
            SocialViolation::BindingMismatch.record(
                SERVICE,
                &socket.id,
                "clan request of a session that plays this character no more",
            );
            return false;
        }
        service.act(holder.character, act).await
    }
}
