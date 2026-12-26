//! The inbound seam (plan Phase 3 Task 15, pre-flight m16): every client request the instance
//! serves is one variant of [`InboundTcp`] or [`InboundRpc`], decoded once where it arrives
//! (`zone::tcp_session::inbound`, `zone::udp_join`) and dispatched here to the handler of the
//! system that owns it. A task that adds a request adds a variant and a handler; it does not add a
//! field to the UDP session's result or an arm to a match in the transport code.
//!
//! - A zone TCP request is dispatched in the compute phase ([`dispatch_tcp`]): its handler reads
//!   the instance and proposes effects (R-ARCH-2).
//! - A UDP RPC arrives while the apply phase feeds a datagram to the player's connection
//!   ([`Instance::dispatch_rpcs`]): its handler changes state only through
//!   [`Instance::apply_effect`], like every other change (G-Q-67: the skill-bar save goes through
//!   [`Effect::SetShortcuts`]).
//!
//! The Phase 1 and 2 requests moved here unchanged.

use super::{Instance, InstancePlayer};
use crate::death::revive::ReviveRpc;
use crate::effect::Effect;
use crate::equipment;
use crate::gm::GmCall;
use crate::item::ItemRpc;
use crate::item::inbound as item_inbound;
use crate::player::shortcuts::decode_shortcuts;
use crate::posture::Posture;
use crate::progression::ProgressionRpc;
use crate::shop::ShopRpc;
use crate::teleport::{gate, town};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};
use crate::zone::tcp_session;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{
    ActorListRequest, ActorSelfCompactRequest, ActorSelfFullRequest, ActorSelfSetupComplete,
    BasicAttackRequest, BuffCancelRequest, ChannelChangeRequest, ClientCleanStatusReport,
    GateTeleportRequest, PositionSmoothsyncState, RuneSocketRequest, SendEquipItem,
    SendRemoveSkillLock, SendUnequipItem, ServerMoveInventoryStack, SkillCast,
    StatPairWeightReport,
};
use std::time::Instant;

