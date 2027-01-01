//! The inbound sub-object blocks of the UDP session: replicated fields, RPC calls and NPC lookups.

use std::time::Instant;

use super::events::is_social_event_rpc;
use super::helper::HELPER_CLASS;
use super::{
    ActorKey, Call, Received, Reply, Stage, UdpSession, decode_call, sub_object_class, violation,
};
use crate::daily::bingo::BingoRpc;
use crate::daily::sign_in::rpc_name as sign_in_rpc_name;
use crate::gm::decode_gm_call;
use crate::instance::{EventRpc, InboundRpc};
use crate::item::inbound::rpc_name as item_rpc_name;
use crate::progression::rpc_name as progression_rpc_name;
use crate::shop::rpc_name as shop_rpc_name;
use crate::upgrade::rpc_name as upgrade_rpc_name;
use crate::violation::{Severity, ViolationCounters, ViolationKind};
use crate::zone::OutboundDatagram;
use crate::zone::world_actors::ZoneNet;
use ro_net_ue::Bits;
use ro_net_ue::replication::ContentObject;
use ro_net_ue::rpc::rpc_info;
use ro_protocol::refusal::{Refusal, refused_rpc};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tables::{ClassInfo, RpcInfo};
use ro_protocol::ue::ObjectRef;
use ro_protocol::wire_dump::{Flow, Outcome, RpcObject};

/// The answer to a question without parameters on the social component (Phase 8 Task 24).
fn asked(class: &str, name: &str) -> Option<Reply> {
    if class != social::ServerPingParams::CLASS {
        return None;
    }
    match name {
        social::ServerPingParams::NAME => Some(Reply::Ping),
        social::ServerGetServerTimesParams::NAME => Some(Reply::ServerTimes),
        _ => None,
    }
}

impl UdpSession {
    /// The dispatch point of the RPCs asks the table of decided refusals first (Phase 8 Task 2,
    /// [`ro_protocol::refusal`]): whether the call ends here. Its parameters are not read. A refusal
    /// with an answer is counted too, but goes on to its handler, which writes the answer.
    fn is_refused(
        &self,
        object: RpcObject,
        info: &RpcInfo,
        params: &Bits,
        received: &mut Received,
    ) -> bool {
        let Some(refusal) = refused_rpc(info.class, info.name) else {
            return false;
        };
        received.refusals.push(refusal);
        if refusal.is_silent() {
            self.wire.rpc(
                Flow::In,
                info.class,
                info.name,
                info.index.map(u32::from),
                object,
                Outcome::Refused,
                params.as_bytes(),
                params.len(),
            );
        }
        refusal.is_silent()
    }

