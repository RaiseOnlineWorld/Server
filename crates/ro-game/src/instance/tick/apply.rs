//! Apply phase of the tick (module `tick`): the only phase that changes game state (R-ARCH-2).
//! Every [`Effect`] is executed here, in the order it was pushed.

use crate::effect::Effect;
use crate::gm::GmReply;
use crate::instance::{Instance, trade};
use crate::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use std::collections::BTreeSet;
use std::time::Instant;

/// The players whose leave is among a tick's effects (`Effect::Leave` of their present admission, or
/// `Effect::LeaveAll`), known before the effects run.
#[derive(Debug, Default)]
pub(in crate::instance) struct LeavesInTick {
    all: bool,
    players: BTreeSet<PlayerId>,
}

impl LeavesInTick {
    /// Whether player `id` leaves in this tick.
    pub(in crate::instance) fn has(&self, id: PlayerId) -> bool {
        self.all || self.players.contains(&id)
    }
}

impl Instance {
    /// Apply phase: executes `effects` in order and empties the buffer, then hands the tick's
    /// visibility changes to the appear sinks (Task 14). The only place that changes instance state
    /// (R-ARCH-2).
    pub fn apply(&mut self, effects: &mut Vec<Effect>) {
        self.spawns.begin_apply();
        self.recount_after_content();
        self.policy_pass();
        self.take_test_shop();
        // The answers of the password desk first (Phase 4 Task 11c): they belong to earlier ticks.
        self.settle_seal_checks();
        // The same for the quest jobs (Phase 5 Task 8).
        self.settle_quest_jobs();
        // Then the script time of the tick, first for what waited for it: the accepts and turn-ins, the
        // kills and the quests' times (Phase 5 Tasks 9a, 10 and 13). A player whose leave is among the
        // effects below gets nothing started: its leave would come after it.
        self.leaves_in_tick = self.leaves_among(effects);
        self.quest_pass();
        self.leaves_in_tick = LeavesInTick::default();
        self.duel_pass();
        for effect in effects.drain(..) {
            // A panic while the effect is applied names the character it is about (G-P8-30).
            let _handling = self
                .concerned_character(&effect)
                .map(crate::instance::Handling::of);
            self.apply_effect(effect);
        }
        // The anglers' clocks after the tick's effects: the answers and requests the input phase took
        // (a commit, a leave, a stand-up, a move) are applied before a bite or a pull, as the compute
        // phase judged them. Before them, a pull could start an Exchange beside a leave that was asked
        // with nothing pending.
        self.fishing_pass();
        // The same for the turns at the gathering nodes (Phase 5 Task 15b): a leave, a commit or a move of
        // this tick comes first, so no turn starts a transaction beside a leave.
        self.gathering_pass();
        self.social_pass();
        // After the joins: who is banned leaves at once (Phase 6 Task 19).
        self.punishment_pass();
        self.tell_sits();
        // After every hit, death, entry and leave of the tick (Phase 7 Task 6).
        self.event_pass();
        self.dispatch_visibility();
        self.party_pass();
    }

    /// The players `effects` lets leave, as [`Effect::Leave`] resolves its admission when it is applied.
    fn leaves_among(&self, effects: &[Effect]) -> LeavesInTick {
        let mut leaves = LeavesInTick::default();
        for effect in effects {
            match effect {
                Effect::Leave {
                    character,
                    admission,
                    ..
                } => {
                    let current = self.player_id(*character).filter(|id| {
                        self.players
                            .get(*id)
                            .is_some_and(|p| p.admission == *admission)
                    });
                    if let Some(id) = current {
                        leaves.players.insert(id);
                    }
                }
                Effect::LeaveAll { .. } => leaves.all = true,
                _ => {}
            }
        }
        leaves
    }

