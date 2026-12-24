//! Item upgrades in the instance (Phase 4 Task 11b; apply phase, [`Instance::on_upgrade_rpc`]).
//!
//! The windows' modules plan read-only ([`crate::upgrade`]); here the attempt gets its cooldown, its
//! roll and its Exchange.
//!
//! **The roll** is drawn once per attempt from a stream seeded by the instance's own generator, after
//! every check and before the Exchange is queued. It is never logged before the commit and never told
//! when the database refuses the attempt, so nobody learns a roll that did not count.
//!
//! **The cooldown** is the executor's (`0x1457BA9D0`): an attempt writes `now + 1` in whole seconds and
//! the next one is refused while now is not above it. It starts with the roll, so an attempt the
//! database refuses has started it too, and a refused request has not. A preview neither waits for it nor
//! starts it.
//!
//! **The anvil's reach** (K197): an upgrade of any window needs an anvil of the level within reach
//! ([`Instance::anvil_in_reach`]); a level without an anvil refuses every upgrade (K201).
//!
//! **The effect** of the anvil is shown to everyone who sees the player once the Exchange is carried
//! out ([`Instance::show_anvil_effect`]).

use ro_net_ue::NetGuid;
use ro_protocol::enums::EUpgradeRequestType;
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use std::sync::Arc;

use super::Instance;
use crate::effect::Effect;
use crate::item::{ItemCall, TxnNotice, UpgradeOutcome};
use crate::progression::PawnTarget;
use crate::random_stream::FRandomStream;
use crate::unit::{PlayerId, UnitRef};
use crate::upgrade::wire::{UpgradeCall, anvil_effect};
use crate::upgrade::{
    Attempt, Planned, UpgradeNotice, UpgradeRefusal, UpgradeRpc, Window, accessory, anvil, chance,
    rewindable,
};
use crate::violation::{Violation, ViolationContext};

/// How far the anvil an upgrade counts may be from the player, in cm (`udp.upgrade.anvil_range_cm`,
/// `Bp_Anvil_C`).
#[expect(
    clippy::cast_precision_loss,
    reason = "the catalog's 1500 is exact in f32"
)]
const ANVIL_REACH_CM: f32 = facts::UDP_UPGRADE_ANVIL_RANGE_CM as f32;

/// What a request names, for its answer.
struct Asked<'a> {
    window: Window,
    slot: u8,
    kind: Option<EUpgradeRequestType>,
    anvil: Option<&'a ObjectRef>,
}