/// A zone TCP request of a player's client that the instance serves.
#[derive(Debug, Clone, Copy)]
pub enum InboundTcp<'m> {
    /// c2s 0x03/0x01 compact: the player's own identity.
    SelfCompact(&'m ActorSelfCompactRequest),
    /// c2s 0x03/0x01 full: the player's own state.
    SelfFull(&'m ActorSelfFullRequest),
    /// c2s 0x03/0x0a: the client finished its pawn setup.
    SetupComplete(&'m ActorSelfSetupComplete),
    /// c2s 0x03/0x05: the actors the client asks for.
    ActorList(&'m ActorListRequest),
    /// c2s 0x02: a SmoothSync movement state.
    Movement(&'m PositionSmoothsyncState),
    /// c2s 0x80: a ping of one of its four kinds, answered with its echo.
    Ping {
        /// The ping's sub-opcode, echoed.
        sub_op: u8,
        /// The client's clock value, echoed.
        qpc_ticks: u64,
        /// The widget flag, echoed.
        widget_ping: bool,
    },
    /// c2s 0x82: the client's clean-status report (kept and logged, K91 (12)).
    CleanStatusReport(&'m ClientCleanStatusReport),
    /// c2s 0x05/0x01: return to town.
    TownReturn,
    /// c2s 0x05/0x03: a gate teleport.
    GateTeleport(&'m GateTeleportRequest),
    /// The channel change request.
    ChannelChange(&'m ChannelChangeRequest),
    /// c2s 0x06: a basic attack request, one per swing (Phase 3 Task 24).
    BasicAttack(&'m BasicAttackRequest),
    /// c2s 0x18/0x00 and 0x18/0x01: the client selected a target or cleared it
    /// (`ChangeIdleType::TargetSlect`, `UnTargetSlect`; G-P3-11). Echoed, never read by combat
    /// (study S34).
    StateFlag(u8),
    /// c2s 0x18/0x02: the sit request (Phase 3 Task 29, [`crate::posture::request`]; R3-10).
    SitDown,
    /// c2s 0x18/0x03: the stand-up request (Phase 4 Task 23, [`crate::posture::stand_up_request`]).
    StandUp,
    /// c2s 0x19: a skill cast (Phase 3 Task 25, [`crate::magic::flow`]).
    SkillCast(&'m SkillCast),
    /// c2s 0x16: the client releases its skill lock (Task 25): told as s2c 0x16, closes nothing.
    RemoveSkillLock(&'m SendRemoveSkillLock),
    /// c2s 0x21/0x01 and 0x21/0x02: the release of an arrow skill (Task 25b,
    /// [`crate::magic::release`]).
    ArrowRelease(crate::magic::ArrowRelease),
    /// c2s 0x22: the player cancels one of its buffs (Phase 3 Task 28, [`crate::buff::cancel`]).
    BuffCancel(&'m BuffCancelRequest),
    /// c2s 0x30: an inventory move (Phase 3 Task 19).
    MoveStack(&'m ServerMoveInventoryStack),
    /// c2s 0x12: the weights the client holds (Phase 3 Task 19; compared, never trusted).
    WeightReport(&'m StatPairWeightReport),
    /// c2s 0x29/0x01: wear an item (Phase 3 Task 22).
    Equip(&'m SendEquipItem),
    /// c2s 0x29/0x00: take an item off (Phase 3 Task 22).
    Unequip(&'m SendUnequipItem),
    /// c2s 0x27/0x01, 0x03 to 0x05 and 0x07 to 0x09: a party request (Phase 5 Task 7,
    /// [`crate::party`]).
    Party(crate::party::PartyRequest),
    /// c2s 0x37 and 0x41: a registration for an event (Phase 7 Task 14, [`crate::event::registration`]).
    Registration(crate::event::registration::RegistrationRpc),
    /// c2s 0x27/0x16, 0x18 to 0x26: a clan request (Phase 6 Task 10,
    /// [`crate::social::clan::wire::ClanRequest::of_tcp`]).
    /// c2s 0x27/0x31: the party's target, the low 32 bits of the selected pawn's IRep (Phase 6 Task 7).
    PartyTarget(i32),
    Clan(&'m ro_protocol::TcpMessage),
    /// c2s 0x40: a rune stone is used on an item (Phase 5 Task 3, [`crate::item::rune`]).
    RuneSocket(&'m RuneSocketRequest),
}

/// A UDP RPC of a player's client that the instance serves, in arrival order.
#[derive(Debug)]
pub enum InboundRpc {
    /// RPC 304 `ServerSaveShortCut`: the skill bar the client saves.
    SaveShortcuts(pawn::ServerSaveShortCutParams),
    /// A `Server_Gm*` call of the GM panel.
    Gm(GmCall),
    /// `AntiCheatMessageToServer` (Phase 8 Task 20, [`crate::client_report`]).
    ClientReport(crate::client_report::ClientReport),
    /// `Server_SetMyMacAddressAndHardwareID` (Phase 8 Task 20, [`crate::hardware_id`]).
    Hardware(crate::hardware_id::HardwareClaim),
    /// `Server_ResponseCpt`: a captcha of this kind is solved, says the client (Phase 8 Task 20).
    CaptchaAnswer(ro_protocol::enums::ECaptchaType),
    /// `ServerReportingPlayer` (Phase 8 Task 20).
    Report(super::ReportClaim),
    /// `JailEscape`: the click on the gate of Exile Island (Phase 8 Task 19, [`crate::jail`]).
    JailEscape,
    /// `CreateNftCharter`: the Export Character Scroll's export window (P9-002). Its wallet and password belong to
    /// the official blockchain, which this server does not offer (K206), so nothing of them is used; the player is
    /// told where characters are transferred (K245 (1), K312).
    TransferAsked,
    /// An inventory request (Phase 3 Task 19, [`crate::item::inbound`]).
    Item(ItemRpc),
    /// A shop or test-shop request (Phase 3 Task 23, [`crate::shop`]).
    Shop(ShopRpc),
    /// An upgrade request (Phase 4 Task 11b, [`crate::upgrade`]).
    Upgrade(crate::upgrade::UpgradeRpc),
    /// A revive request of a dead player (Phase 3 Task 26, [`crate::death::revive`]).
    Revive(ReviveRpc),
    /// A progression request (Phase 3 Task 27, [`crate::progression`]).
    Progression(ProgressionRpc),
    /// A loot request (Phase 3 Task 30, [`crate::loot`]).
    Loot(super::LootRpc),
    /// `Server_SwitchPremiumType`: the position of the chosen premium in the list the client holds
    /// (Phase 4 Task 14, [`crate::premium`]).
    SwitchPremium(u8),
    /// A request of the client's player helper (Phase 4 Task 33, [`crate::helper`]).
    Helper(crate::helper::HelperRpc),
    /// A daily sign-in request (Phase 7 Task 27, [`crate::daily::sign_in`]).
    SignIn(crate::daily::sign_in::SignInRpc),
    /// A bingo request (Phase 7 Task 29, [`crate::daily::bingo`]).
    Bingo(crate::daily::bingo::BingoRpc),
    /// A trade request (Phase 4 Task 10, [`crate::trade`]).
    Trade(crate::trade::TradeRpc),
    /// A duel request (Phase 7 Task 19, [`crate::duel`]).
    Duel(crate::duel::DuelRpc),
    /// A stall request (Phase 6 Task 16a, [`crate::stall`]).
    Stall(crate::stall::StallRpc),
    /// A settings request (Phase 4 Task 35, [`crate::options`]).
    Options(crate::options::OptionRpc),
    /// An appearance request (Phase 4 Task 31, [`crate::appearance`]).
    Appearance(crate::appearance::AppearanceRpc),
    /// A request about the party board or the away mark (Phase 6 Tasks 8 and 14,
    /// [`crate::social::companions`]).
    Companion(crate::social::companions::CompanionRpc),
    /// A quest request (Phase 5 Task 9a, [`crate::quest`]).
    Quest(crate::quest::QuestRpc),
    /// A request about an event (Phase 7 Task 6, [`crate::event`]).
    Event(super::EventRpc),
    /// A dungeon request (Phase 7 Task 10, [`crate::event::dungeon`]).
    Dungeon(crate::event::dungeon::wire::DungeonRpc),
    /// A clan request (Phase 6 Task 10, [`crate::social::clan`]).
    Clan(crate::social::clan::wire::ClanRequest),
    /// A request of the damage meter window (Phase 6 Task 9, [`crate::party::meter`]).
    Meter(crate::party::meter::MeterRequest),
    /// `autoParty`: the group search (Phase 6 Task 7).
    AutoParty,
}

/// Dispatches one zone TCP request of the player `id` to its handler (compute phase, read-only).
pub(crate) fn dispatch_tcp(
    instance: &Instance,
    id: PlayerId,
    placed: &InstancePlayer,
    request: InboundTcp<'_>,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let player = &placed.player;
    let _handling = super::Handling::of(player.character);
    let unit = UnitRef::Player(id);
    if player.is_dead() && refused_while_dead(player, request, out) {
        return;
    }
    match request {
        InboundTcp::SelfCompact(request) => {
            tcp_session::self_compact(player, id, request, now, out);
        }
        InboundTcp::SelfFull(request) => tcp_session::self_full(player, id, request, now, out),
        InboundTcp::SetupComplete(event) => tcp_session::setup_complete(player, id, event, out),
        InboundTcp::ActorList(request) => {
            tcp_session::actor_list(instance, player, unit, request, out);
        }
        InboundTcp::Movement(state) => {
            tcp_session::smoothsync_state(instance, placed, unit, state, now, out);
        }
        InboundTcp::Ping {
            sub_op,
            qpc_ticks,
            widget_ping,
        } => tcp_session::pong(out, unit, sub_op, qpc_ticks, widget_ping),
        // Taken at the start of the apply phase (`policy/reports.rs`).
        InboundTcp::CleanStatusReport(_) => {}
        InboundTcp::TownReturn => town::request(instance, placed, unit, now, out),
        InboundTcp::GateTeleport(request) => {
            gate::request(instance, placed, unit, request, now, out);
        }
        InboundTcp::ChannelChange(request) => {
            instance.client_channel_change(id, player.character, request, now, out);
        }
        InboundTcp::BasicAttack(request) => {
            out.extend(
                crate::combat::on_request(&instance.view(), id, placed, request, now).effects,
            );
        }
        // It names no skill, so it opens no speed window (review I-6 a); no combat logic reads it.
        InboundTcp::StateFlag(flag) => {
            log_state_flag(player, flag);
            out.push(Effect::EchoStateFlag { player: id, flag });
        }
        InboundTcp::SitDown => {
            log_state_flag(player, crate::posture::SIT_FLAG);
            match crate::posture::request(player, id, Posture::Sitting) {
                Ok(effects) => out.extend(effects),
                Err(refusal) => {
                    out.push(Effect::Violation(tcp_violation(player, refusal.detail())));
                }
            }
        }
        InboundTcp::StandUp => {
            log_state_flag(player, crate::posture::STAND_FLAG);
            let effects = crate::posture::stand_up_request(player, id, out);
            out.extend(effects);
        }
        InboundTcp::SkillCast(cast) => {
            let effects = crate::magic::on_cast(&instance.view(), id, placed, cast, now);
            // A sitting player's accepted cast stands it up first (Task 29 fix round 1, guessed).
            let stand = crate::posture::stand_up_for_cast(player, id, out, &effects);
            out.extend(stand);
            out.extend(effects);
        }
        InboundTcp::RemoveSkillLock(request) => {
            out.extend(crate::magic::on_remove_skill_lock(id, placed, request));
        }
        InboundTcp::ArrowRelease(release) => {
            let effects = crate::magic::on_release(&instance.view(), id, placed, release, now);
            // An accepted release (its `CastLanding`) is a landing of the cast: a player that sat
            // down between the open and the release stands up first, as for a cast (Task 29's
            // `stand_up_for_cast`, guessed; Task 25b rebase).
            let stand = crate::posture::stand_up_for_cast(player, id, out, &effects);
            out.extend(stand);
            out.extend(effects);
        }
        InboundTcp::BuffCancel(request) => {
            out.extend(crate::buff::cancel::on_request(id, player, request));
        }
        InboundTcp::MoveStack(request) => {
            if let Some(limits) = instance.txn_limits(id) {
                out.extend(item_inbound::move_request(
                    player,
                    id,
                    request,
                    &instance.content().items,
                    &limits,
                ));
            }
        }
        InboundTcp::WeightReport(report) => item_inbound::weight_report(player, report),
        InboundTcp::Equip(request) => {
            if let Some(limits) = instance.txn_limits(id) {
                let permissive = instance.permissive_equip();
                let effects = equipment::equip_request(
                    player,
                    id,
                    request,
                    &instance.content().items,
                    &limits,
                    permissive,
                );
                // K102: every permissive accept is counted (the handle is the instance's).
                if permissive
                    && effects
                        .iter()
                        .any(|e| matches!(e, Effect::ItemTxnNoticed { .. }))
                {
                    instance.metrics.record_permissive_equip();
                }
                out.extend(effects);
            }
        }
        InboundTcp::Party(request) => {
            out.push(Effect::Party(crate::party::PartyEffect::Request {
                player: id,
                request,
            }));
        }
        InboundTcp::Registration(request) => {
            out.push(Effect::Event(super::EventEffect::Request {
                player: id,
                request: super::EventRpc::Registration(request),
            }));
        }
        InboundTcp::PartyTarget(target_id) => {
            out.push(Effect::Party(crate::party::PartyEffect::Target {
                player: id,
                target_id,
            }));
        }
        InboundTcp::Clan(message) => {
            let request = crate::social::clan::wire::ClanRequest::of_tcp(message);
            out.extend(request.map(|request| Effect::Clan {
                player: id,
                request: Box::new(request),
            }));
        }
        InboundTcp::RuneSocket(request) => {
            out.push(Effect::RuneRequest {
                player: id,
                request: request.into(),
            });
        }
        InboundTcp::Unequip(request) => {
            if let Some(limits) = instance.txn_limits(id) {
                out.extend(equipment::unequip_request(
                    player,
                    id,
                    request,
                    &instance.content().items,
                    &limits,
                ));
            }
        }
    }
}

/// The `debug` line of a c2s 0x18 with the motion the client last reported: its sit key is refused
/// on the client, without a packet, while its pawn's velocity is not exactly 0 (Phase 4 Task 23,
/// Q-SIT: `MMOOturmaKalma` tests `VSize(Velocity) > 0`, the vertical part included).
fn log_state_flag(player: &crate::player::Player, flag: u8) {
    let motion = &player.unit.motion;
    tracing::debug!(
        character_id = player.character.0,
        flag,
        stance = ?player.activity.posture,
        velocity = ?motion.velocity,
        movement_mode = ?motion.movement_mode,
        "actor state flag (0x18)"
    );
}

/// Whether a dead player's `request` is refused (Phase 3 Task 26): a dead player does not move,
/// cast (a skill or an item's magic), take a gate or change its channel. A movement state is dropped
/// without a violation (the client of a lying pawn may still report its position, not observed); the
/// others are one Low `UnexpectedMessage` (the dead dialog offers none of them). The town return
/// refuses itself ([`town::request`]); a basic attack is refused by its own gate (`AttackRefusal::Dead`).
fn refused_while_dead(
    player: &crate::player::Player,
    request: InboundTcp<'_>,
    out: &mut Vec<Effect>,
) -> bool {
    let detail = match request {
        InboundTcp::Movement(_) => {
            tracing::trace!(
                character_id = player.character.0,
                "movement state of a dead player dropped"
            );
            return true;
        }
        InboundTcp::SkillCast(_) => "skill cast of a dead player",
        InboundTcp::SitDown => "sit request of a dead player",
        InboundTcp::StandUp => "stand-up request of a dead player",
        InboundTcp::RemoveSkillLock(_) => "skill lock release of a dead player",
        InboundTcp::ArrowRelease(_) => "arrow release of a dead player",
        InboundTcp::GateTeleport(_) => "gate request of a dead player",
        InboundTcp::ChannelChange(_) => "channel change of a dead player",
        _ => return false,
    };
    tracing::debug!(
        character_id = player.character.0,
        detail,
        "request of a dead player dropped"
    );
    out.push(Effect::Violation(tcp_violation(player, detail)));
    true
}

/// The Low `UnexpectedMessage` of a refused request of `player`.
fn tcp_violation(
    player: &crate::player::Player,
    detail: &'static str,
) -> crate::violation::Violation {
    crate::violation::Violation {
        kind: crate::violation::ViolationKind::UnexpectedMessage,
        severity: crate::violation::Severity::Low,
        context: crate::violation::ViolationContext {
            character: Some(player.character),
            opcode: None,
            detail,
        },
    }
}

impl Instance {
    /// Dispatches the RPCs of one datagram of the player `id` to their handlers (apply phase).
    /// The skill-bar saves are handled as they come; the GM panel's calls of the datagram go to
    /// their handler together, after the saves, as before the seam.
    pub(super) fn dispatch_rpcs(&mut self, id: PlayerId, rpcs: Vec<InboundRpc>, now: Instant) {
        let Some(character) = self.players.get(id).map(|p| p.player.character) else {
            return;
        };
        let _handling = super::Handling::of(character);
        let mut gm_calls = Vec::new();
        for rpc in rpcs {
            match rpc {
                InboundRpc::SaveShortcuts(save) => self.on_shortcut_save(id, &save),
                InboundRpc::Progression(request) => self.on_progression_rpc(id, request),
                InboundRpc::Gm(call) => gm_calls.push(call),
                InboundRpc::ClientReport(report) => self.on_client_report(id, report, now),
                InboundRpc::Hardware(claim) => self.on_hardware_claim(id, &claim, now),
                InboundRpc::CaptchaAnswer(kind) => self.on_captcha_answer(id, kind, now),
                InboundRpc::Report(claim) => self.on_player_report(id, &claim, now),
                InboundRpc::JailEscape => self.on_jail_escape(id, now),
                InboundRpc::TransferAsked => {
                    self.service_line(id, crate::character_service::TRANSFER_LINE, false);
                }
                InboundRpc::Item(request) => self.on_item_rpc(id, request),
                InboundRpc::Shop(request) => self.on_shop_rpc(id, request),
                InboundRpc::Upgrade(request) => self.on_upgrade_rpc(id, &request),
                InboundRpc::Revive(request) => self.on_revive_rpc(id, request, now),
                InboundRpc::Loot(request) => self.on_loot_rpc(id, request),
                InboundRpc::Trade(request) => self.on_trade_rpc(id, request),
                InboundRpc::Duel(request) => self.on_duel_rpc(id, request),
                InboundRpc::Stall(request) => self.on_stall_rpc(id, request),
                InboundRpc::Options(request) => self.on_option_rpc(id, request),
                InboundRpc::Appearance(request) => self.on_appearance_rpc(id, &request),
                InboundRpc::Helper(request) => self.on_helper_rpc(id, request),
                InboundRpc::Companion(request) => self.on_companion_rpc(id, request),
                InboundRpc::Quest(request) => self.on_quest_rpc(id, request),
                InboundRpc::Event(request) => {
                    self.apply_effect(Effect::Event(super::EventEffect::Request {
                        player: id,
                        request,
                    }));
                }
                InboundRpc::SignIn(request) => self.on_sign_in_rpc(id, request),
                InboundRpc::Bingo(request) => self.on_bingo_rpc(id, request),
                InboundRpc::Dungeon(request) => self.on_dungeon_rpc(id, request),
                InboundRpc::Clan(request) => self.on_clan_request(id, request),
                InboundRpc::Meter(request) => self.on_meter_request(id, request),
                InboundRpc::AutoParty => self.on_auto_party(id),
                InboundRpc::SwitchPremium(index) => {
                    self.apply_effect(Effect::SwitchPremium { player: id, index });
                }
            }
        }
        if !gm_calls.is_empty() {
            self.on_gm_calls(id, gm_calls, now);
        }
    }

    /// RPC 304 (Phase 2 Task 11): a checked bar replaces the player's through
    /// [`Effect::SetShortcuts`]; a refused one changes nothing and is a client violation (R-SEC-3).
    fn on_shortcut_save(&mut self, id: PlayerId, save: &pawn::ServerSaveShortCutParams) {
        let Some(character) = self.players.get(id).map(|p| p.player.character) else {
            return;
        };
        match decode_shortcuts(save, &self.session.content.magic) {
            Ok(shortcuts) => self.apply_effect(Effect::SetShortcuts {
                player: id,
                shortcuts,
            }),
            Err(error) => {
                tracing::debug!(character_id = character.0, %error, "skill bar save refused");
                self.record_client_violation(
                    id,
                    ViolationKind::MalformedPacket,
                    Severity::Medium,
                    "skill bar save refused",
                );
            }
        }
    }
}