    /// Applies one effect of [`Self::apply`].
    pub(in crate::instance) fn apply_effect(&mut self, effect: Effect) {
        match effect {
            Effect::Placing { unit, kind, to } => {
                if let UnitRef::Player(id) = unit
                    && let Some(placed) = self.players.get(id)
                {
                    let from = placed.player.unit.position;
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        kind = kind.as_str(),
                        selector = kind.selector(),
                        from_x = from.x,
                        from_y = from.y,
                        from_z = from.z,
                        to_x = to.x,
                        to_y = to.y,
                        to_z = to.z,
                        "server placement"
                    );
                    self.excuse_placed(id, kind);
                }
            }
            Effect::MoveTo {
                unit,
                position,
                yaw_deg,
            } => self.move_unit(unit, position, yaw_deg),
            Effect::ClientMove {
                unit,
                position,
                yaw_deg,
                epoch,
            } => {
                if !self.placed_since(unit, epoch) {
                    // Task 31: a move ends a stealth of state 1 or 5.
                    self.stealth_on_move(unit, position);
                    self.move_unit(unit, position, yaw_deg);
                }
            }
            Effect::Turn {
                unit,
                yaw_deg,
                epoch,
            } => {
                if !self.placed_since(unit, epoch)
                    && let Some(u) = self.unit_mut(unit)
                {
                    u.yaw_deg = yaw_deg;
                }
            }
            Effect::MovementState { unit, at } => {
                if let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get_mut(id)
                {
                    player.last_movement_state = at;
                }
            }
            Effect::SpeedAnchor {
                unit,
                anchor,
                kind,
                epoch,
            } => {
                if epoch.is_some_and(|epoch| self.placed_since(unit, epoch)) {
                    return;
                }
                self.speed_anchor(unit, anchor, kind);
            }
            Effect::RecordMove {
                unit,
                accepted,
                cap_cm_per_s,
                epoch,
            } => {
                if !self.placed_since(unit, epoch)
                    && let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get_mut(id)
                {
                    player.move_history.record(accepted, cap_cm_per_s);
                }
            }
            Effect::UnjudgedMove {
                unit,
                measure,
                why,
                at,
            } => self.log_unjudged_move(unit, &measure, why, at),
            Effect::OffNavMesh { unit, position, at } => {
                if let UnitRef::Player(id) = unit
                    && let Some(player) = self.players.get(id)
                {
                    let character = player.player.character;
                    self.violations.observe_off_mesh(character, position, at);
                }
            }
            Effect::Teleported { unit, kind } => self.teleported(unit, kind),
            Effect::RequestChannelChange {
                player,
                from,
                to,
                gm_arrival,
                is_gm_order,
            } => {
                self.request_channel_change(player, from, to, (gm_arrival, is_gm_order));
            }
            Effect::SetSpeedModifiers { unit, modifiers } => {
                if let Some(u) = self.unit_mut(unit) {
                    let moved =
                        u.speed.max_walk_speed().to_bits() != modifiers.max_walk_speed().to_bits();
                    u.speed = modifiers;
                    if moved {
                        self.apply_effect(Effect::SpeedChanged { unit });
                    }
                }
            }
            Effect::SpeedChanged { unit } => self.speed_changed(unit),
            Effect::TownReturn { unit, points, at } => self.town_return(unit, &points, at),
            Effect::GateTeleport {
                unit,
                points,
                at,
                cost,
            } => self.gate_teleport(unit, &points, at, cost),
            Effect::StartTransfer {
                unit,
                zone,
                points,
                at,
                cost,
                is_gm_order,
            } => self.start_transfer(unit, zone, &points, at, (cost, is_gm_order)),
            Effect::TransferAnswered { input } => self.transfer_answered(input),
            Effect::TransferUnanswered { player } => {
                if let Some(placed) = self.players.get_mut(player)
                    && placed.transfer.is_some_and(|t| t.issued.is_none())
                {
                    placed.transfer = None;
                    if let Some(reply) = placed.transfer_reply.take() {
                        let _ = reply.send(GmReply::TransferRefused {
                            reason: "World did not answer the transfer",
                        });
                    }
                    tracing::warn!(
                        character_id = placed.player.character.0,
                        "zone transfer unanswered by World; given up"
                    );
                }
            }
            Effect::CorrectPosition { unit, to, epoch } => {
                if !self.placed_since(unit, epoch) {
                    self.correct_position(unit, to);
                }
            }
            Effect::RejectMove {
                unit,
                violation,
                measure,
                at,
            } => {
                if let UnitRef::Player(_) = unit {
                    self.policy.note(&violation, at);
                    self.violations
                        .record_move(&violation, measure.as_ref(), at);
                }
            }
            Effect::Violation(violation) => self.record_violation(&violation),
            Effect::PunishedNotice { player, action } => self.tell_punished(player, action),
            Effect::Admit {
                input,
                start_time_s,
                at,
            } => self.admit(input, start_time_s, at),
            Effect::Leave {
                character,
                admission,
                reason,
            } => {
                let current = self
                    .player_id(character)
                    .and_then(|id| Some((id, self.players.get(id)?.admission)));
                match current {
                    Some((id, current)) if current == admission => {
                        self.leave_or_wait(id, reason);
                    }
                    // The leave of an older admission (a replaced connection reporting late)
                    // must not remove the character's newer player.
                    Some(_) => tracing::debug!(
                        character_id = character.0,
                        admission = admission.get(),
                        reason = reason.as_str(),
                        "leave of an older admission ignored"
                    ),
                    // A leave can cross the player's own earlier leave (a replaced session
                    // that already disconnected), or follow a join the instance refused.
                    None => tracing::debug!(
                        character_id = character.0,
                        reason = reason.as_str(),
                        "leave for a character that is not in the instance"
                    ),
                }
            }
            Effect::LeaveAll { reason } => {
                let ids: Vec<_> = self.players.keys().collect();
                for id in ids {
                    self.leave_or_wait(id, reason);
                }
            }
            Effect::AttachUdp { input } => self.attach_udp(input),
            Effect::UdpDatagram { input, now } => self.udp_datagram(input, now),
            Effect::DetachUdp { character, link } => {
                let conn = self
                    .player_id(character)
                    .and_then(|id| self.players.get_mut(id))
                    .and_then(|p| p.conn.as_mut());
                let session = match conn {
                    Some(conn) if conn.udp.as_ref().is_some_and(|u| u.link() == link) => {
                        conn.udp.take()
                    }
                    _ => None,
                };
                match session {
                    Some(session) => {
                        // The endpoint closed the link: the UDP side ends, the player stays
                        // until its TCP leave (TCP owns the presence).
                        tracing::info!(character_id = character.0, "udp link detached");
                        self.end_session(&session, false);
                        if let Some(id) = self.player_id(character) {
                            self.reset_viewer(id);
                        }
                    }
                    None => tracing::debug!(
                        character_id = character.0,
                        "detach of a udp link that is not the player's current one ignored"
                    ),
                }
            }
            Effect::SetShortcuts { player, shortcuts } => self.set_shortcuts(player, shortcuts),
            Effect::StartSpawnProtection { player, at } => {
                if let Some(placed) = self.players.get_mut(player) {
                    placed.player.start_spawn_protection(at);
                }
            }
            Effect::EndSpawnProtection { player } => {
                if let Some(placed) = self.players.get_mut(player)
                    && let Some(delta) = placed.player.end_spawn_protection()
                {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        "spawn protection ended"
                    );
                    // The player and every player that sees it (G-P2-16).
                    self.queue_tcp(player, TcpMessage::ActorStateDelta(delta.clone()));
                    for viewer in self.observers_of(UnitRef::Player(player)) {
                        self.queue_tcp(viewer, TcpMessage::ActorStateDelta(delta.clone()));
                    }
                }
            }
            Effect::MovementBroadcast { unit, state, epoch } => {
                if !self.placed_since(unit, epoch) {
                    self.broadcast_movement(unit, state);
                }
            }
            Effect::EquipmentChanged { player, slot } => {
                if let Some(placed) = self.players.get(player) {
                    let visual = placed.player.equipment_visual(slot);
                    self.queue_tcp(player, TcpMessage::EquipItemVisualMulticast(visual.clone()));
                    for viewer in self.observers_of(UnitRef::Player(player)) {
                        self.queue_tcp(
                            viewer,
                            TcpMessage::EquipItemVisualMulticast(visual.clone()),
                        );
                    }
                }
            }
            Effect::RefuseActorRequest { player, actor_id } => {
                self.refuse_actor_request(player, actor_id);
            }
            Effect::DevReply { input } => self.dev_reply(input),
            Effect::ObserversReply { input } => self.observers_reply(input),
            Effect::ShopPurchase { input } => self.shop_purchase(input),
            Effect::ItemRecoveryClaim { input } => self.item_recovery_claim(input),
            Effect::GmReply { input, reply } => self.gm_reply(input, reply),
            Effect::GmOrder { input, action } => {
                let reply = self.apply_gm_order(&action);
                self.gm_reply(input, reply);
            }
            Effect::GmNotice(notice) => self.gm_notice_out(notice),
            Effect::BanNotice(notice) => self.ban_notice(&notice),
            Effect::GmReplyOnTransfer { input, player } => self.gm_reply_on_transfer(input, player),
            Effect::GmReplyOnStart {
                input,
                player,
                zone,
                at,
            } => self.gm_reply_on_start(input, player, zone, at),
            Effect::GmPlace {
                input,
                player,
                position,
                at,
            } => self.gm_place(input, player, position, at),
            Effect::SpeedLimitOverride { player, cm_per_s } => {
                if let Some(placed) = self.players.get_mut(player) {
                    placed.speed_limit_override = cm_per_s;
                    tracing::info!(
                        character_id = placed.player.character.0,
                        cm_per_s,
                        "development speed limit override"
                    );
                }
            }
            Effect::Titles(update) => self.set_titles(&update),
            Effect::Bonuses(update) => self.set_bonuses(update),
            Effect::Party(effect) => self.apply_party(effect),
            Effect::Clan { player, request } => self.on_clan_request(player, *request),
            Effect::Quest { player, effect } => self.apply_quest(player, effect),
            Effect::RuneRequest { player, request } => self.on_rune_request(player, request),
            Effect::ChannelList(update) => {
                if let Some(zone) = self.zone.as_deref_mut() {
                    zone.set_channel_list(&update);
                }
            }
            Effect::SendTcp { unit, msg } => {
                if let UnitRef::Player(id) = unit
                    && let Some(conn) = self.players.get_mut(id).and_then(|p| p.conn.as_mut())
                {
                    conn.outbox.push(msg);
                }
            }
            Effect::ItemTxn { player, txn } => self.start_item_txn(player, txn),
            Effect::WearItems { player, txn } => self.wear_items(player, &txn),
            Effect::RepairWorn { player, percent } => self.repair_worn_items(player, percent),
            Effect::ItemTxnNoticed {
                player,
                txn,
                notice,
            } => {
                self.start_noticed_txn(player, txn, notice);
            }
            Effect::SendItemRpc { player, call } => self.queue_item_call(player, call),
            Effect::CastItemMagic { caster, magic, at } => self.queue_item_cast(caster, magic, at),
            Effect::BagUse { player, at, item } => self.bag_use(player, at, item),
            Effect::ItemTxnDone {
                character,
                txn,
                result,
            } => {
                // Phase 4 Task 28: a web shop purchase that waited for it is answered after the settle.
                let purchase = self.take_shop_purchase(character, txn);
                // K319: so is a claim of a kept item.
                let claim = self.take_recovery_claim(character, txn);
                self.settle_item_txn(character, txn, result);
                if let Some(purchase) = purchase {
                    purchase.answer(result);
                }
                if let Some(claim) = claim {
                    claim.answer(result);
                }
            }
            Effect::InventoryChanged {
                player,
                changes,
                gold,
            } => self.inventory_changed(player, &changes, gold),
            Effect::ItemTxnRefused {
                player,
                txn,
                failure,
            } => {
                if let Some(placed) = self.players.get(player) {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        txn = txn.0,
                        %failure,
                        "item transaction refused; nothing changed"
                    );
                }
            }
            Effect::Appear { viewer, subject } => self.apply_appear(viewer, subject),
            Effect::Disappear {
                viewer,
                subject,
                reason,
            } => self.apply_disappear(viewer, subject, reason),
            Effect::DeferAppears { viewer, subjects } => {
                self.apply_defer_appears(viewer, subjects);
            }
            Effect::ViewReady { viewer } => self.apply_view_ready(viewer),
            Effect::OutsideSince { viewer, subjects } => {
                self.apply_outside_since(viewer, subjects);
            }
            Effect::SpawnNpc {
                point,
                entry,
                npc,
                placement,
            } => self.spawn_npc(&point, entry, npc, placement),
            Effect::RespawnNpc { npc, placement } => self.respawn_npc(npc, placement),
            Effect::NpcCorpseEnd { npc } => self.npc_corpse_end(npc),
            Effect::DespawnNpc { npc } => self.despawn_npc(npc),
            Effect::Event(effect) => self.apply_event(effect),
            Effect::Kill { unit, killer } => self.kill(unit, killer),
            Effect::KillCredit {
                npc,
                template,
                owner,
            } => self.kill_credit(npc, template, owner),
            Effect::NpcMove {
                npc,
                to,
                speed_cm_s,
            } => self.apply_npc_move(npc, to, speed_cm_s),
            Effect::NpcSetState { npc, state, memory } => self.apply_npc_state(npc, state, memory),
            Effect::NpcAssist { npc, target } => self.apply_npc_assist(npc, target),
            Effect::NpcCast { npc, target, magic } => {
                self.apply_npc_cast(npc, target, magic);
            }
            Effect::NpcTurnCast { npc, cast } => self.queue_npc_turn_cast(npc, cast),
            Effect::NpcSkillShown { npc, shown } => self.show_npc_skill(npc, &shown),
            Effect::NpcThrow { npc, target, magic } => self.show_npc_throw(npc, target, magic),
            Effect::NpcAttack { npc, target } => self.apply_npc_attack(npc, target),
            Effect::Damage {
                from,
                to,
                amount,
                kind,
                magic,
            } => {
                let changed = self.apply_damage(from, to, amount, kind, magic);
                // The procs of the worn sets on a hit (Phase 7 Task 38).
                if changed
                    && amount > 0
                    && matches!(
                        kind,
                        crate::combat::hp_change::DamageKind::Basic
                            | crate::combat::hp_change::DamageKind::Skill
                    )
                {
                    self.set_procs_on_hit(from, to);
                }
            }
            Effect::BasicSwing {
                attacker,
                target,
                at,
                interval,
                hit,
            } => self.apply_basic_swing(attacker, target, at, interval, hit),
            Effect::EchoStateFlag { player, flag } => self.echo_state_flag(player, flag),
            Effect::EchoSkillLockRemoval { player, skill_id } => {
                self.echo_skill_lock_removal(player, skill_id);
            }
            Effect::GainExp {
                player,
                amount,
                reason,
            } => self.gain_exp(player, amount, reason),
            Effect::LoseExp {
                player,
                amount,
                reason,
            } => self.lose_exp(player, amount, reason),
            Effect::Regenerate {
                unit,
                hp,
                mp,
                order,
            } => self.regenerate(unit, hp, mp, order),
            Effect::LowHpTriggers { player, outcome } => self.low_hp_triggered(player, outcome),
            Effect::GearExpired { player } => self.gear_expired(player),
            Effect::RunesEnded { player } => self.end_runes(player),
            Effect::BindingEnded { player } => self.end_bindings(player),
            Effect::SetPosture { player, posture } => self.set_posture(player, posture),
            Effect::NpcAnimation { npc, kind } => self.apply_npc_animation(npc, kind),
            Effect::Revive { player, at } => self.revive_in_town(player, at),
            Effect::PremiumEnded { player } => self.end_premium(player),
            Effect::SetAutoLoot { player, filter } => self.set_auto_loot(player, filter),
            Effect::ChangeWalkStyle { player, style } => self.change_walk_style(player, style),
            Effect::SwitchPremium { player, index } => self.switch_premium(player, index),
            Effect::HelperRan { player } => self.helper_ran(player),
            Effect::SetMount { player, mount } => self.set_mount(player, mount),
            Effect::SetPet { player, pet } => self.set_pet(player, pet),
            Effect::PetStep { pet, errand, act } => self.step_pet(pet, errand, act),
            Effect::AnimalsEnded { player } => self.animals_ended(player),
            Effect::LootBoxExpired { id } => self.expire_loot_box(id),
            Effect::EndTrade { trade } => self.end_trade(trade, trade::TradeEnd::Cancelled),
            Effect::TradeDone { trade, result } => self.settle_trade(trade, result),
            Effect::DropLimitCounts { item, counts, own } => {
                self.drop_limit_counts(item, counts, own);
            }
            Effect::ApplyBuff { to, buff } => self.apply_buff(to, buff),
            Effect::RemoveBuff {
                unit,
                kind,
                magic,
                reason,
            } => self.remove_buff(unit, kind, magic, reason),
            Effect::EndFreeze { unit } => self.end_freeze(unit),
            Effect::BuffsRestored { player } => self.buffs_restored(player),
            Effect::RestoreBuff { player, buff } => {
                self.land_buff(UnitRef::Player(player), buff, false);
            }
            magic @ (Effect::OpenCast { .. }
            | Effect::CloseCast { .. }
            | Effect::CastLanding(_)
            | Effect::AnnounceCast { .. }
            | Effect::MarkTarget { .. }
            | Effect::CastResult { .. }
            | Effect::SendOwnMana { .. }
            | Effect::StartCooldown { .. }
            | Effect::SkillHit { .. }
            | Effect::Heal { .. }
            | Effect::ManaChange { .. }
            | Effect::ApplyDot { .. }
            | Effect::SkillLanded { .. }
            | Effect::OverTimeTick { .. }
            | Effect::ArrowsReleased { .. }
            | Effect::AnnounceArrow { .. }
            | Effect::Sacrifice { .. }
            | Effect::ReplayStreams { .. }) => {
                if let Some(other) = self.apply_magic(magic) {
                    tracing::error!(effect = ?other, "magic effect without an apply arm");
                }
            }
            Effect::Progression { player, request } => self.apply_progression(player, request),
            types @ (Effect::Cure { .. }
            | Effect::SkillRevive { .. }
            | Effect::OfferRevive { .. }
            | Effect::Taunt { .. }
            | Effect::Stealth { .. }
            | Effect::EndStealth { .. }
            | Effect::Detect { .. }
            | Effect::EndDetection { .. }
            | Effect::PlaceNpc { .. }
            | Effect::PlacePlayer { .. }
            | Effect::PlaceSkillActor { .. }
            | Effect::SkillActorPulse { .. }
            | Effect::RemoveSkillActor { .. }) => {
                if let Some(other) = self.apply_magic_types(types) {
                    tracing::error!(effect = ?other, "Task 31 effect without an apply arm");
                }
            }
        }
    }

    /// Apply phase, start: counts the tick of the world replication and projects its clocks on
    /// a property update tick of the game state (`zone::world_actors`).
    pub(super) fn begin_zone_tick(&mut self, now: Instant) {
        if let Some(zone) = &mut self.zone {
            zone.begin_tick(now);
        }
    }

    /// Apply phase, end: projects every player with a UDP session into its replicated actors, and
    /// every player whose actors exist into its pawn as other connections see it (R-ARCH-4; Phase 2
    /// Task 19).
    pub(super) fn project_players(&mut self) {
        for record in self.players.values_mut() {
            if let Some(session) = record.conn.as_mut().and_then(|c| c.udp.as_mut()) {
                session.project(&record.player);
            }
        }
        if let Some(zone) = self.zone.as_deref_mut() {
            zone.remote.project(
                self.players
                    .iter()
                    .filter_map(|(id, record)| Some((id, &record.player, record.actor_ids()?))),
            );
        }
    }
}