impl Instance {
    /// An upgrade request of the player `id` between ticks, as if its client sent it. Test support only
    /// (a player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn upgrade_request(&mut self, id: PlayerId, rpc: &UpgradeRpc) {
        self.on_upgrade_rpc(id, rpc);
    }

    /// Apply phase: one upgrade request of the player `id` (the inbound seam).
    pub(super) fn on_upgrade_rpc(&mut self, id: PlayerId, rpc: &UpgradeRpc) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let content = content.as_ref();
        let (asked, planned) = match rpc {
            UpgradeRpc::Anvil(params) => (
                Asked {
                    window: Window::Anvil {
                        laid: params.slot_scroll_array.clone().unwrap_or_default(),
                        shards: Vec::new(),
                    },
                    slot: params.itemslot.unwrap_or(0),
                    kind: None,
                    anvil: params.anvil_actor.as_ref(),
                },
                anvil::plan(placed, params, content),
            ),
            UpgradeRpc::Accessory(params) => (
                Asked {
                    window: Window::Accessory,
                    slot: params.main_item_slot.unwrap_or(0),
                    kind: params.upgrade_request_type,
                    anvil: None,
                },
                accessory::plan(placed, params, content),
            ),
            UpgradeRpc::Rewindable(params) => (
                Asked {
                    window: Window::Rewindable,
                    slot: params.main_item_slot.unwrap_or(0),
                    kind: params.upgrade_request_type,
                    anvil: None,
                },
                rewindable::plan(placed, params, content),
            ),
            UpgradeRpc::Required(request) => {
                self.answer_upgrade_needs(id, request);
                return;
            }
        };
        let reach = match planned {
            Ok(_) => self.anvil_in_reach(id, &asked),
            Err(_) => Ok(None),
        };
        let refused = match (planned, reach) {
            (Ok(_), Err(refusal)) | (Err(refusal), _) => refusal,
            (Ok(Planned::Preview(preview)), Ok(_)) => {
                let Some(placed) = self.players.get(id) else {
                    return;
                };
                let at = crate::upgrade::inventory_slot(asked.slot);
                let calls =
                    at.map(|at| placed.player.upgrade_previewed(&asked.window, at, &preview));
                match calls {
                    Ok(Ok(calls)) => {
                        for call in calls {
                            self.queue_item_call(id, call);
                        }
                    }
                    other => tracing::error!(?id, ?other, "upgrade preview not written"),
                }
                return;
            }
            (Ok(Planned::Attempt(attempt)), Ok(anvil)) => {
                match self.try_upgrade(id, &asked, attempt, anvil) {
                    Ok(()) => return,
                    Err(refusal) => refusal,
                }
            }
        };
        self.refuse_upgrade(id, &asked, refused);
    }

    /// The anvil's reach (K197; `docs/data/tables/map_anvil.md`): the anvil the request counts must be
    /// within [`ANVIL_REACH_CM`] of the player, 3D. The anvil window counts the anvil it names (a
    /// reference that is not an anvil of the level is refused), a null reference and the other two
    /// windows the nearest anvil of the level. The anvil may be named in a World Partition cell of the
    /// level (client 17.0.0, `zone::anvils`). A level without an anvil refuses every upgrade
    /// (K201: the build places one anvil, in L_Dorion).
    /// Returns the NetGUID of a named anvil, for its effect.
    fn anvil_in_reach(
        &mut self,
        id: PlayerId,
        asked: &Asked<'_>,
    ) -> Result<Option<NetGuid>, UpgradeRefusal> {
        let content = Arc::clone(&self.session.content);
        let at = self
            .players
            .get(id)
            .map(|placed| placed.player.unit.position)
            .ok_or(UpgradeRefusal::Busy)?;
        let Some(zone) = self.zone.as_deref_mut() else {
            return Ok(None);
        };
        // A level without an anvil finds none, so it refuses every upgrade (K201).
        let anvils = content.anvils.of_level(zone.level_path());
        let (anvil, guid) = match asked.anvil.filter(|reference| reference.net_guid != 0) {
            Some(reference) => {
                let Some((index, guid)) = zone.anvil_of_request(anvils, reference) else {
                    // The object path the client named, for a reference that is no anvil of the level.
                    tracing::debug!(?reference, "upgrade names no anvil of the level");
                    return Err(UpgradeRefusal::NoAnvil);
                };
                (anvils.get(index), Some(guid))
            }
            None => (
                anvils.iter().min_by(|a, b| {
                    a.location_cm
                        .distance_squared(at)
                        .total_cmp(&b.location_cm.distance_squared(at))
                }),
                None,
            ),
        };
        match anvil {
            Some(anvil) if anvil.location_cm.distance(at) <= ANVIL_REACH_CM => Ok(guid),
            _ => Err(UpgradeRefusal::NoAnvil),
        }
    }

    /// Rolls `attempt` and starts its Exchange.
    fn try_upgrade(
        &mut self,
        id: PlayerId,
        asked: &Asked<'_>,
        attempt: Attempt,
        anvil: Option<NetGuid>,
    ) -> Result<(), UpgradeRefusal> {
        let now = self.unix_s();
        let cap = self.item_deps.gold_carry_cap;
        let placed = self.players.get(id).ok_or(UpgradeRefusal::Busy)?;
        if placed.last_upgrade_s.is_some_and(|stamp| now <= stamp) {
            return Err(UpgradeRefusal::Cooldown);
        }
        // An outcome the item core would refuse is refused before the roll, so that a refusal never
        // tells how the roll fell.
        let content = &self.session.content;
        let plans = [true, false].map(|succeeded| {
            attempt
                .transaction(&placed.player, content, succeeded)
                .map_err(UpgradeRefusal::Planner)
        });
        let [won, lost] = plans;
        let (won, lost) = (won?, lost?);
        let old_flag = placed
            .player
            .inventory
            .get(attempt.at)
            .map(|item| item.flag);
        let character_id = placed.player.character.0;

        let roll = chance::roll(&mut FRandomStream::with_seed(self.rng.next_u32()));
        let succeeded = attempt.chance.succeeds(roll);
        if let Some(placed) = self.players.get_mut(id) {
            placed.last_upgrade_s = Some(now.saturating_add(facts::UDP_UPGRADE_COOLDOWN_S));
        }
        let flag_changed = matches!(
            attempt.outcome(succeeded),
            UpgradeOutcome::Becomes { flag, .. } if Some(flag) != old_flag
        );
        tracing::debug!(
            character_id,
            chance = attempt.chance.basis_points(),
            gold = attempt.gold.0,
            "upgrade attempt"
        );
        let window = match &asked.window {
            Window::Anvil { laid, .. } => Window::Anvil {
                laid: laid.clone(),
                shards: attempt.shards,
            },
            other => other.clone(),
        };
        let notice = UpgradeNotice {
            window,
            at: attempt.at,
            succeeded,
            flag_changed,
            cost: attempt.gold,
            cap,
            anvil,
        };
        // A refusal from here on is told by the notice.
        self.start_noticed_txn(
            id,
            if succeeded { won } else { lost },
            TxnNotice::Upgraded(Box::new(notice)),
        );
        Ok(())
    }

    /// `GetUpgradeRequiredDatas_Server`: what the named item needs.
    fn answer_upgrade_needs(
        &mut self,
        id: PlayerId,
        request: &social::GetUpgradeRequiredDatasServerParams,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match placed.player.upgrade_needs(request, self.content()) {
            Ok(answer) => self.queue_item_call(
                id,
                ItemCall::Upgrade(Box::new(UpgradeCall::RequiredDatas(answer))),
            ),
            Err(error) => tracing::error!(?id, %error, "upgrade needs not written"),
        }
    }

    /// Tells the window that asked why its request was refused; nothing changed.
    fn refuse_upgrade(&mut self, id: PlayerId, asked: &Asked<'_>, refusal: UpgradeRefusal) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        tracing::debug!(
            character_id = player.character.0,
            slot = asked.slot,
            %refusal,
            "upgrade refused"
        );
        let violation = refusal.violation().map(|(kind, severity)| {
            Effect::Violation(Violation {
                kind,
                severity,
                context: ViolationContext {
                    character: Some(player.character),
                    opcode: None,
                    detail: "upgrade request",
                },
            })
        });
        let calls = player.upgrade_refused(&asked.window, asked.slot, asked.kind, refusal.code());
        if let Some(violation) = violation {
            self.apply_effect(violation);
        }
        for call in calls {
            self.queue_item_call(id, call);
        }
    }

    /// Shows the effect of `notice`'s anvil to every other player who sees `id`; the owner's own comes
    /// with its result.
    pub(super) fn show_anvil_effect(&mut self, id: PlayerId, notice: &UpgradeNotice) {
        let Some(anvil) = notice.anvil else {
            return;
        };
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                let call = anvil_effect(PawnTarget::Remote(id), anvil, notice.succeeded);
                self.queue_item_call(viewer, call);
            }
        }
    }
}
