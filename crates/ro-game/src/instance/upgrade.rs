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
//!
//! **The announcement** of a success to +9 or higher, or to +7 or higher for an Epic or Unique item,
//! goes to every clan socket after the commit (K309 (5), K324, [`crate::upgrade::announce`];
//! `Instance::announce_upgrade`).
//!
//! **The upgrade captcha** comes after every `[items] upgrade_captcha_every` attempts (K324,
//! [`crate::upgrade::tally`]): the attempt that reaches the number goes ahead and opens it; while it is
//! owed, every request is refused with `UpgradeMacro` and takes nothing.

use ro_net_ue::NetGuid;
use ro_protocol::enums::{ECaptchaType, EUpgradeRequestType};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use std::sync::Arc;

use super::Instance;
use crate::effect::Effect;
use crate::item::{ItemCall, SlotChange, TxnNotice, UpgradeOutcome};
use crate::progression::PawnTarget;
use crate::punished_action::PunishedAction;
use crate::random_stream::FRandomStream;
use crate::unit::{PlayerId, UnitRef};
use crate::upgrade::action_points::upgrade_action_points;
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
    /// The upgrade captcha comes after `every` upgrade attempts, 0: never (K324, `[items]
    /// upgrade_captcha_every`, [`crate::upgrade::tally`]). Before the instance runs.
    pub fn set_upgrade_captcha_every(&mut self, every: u32) {
        self.upgrade_captcha_every = every;
    }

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
        // While the captcha of the anvil waits, nothing is upgraded and nothing taken (Phase 8 Task 20).
        // One owed after the upgrades but not open (the player left with it, or its time ran out) is
        // opened again (K324).
        let owed = placed.upgrade_tally.is_due(self.upgrade_captcha_every);
        // A detected macro (K363, P9-450): "Item upgrade disabled." for the rest of the stay.
        let planned = if self.macro_detected(id)
            || self.open_captcha(id) == Some(ECaptchaType::UpgradeCount)
        {
            Err(UpgradeRefusal::Captcha)
        } else if owed {
            self.open_upgrade_captcha(id);
            Err(UpgradeRefusal::Captcha)
        } else {
            planned
        };
        // Phase 8 Task 19: a punishment of the upgrade (kind 14, or 24) takes nothing; a preview is still shown.
        // The player reads the client's line of the punishment, the window the refusal `Busy` (guessed: no
        // result code of the client names a punishment).
        let planned = match planned {
            preview @ Ok(Planned::Preview(_)) => preview,
            _ if self.forbids_action(id, PunishedAction::Upgrade) => {
                self.tell_punished(id, PunishedAction::Upgrade);
                Err(UpgradeRefusal::Busy)
            }
            other => other,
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
        // K412 (3): the New Year that runs on the server takes the item a failure breaks into its pool.
        let new_year = self.new_year_run();
        let plans = [true, false].map(|succeeded| {
            attempt
                .transaction(&placed.player, content, succeeded, new_year)
                .map_err(UpgradeRefusal::Planner)
        });
        let [won, lost] = plans;
        let (won, lost) = (won?, lost?);
        let old = placed.player.inventory.get(attempt.at);
        let old_flag = old.map(|item| item.flag);
        let from = old.map(|item| item.item);
        let character_id = placed.player.character.0;

        let roll = chance::roll(&mut FRandomStream::with_seed(self.rng.next_u32()));
        let succeeded = attempt.chance.succeeds(roll);
        let every = self.upgrade_captcha_every;
        let mut captcha_due = false;
        if let Some(placed) = self.players.get_mut(id) {
            placed.last_upgrade_s = Some(now.saturating_add(facts::UDP_UPGRADE_COOLDOWN_S));
            // The attempt counts towards the upgrade captcha (K324), carried to World for the next stay.
            captcha_due = placed.upgrade_tally.count_attempt(every);
            if let Some(conn) = placed.conn.as_mut() {
                conn.leave.upgrades_counted(placed.upgrade_tally.count());
            }
        }
        let flag_changed = matches!(
            attempt.outcome(succeeded),
            UpgradeOutcome::Becomes { flag, .. } if Some(flag) != old_flag
        );
        // Before the window takes the attempt's shards.
        let success_item = match attempt.outcome(true) {
            UpgradeOutcome::Becomes { item, .. } => Some(item),
            UpgradeOutcome::Destroyed => None,
        };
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
            from,
            success_item,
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
        // The attempt that reaches the number goes ahead; the next one waits for the answer (K324).
        if captcha_due {
            self.open_upgrade_captcha(id);
        }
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

    /// Apply phase: the attempt of `notice` was committed as `changes`. A success whose result is +9 or
    /// higher (+7 for an Epic or Unique item, K324) and above the item before it
    /// ([`crate::upgrade::announce::upgrade_notice`]) is handed to the side services for every clan
    /// socket, without waiting (R-ARCH-1); nothing for a failure or while `[items] announce_rare_drops`
    /// is off. One attempt, one banner at most.
    pub(super) fn announce_upgrade(
        &self,
        id: PlayerId,
        notice: &UpgradeNotice,
        changes: &[SlotChange],
    ) {
        if !self.announce_rare_drops || !notice.succeeded {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let items = &self.session.content.items;
        let Some(from) = notice.from.and_then(|item| items.get(item)) else {
            return;
        };
        // The item the slot holds after the commit: the result of the success.
        let Some(to) = changes
            .iter()
            .find(|change| change.at == notice.at)
            .and_then(|change| change.item.as_ref())
            .and_then(|held| items.get(held.item))
        else {
            return;
        };
        let Some(mut banner) =
            crate::upgrade::announce::upgrade_notice(&placed.player.name, from, to)
        else {
            return;
        };
        // The blacksmith's card of a success (RE K384.1: `shout_type` 5 with `BlackSmith`).
        banner.shout = Some(self.item_shout(
            &placed.player.name,
            to.item.item_id,
            ro_protocol::enums::EShoutItemInfoType::ItemUpgradeSuccess,
            crate::gm::UPGRADE_TARGET,
        ));
        tracing::info!(
            character_id = placed.player.character.0,
            from = from.item.item_id.0,
            to = to.item.item_id.0,
            "high upgrade announced"
        );
        self.gm_notice_out(banner);
    }

    /// Apply phase: the anvil attempt of `notice` was committed; an Epic or Unique item's attempt from +7, +8 or
    /// +9 pays its action points, success or failure (official F 31048,
    /// [`crate::upgrade::action_points`]), and the client is told (`SendClientActionPointsChange`).
    pub(super) fn earn_upgrade_action_points(&mut self, id: PlayerId, notice: &UpgradeNotice) {
        if !matches!(notice.window, Window::Anvil { .. }) {
            return;
        }
        let content = Arc::clone(&self.session.content);
        let success = notice.success_item.and_then(|item| content.items.get(item));
        let Some(points) = notice
            .from
            .and_then(|item| content.items.get(item))
            .and_then(|from| upgrade_action_points(from, success, notice.succeeded))
        else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.earn_action_points(points);
        tracing::info!(
            character_id = placed.player.character.0,
            points,
            succeeded = notice.succeeded,
            "action points of an upgrade"
        );
        self.show_points(id, false, true);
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