    /// Apply phase: counts the refused calls of a datagram and logs what is due
    /// ([`crate::refusal_log`]).
    pub(crate) fn record_refusals(
        &mut self,
        refusals: &[&'static Refusal],
        now: Instant,
        counters: &ViolationCounters,
    ) {
        for &refusal in refusals {
            self.refusals.record(refusal, self.character, now, counters);
        }
    }

    /// A client content block on a sub-object: the GM panel's calls on `SocialSystemComponent_C`
    /// go to `received.gm_calls` (Phase 2 Task 29; malformed parameters are a client violation), its
    /// clan calls to the clan (Phase 6: the notice, the name, the member list), every other call is not
    /// served. The wire log (Task 41) writes, with the class resolved
    /// ([`sub_object_class`]), one line per RPC field; otherwise one line with the whole block's
    /// bytes (K120: the RPC is unknown, so no catalog `secret` mark applies).
    ///
    /// The component is the controller's: a call that came over the channel of another `actor` is not
    /// served ([`Self::refuse_foreign_call`]).
    pub(super) fn on_sub_object(
        &mut self,
        actor: ActorKey,
        object: &ContentObject,
        payload: &Bits,
        now: Instant,
        received: &mut Received,
    ) {
        let class = match self
            .known_component(object)
            .map_or_else(|| sub_object_class(object), Ok)
        {
            Ok(class) => class,
            Err((name, checksum)) => {
                tracing::debug!(
                    character_id = self.character.0,
                    "client call on an unresolved sub-object ignored"
                );
                if self.wire.is_on() {
                    self.wire.unresolved_sub_object(
                        name,
                        checksum,
                        payload.as_bytes(),
                        payload.len(),
                    );
                }
                return;
            }
        };
        let mut r = payload.reader();
        while r.remaining() > 0 {
            let Some((field, params)) = self.next_field(&mut r, class, received) else {
                return;
            };
            let Some(info) = rpc_info(class.name, field.index) else {
                // K120: an index that names no RPC is still written, with its bytes.
                self.wire.rpc(
                    Flow::In,
                    class.name,
                    "",
                    Some(field.index),
                    RpcObject::SubObject,
                    Outcome::NotServed,
                    params.as_bytes(),
                    params.len(),
                );
                if self.admits_call(class.name, "", now, received) {
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "client field is no RPC",
                    ));
                }
                continue;
            };
            if !self.admits_call(class.name, info.name, now, received) {
                continue;
            }
            if self.is_refused(RpcObject::SubObject, info, &params, received) {
                continue;
            }
            if actor != ActorKey::Controller {
                self.refuse_foreign_call(
                    (class, info.name, field.index),
                    RpcObject::SubObject,
                    &params,
                    received,
                );
                continue;
            }
            if let Some(which) = item_rpc_name(class.name, info.name) {
                self.on_item_sub_call(which, class, info.name, field.index, &params, received);
                continue;
            }
            if let Some(which) = shop_rpc_name(class.name, info.name) {
                self.on_shop_sub_call(which, class, info.name, field.index, &params, received);
                continue;
            }
            if let Some(which) = upgrade_rpc_name(class.name, info.name) {
                self.on_upgrade_sub_call(which, class, info.name, field.index, &params, received);
                continue;
            }
            if let Some(which) = progression_rpc_name(class.name, info.name) {
                self.on_progression_sub_call(
                    which,
                    class,
                    info.name,
                    field.index,
                    &params,
                    received,
                );
                continue;
            }
            if let Some(which) = sign_in_rpc_name(class.name, info.name) {
                self.on_sign_in_sub_call(which, class, info.name, field.index, &params, received);
                continue;
            }
            if is_social_event_rpc(class.name, info.name) {
                self.on_event_sub_call(class, info.name, field.index, &params, received);
                continue;
            }
            if super::companions::is_companion_rpc(class.name, info.name) {
                self.on_companion_sub_call(class, info.name, field.index, &params, received);
                continue;
            }
            if self.on_stall_sub_call(class, info.name, field.index, &params, received) {
                continue;
            }
            if class.name == HELPER_CLASS.name {
                self.on_helper_sub_call(info.name, field.index, &params, received);
                continue;
            }
            // The clan calls of the social component (its notice, its name, the member list): the same requests
            // as the clan calls of the pawn.
            if self.on_clan_sub_call(class, info.name, field.index, &params, received) {
                continue;
            }
            if class.name == social::ServerExchangeItemRunParams::CLASS
                && info.name == social::ServerExchangeItemRunParams::NAME
            {
                let outcome = match super::loot::decode_loot_rpc(class.name, info.name, &params) {
                    Ok(Some(rpc)) if self.stage == Stage::Joined => {
                        received.rpcs.push(InboundRpc::Loot(rpc));
                        Outcome::Handled
                    }
                    Ok(_) => {
                        received.violations.push(violation(
                            self.character,
                            ViolationKind::UnexpectedMessage,
                            Severity::Low,
                            "chest call before the join",
                        ));
                        Outcome::Refused
                    }
                    Err(error) => {
                        tracing::debug!(rpc = info.name, %error, "chest call parameters refused");
                        received.violations.push(violation(
                            self.character,
                            ViolationKind::MalformedPacket,
                            Severity::Medium,
                            "chest call parameters",
                        ));
                        Outcome::Refused
                    }
                };
                self.wire.rpc(
                    Flow::In,
                    class.name,
                    info.name,
                    Some(field.index),
                    RpcObject::SubObject,
                    outcome,
                    params.as_bytes(),
                    params.len(),
                );
                continue;
            }
            if let Some(answer) = asked(class.name, info.name) {
                // The questions have no parameters. Repeats within a tick get one answer.
                let served = self.stage == Stage::Joined && params.is_empty();
                if served && !self.replies.contains(&answer) {
                    self.replies.push(answer);
                }
                self.wire.rpc(
                    Flow::In,
                    class.name,
                    info.name,
                    Some(field.index),
                    RpcObject::SubObject,
                    if served {
                        Outcome::Handled
                    } else {
                        Outcome::Refused
                    },
                    params.as_bytes(),
                    params.len(),
                );
                continue;
            }
            let outcome = match decode_gm_call(class.name, info.name, &params) {
                Ok(Some(call)) => {
                    // An unserved GM panel call still goes to the authority gate (review M-3).
                    let served = call.is_served();
                    received.rpcs.push(InboundRpc::Gm(call));
                    if served {
                        Outcome::Handled
                    } else {
                        tracing::debug!(
                            character_id = self.character.0,
                            rpc = info.name,
                            "GM panel call not served"
                        );
                        Outcome::NotServed
                    }
                }
                Ok(None) => {
                    tracing::debug!(
                        character_id = self.character.0,
                        rpc = info.name,
                        "client call on a sub-object not served"
                    );
                    Outcome::NotServed
                }
                Err(error) => {
                    tracing::debug!(rpc = info.name, %error, "GM call parameters refused");
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "GM call parameters",
                    ));
                    // Still a GM call: the authority gate records a non-GM's (review m-2).
                    received
                        .rpcs
                        .push(InboundRpc::Gm(crate::gm::GmCall::Unserved(info.name)));
                    Outcome::Refused
                }
            };
            self.wire.rpc(
                Flow::In,
                class.name,
                info.name,
                Some(field.index),
                RpcObject::SubObject,
                outcome,
                params.as_bytes(),
                params.len(),
            );
        }
    }

    /// The fields of a content block on the actor itself: the client's RPC calls.
    pub(super) fn on_fields(
        &mut self,
        (actor, class): (ActorKey, &'static ClassInfo),
        payload: &Bits,
        zone: &ZoneNet,
        now: Instant,
        received: &mut Received,
    ) {
        let mut r = payload.reader();
        while r.remaining() > 0 {
            let Some((field, params)) = self.next_field(&mut r, class, received) else {
                return;
            };
            let Some(info) = rpc_info(class.name, field.index) else {
                // K120: an index that names no RPC is still written, with its bytes.
                self.wire.rpc(
                    Flow::In,
                    class.name,
                    "",
                    Some(field.index),
                    RpcObject::Actor,
                    Outcome::Refused,
                    params.as_bytes(),
                    params.len(),
                );
                if self.admits_call(class.name, "", now, received) {
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "client field is no RPC",
                    ));
                }
                continue;
            };
            if !self.admits_call(class.name, info.name, now, received) {
                continue;
            }
            if self.is_refused(RpcObject::Actor, info, &params, received) {
                continue;
            }
            // The requests no shipped client sends are refused as such wherever they come (K207, K218).
            if !actor.is_own() && refused_rpc(class.name, info.name).is_none() {
                self.refuse_foreign_call(
                    (class, info.name, field.index),
                    RpcObject::Actor,
                    &params,
                    received,
                );
                continue;
            }
            let decoded = decode_call(class.name, info.name, &params);
            let outcome = match &decoded {
                Err(_) => Outcome::Refused,
                Ok(Some(_)) => Outcome::Handled,
                Ok(None) => Outcome::NotServed,
            };
            self.wire.rpc(
                Flow::In,
                class.name,
                info.name,
                Some(field.index),
                RpcObject::Actor,
                outcome,
                params.as_bytes(),
                params.len(),
            );
            match decoded {
                Ok(Some(call)) => self.on_call(call, zone, received),
                Ok(None) => tracing::debug!(
                    character_id = self.character.0,
                    rpc = info.name,
                    "client call not served"
                ),
                Err(error) => {
                    tracing::debug!(rpc = info.name, %error, "client call parameters refused");
                    received.violations.push(violation(
                        self.character,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "client call parameters",
                    ));
                    // A malformed GM call still meets the authority gate (review m-2).
                    if crate::gm::is_gm_rpc(class.name, info.name) {
                        received
                            .rpcs
                            .push(InboundRpc::Gm(crate::gm::GmCall::Unserved(info.name)));
                    }
                }
            }
        }
    }

    fn on_call(&mut self, call: Call, zone: &ZoneNet, received: &mut Received) {
        if self.stage != Stage::Joined {
            received.violations.push(violation(
                self.character,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "client call before the join",
            ));
            return;
        }
        match call {
            Call::CheckPossession => {
                // APlayerController::ServerCheckClientPossession and its reliable twin (which calls
                // it): retry at once while the client has not acknowledged the pawn; the client
                // paces its own checks. Several checks of one tick get one answer.
                if !self.possession_acknowledged && !self.replies.contains(&Reply::RetryRestart) {
                    self.replies.push(Reply::RetryRestart);
                }
            }
            Call::VerifyViewTarget => self.replies.push(Reply::ViewTarget),
            Call::AuthorizeEnterGame if self.enter_game_authorized => {
                // The entry is authorised once per session: a repeat gets no second answer.
                received.violations.push(violation(
                    self.character,
                    ViolationKind::UnexpectedMessage,
                    Severity::Low,
                    "AuthorizeEnterGame repeated",
                ));
            }
            Call::AuthorizeEnterGame => {
                // Client_UpdateServerTime leaves in a datagram of its own (prototype iter-61).
                self.replies.extend([
                    Reply::ZoneEntryMessage,
                    Reply::LoadPlayer,
                    Reply::ZoneName,
                    Reply::Flush,
                    Reply::ServerTime,
                    Reply::Flush,
                ]);
                self.enter_game_authorized = true;
                received.enter_game_authorized = true;
            }
            Call::AcknowledgePossession(p) => {
                // APlayerController::ServerAcknowledgePossession_Implementation takes any pawn as
                // AcknowledgedPawn; the next possession check compares it with the pawn.
                let pawn = self.actors.as_ref().map(|a| a.ids.pawn);
                self.possession_acknowledged = pawn.is_some_and(|g| g.0 == p.net_guid);
            }
            Call::Hardware(claim) => received.rpcs.push(InboundRpc::Hardware(claim)),
            Call::ShortTimeout if !self.short_timeout => {
                // APlayerController::ServerShortTimeout: the connection now times out after
                // ConnectionTimeout instead of InitialConnectTimeout. The endpoint owns the idle
                // sweep. The request counts as asked only once the queue took it (G-Q-55): a
                // dropped one leaves the link on the longer timeout until the client asks again.
                match self
                    .out
                    .try_push(OutboundDatagram::ShortTimeout { link: self.link })
                {
                    crate::instance::Delivery::Sent => self.short_timeout = true,
                    delivery @ (crate::instance::Delivery::Full
                    | crate::instance::Delivery::Closed) => {
                        tracing::debug!(
                            link = self.link.0,
                            ?delivery,
                            "short timeout request not queued"
                        );
                    }
                }
            }
            Call::ShortTimeout => {}
            // Nothing to do: the official server answers nothing (recordings of 2026-12-25 and 2026-12-26).
            Call::SpectatorLocation => {}
            // Every 15 s from the client of a GM; one false claim in a datagram is enough.
            Call::GmHeartbeat(client_is_gm) => {
                received.gm_claim = Some(client_is_gm || received.gm_claim == Some(true));
            }
            Call::ClientReport(report) => received.rpcs.push(InboundRpc::ClientReport(report)),
            Call::CaptchaAnswer(kind) => received.rpcs.push(InboundRpc::CaptchaAnswer(kind)),
            Call::Report(claim) => received.rpcs.push(InboundRpc::Report(claim)),
            // One click is enough for a datagram.
            Call::JailEscape => {
                let is_first = !received
                    .rpcs
                    .iter()
                    .any(|rpc| matches!(rpc, InboundRpc::JailEscape));
                if is_first {
                    received.rpcs.push(InboundRpc::JailEscape);
                }
            }
            Call::MintNft => {
                // One window waits for one answer, so repeats within a tick get one.
                if !self.replies.contains(&Reply::NftMintRefused) {
                    self.replies.push(Reply::NftMintRefused);
                    received.rpcs.push(InboundRpc::TransferAsked);
                }
            }
            Call::GetEventStatusMap => self.replies.push(Reply::EventStatusMap),
            // The client asks for the card three times in a row (dev server, 2026-12-24): one answer per tick.
            Call::Bingo(BingoRpc::Fetch)
                if received
                    .rpcs
                    .iter()
                    .any(|rpc| matches!(rpc, InboundRpc::Bingo(BingoRpc::Fetch))) => {}
            Call::Bingo(request) => received.rpcs.push(InboundRpc::Bingo(request)),
            // One answer per tick carries the same lists, and they can be 60 KB long.
            Call::GetServerQuest if self.replies.contains(&Reply::QuestState) => {}
            Call::GetServerQuest => {
                self.replies
                    .extend([Reply::QuestState, Reply::ExternalBonus]);
            }
            Call::GetNpc(request) => self.on_get_npc(&request, zone, received),
            Call::SaveShortcuts(save) => received.rpcs.push(InboundRpc::SaveShortcuts(save)),
            Call::Progression(request) => received.rpcs.push(InboundRpc::Progression(request)),
            Call::Item(request) => received.rpcs.push(InboundRpc::Item(request)),
            Call::Shop(request) => received.rpcs.push(InboundRpc::Shop(request)),
            Call::Upgrade(request) => received.rpcs.push(InboundRpc::Upgrade(request)),
            Call::Trade(request) => received.rpcs.push(InboundRpc::Trade(request)),
            Call::Duel(request) => received.rpcs.push(InboundRpc::Duel(request)),
            Call::Stall(request) => received.rpcs.push(InboundRpc::Stall(request)),
            Call::Revive(request) => received.rpcs.push(InboundRpc::Revive(request)),
            Call::Loot(request) => received.rpcs.push(InboundRpc::Loot(request)),
            Call::SwitchPremium(index) => received.rpcs.push(InboundRpc::SwitchPremium(index)),
            Call::Helper(request) => received.rpcs.push(InboundRpc::Helper(request)),
            Call::Options(request) => received.rpcs.push(InboundRpc::Options(request)),
            Call::LevelVisibility(entries) => self.on_level_visibility(&entries, zone, received),
            Call::Gm(call) => received.rpcs.push(InboundRpc::Gm(call)),
            Call::Appearance(request) => received.rpcs.push(InboundRpc::Appearance(request)),
            Call::Companion(request) => received.rpcs.push(InboundRpc::Companion(request)),
            Call::Quest(request) => received.rpcs.push(InboundRpc::Quest(request)),
            Call::Event(request) => {
                // U5 (RE b7c09dcca): the client asks for the zone's events when it enters; the status map answers it,
                // once per tick, and the instance shows the state of a room the player belongs to.
                if request == EventRpc::State && !self.replies.contains(&Reply::EventStatusMap) {
                    self.replies.push(Reply::EventStatusMap);
                }
                received.rpcs.push(InboundRpc::Event(request));
            }
            Call::Dungeon(request) => received.rpcs.push(InboundRpc::Dungeon(request)),
            Call::Clan(request) => received.rpcs.push(InboundRpc::Clan(request)),
            Call::Meter(request) => received.rpcs.push(InboundRpc::Meter(request)),
            Call::AutoParty => received.rpcs.push(InboundRpc::AutoParty),
        }
    }

    /// A clan call on a sub-object of the controller; `false` for any other call.
    fn on_clan_sub_call(
        &self,
        class: &ClassInfo,
        name: &'static str,
        index: u32,
        params: &Bits,
        received: &mut Received,
    ) -> bool {
        let outcome = match super::clan::decode_clan_rpc(class.name, name, params) {
            Ok(None) => return false,
            Ok(Some(request)) => {
                received.rpcs.push(InboundRpc::Clan(request));
                Outcome::Handled
            }
            Err(error) => {
                tracing::debug!(rpc = name, %error, "clan call parameters refused");
                received.violations.push(violation(
                    self.character,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "clan call parameters",
                ));
                Outcome::Refused
            }
        };
        self.wire.rpc(
            Flow::In,
            class.name,
            name,
            Some(index),
            RpcObject::SubObject,
            outcome,
            params.as_bytes(),
            params.len(),
        );
        true
    }

    /// `ServerGetNpcClinet`: answered only for an NPC of the level, from the server's own actor and
    /// seed ([`level_actors`](crate::zone::level_actors)).
    fn on_get_npc(&mut self, request: &ObjectRef, zone: &ZoneNet, received: &mut Received) {
        let Some(index) = zone.level_actors.npc_of_request(&zone.cache, request) else {
            received.violations.push(violation(
                self.character,
                ViolationKind::UnexpectedMessage,
                Severity::Medium,
                "ServerGetNpcClinet names no NPC of the level",
            ));
            return;
        };
        if self.replies.contains(&Reply::InitNpc(index)) {
            // A repeat in the same tick: one answer carries the same values. Repeats in later ticks
            // are answered again (a client may ask again after reloading the NPC); their volume is
            // bounded by the channel's reliable buffer, whose overflow closes the connection.
            tracing::debug!(
                character_id = self.character.0,
                "ServerGetNpcClinet repeated in one tick"
            );
        } else if zone.level_actors.init_npc(index).is_some() {
            self.replies.push(Reply::InitNpc(index));
        } else if self.unseeded_logged.insert(index) {
            tracing::warn!(
                character_id = self.character.0,
                actor = zone.level_actors.get(index).map_or("", |a| a.name.as_str()),
                "NPC without an init seed: InitNpcClinet not sent"
            );
        }
    }
}
