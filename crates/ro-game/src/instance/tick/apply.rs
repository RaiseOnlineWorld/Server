//! Apply phase of the tick (module `tick`): the only phase that changes game state (R-ARCH-2).
//! Every [`Effect`] is executed here, in the order it was pushed. The arms of the effect families are in
//! `apply/{moves,sessions,desks,items,world}.rs` (P9-513); the magic arms are `apply_magic`'s.

use crate::effect::Effect;
use crate::gm::GmReply;
use crate::instance::{Instance, trade};
use crate::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use std::collections::BTreeSet;
use std::time::Instant;

mod desks;
mod items;
mod moves;
mod sessions;
mod world;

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
        let now = self.tick_at;
        // First the rates of this moment on every player, so everything the tick gives counts with them.
        self.refresh_area_rates(now);
        // Then the Sevenfold slots as they stand now, so that this tick's hits meet them (WP-5.7, RE A7): planned from
        // the state before the effects, written here.
        let slots = self.plan_sevenfold_slots();
        self.apply_sevenfold_slots(slots, now);
        self.spawns.begin_apply();
        self.recount_after_content();
        self.policy_pass();
        self.take_test_shop();
        // The answers of the password desk first (Phase 4 Task 11c): they belong to earlier ticks.
        self.settle_seal_checks();
        // And the reads of the New Year pool for the present boxes (K412 (3)).
        self.settle_pool_draws();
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
            moves @ (Effect::Placing { .. }
            | Effect::MoveTo { .. }
            | Effect::ClientMove { .. }
            | Effect::Turn { .. }
            | Effect::MovementState { .. }
            | Effect::SpeedAnchor { .. }
            | Effect::RecordMove { .. }
            | Effect::UnjudgedMove { .. }
            | Effect::OffNavMesh { .. }
            | Effect::Teleported { .. }
            | Effect::RequestChannelChange { .. }
            | Effect::SetSpeedModifiers { .. }
            | Effect::SpeedChanged { .. }
            | Effect::TownReturn { .. }
            | Effect::GateTeleport { .. }
            | Effect::StartTransfer { .. }
            | Effect::TransferAnswered { .. }
            | Effect::TransferUnanswered { .. }
            | Effect::CorrectPosition { .. }
            | Effect::RejectMove { .. }
            | Effect::MovementBroadcast { .. }) => self.apply_moves(moves),
            sessions @ (Effect::Violation(..)
            | Effect::PunishedNotice { .. }
            | Effect::Admit { .. }
            | Effect::Leave { .. }
            | Effect::ClanNationChanged { .. }
            | Effect::KickNotice { .. }
            | Effect::LeaveAll { .. }
            | Effect::AttachUdp { .. }
            | Effect::UdpDatagram { .. }
            | Effect::DetachUdp { .. }
            | Effect::SetShortcuts { .. }
            | Effect::StartSpawnProtection { .. }
            | Effect::EndSpawnProtection { .. }
            | Effect::EquipmentChanged { .. }
            | Effect::RefuseActorRequest { .. }) => self.apply_sessions(sessions),
            desks @ (Effect::DevReply { .. }
            | Effect::ObserversReply { .. }
            | Effect::ShopPurchase { .. }
            | Effect::ItemRecoveryClaim { .. }
            | Effect::GmReply { .. }
            | Effect::GmOrder { .. }
            | Effect::GmNotice(..)
            | Effect::BanNotice(..)
            | Effect::GmReplyOnTransfer { .. }
            | Effect::GmReplyOnStart { .. }
            | Effect::GmPlace { .. }
            | Effect::SpeedLimitOverride { .. }
            | Effect::Titles(..)
            | Effect::Bonuses(..)
            | Effect::Party(..)
            | Effect::Clan { .. }
            | Effect::Quest { .. }
            | Effect::RuneRequest { .. }
            | Effect::ChannelList(..)
            | Effect::SendTcp { .. }) => self.apply_desks(desks),
            items @ (Effect::ItemTxn { .. }
            | Effect::WearItems { .. }
            | Effect::RepairWorn { .. }
            | Effect::ItemTxnNoticed { .. }
            | Effect::SendItemRpc { .. }
            | Effect::CastItemMagic { .. }
            | Effect::BagUse { .. }
            | Effect::ItemTxnDone { .. }
            | Effect::InventoryChanged { .. }
            | Effect::ItemTxnRefused { .. }
            | Effect::LootBoxExpired { .. }
            | Effect::EndTrade { .. }
            | Effect::TradeDone { .. }
            | Effect::DropLimitCounts { .. }) => self.apply_items(items),
            world @ (Effect::Appear { .. }
            | Effect::Disappear { .. }
            | Effect::DeferAppears { .. }
            | Effect::ViewReady { .. }
            | Effect::OutsideSince { .. }
            | Effect::SpawnNpc { .. }
            | Effect::RespawnNpc { .. }
            | Effect::NpcCorpseEnd { .. }
            | Effect::DespawnNpc { .. }
            | Effect::Event(..)
            | Effect::Kill { .. }
            | Effect::KillCredit { .. }
            | Effect::NpcMove { .. }
            | Effect::NpcSetState { .. }
            | Effect::NpcAssist { .. }
            | Effect::NpcCast { .. }
            | Effect::NpcTurnCast { .. }
            | Effect::NpcSkillShown { .. }
            | Effect::NpcThrow { .. }
            | Effect::NpcAttack { .. }
            | Effect::Damage { .. }
            | Effect::BasicSwing { .. }
            | Effect::EchoStateFlag { .. }
            | Effect::EchoSkillLockRemoval { .. }
            | Effect::GainExp { .. }
            | Effect::LoseExp { .. }
            | Effect::Regenerate { .. }
            | Effect::LowHpTriggers { .. }
            | Effect::GearExpired { .. }
            | Effect::RunesEnded { .. }
            | Effect::BindingEnded { .. }
            | Effect::SetPosture { .. }
            | Effect::NpcAnimation { .. }
            | Effect::Revive { .. }
            | Effect::PremiumEnded { .. }
            | Effect::SetAutoLoot { .. }
            | Effect::ChangeWalkStyle { .. }
            | Effect::SwitchPremium { .. }
            | Effect::HelperRan { .. }
            | Effect::Recalled { .. }
            | Effect::SetMount { .. }
            | Effect::SetPet { .. }
            | Effect::PetStep { .. }
            | Effect::AnimalsEnded { .. }
            | Effect::ApplyBuff { .. }
            | Effect::RemoveBuff { .. }
            | Effect::EndFreeze { .. }
            | Effect::BuffsRestored { .. }
            | Effect::RestoreBuff { .. }) => self.apply_world(world),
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
