//! The landing of a cast at apply (plan Phase 3 Task 25; review I-1, I-5): the judge of its costs
//! (the open cast it takes, Task 25b review I-1; the archery release floor of a release; the
//! cooldown, the MP and the item against the state then) and the landing's effects in order,
//! the item taken first (in memory, K173 (1)) and its records written at their place; and the
//! rate-limited
//! `info` line of an open cast that timed out (review m-4).

use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::MagicId;
use ro_protocol::enums::SkillFailedType;

use super::Instance;
use crate::buff::{BuffEnd, BuffType};
use crate::item::{TxnNotice, cast_item};
use crate::magic::cast::TYPE_ARROW;
use crate::magic::landing::LandingItem;
use crate::magic::records;
use crate::magic::{Landing, MagicSettings, OpenCast};
use crate::unit::{PlayerId, Unit, UnitRef};

/// The open-cast timeout's `info` line is written at most this often (review m-4: E2E-B shows a
/// skill whose cast bar the client never ends; a log interval, not a mechanic).
const CAST_TIMEOUT_LOG_INTERVAL: Duration = Duration::from_secs(10);

/// The rate limit of the open-cast timeout's `info` line: one line per interval, carrying the
/// number of timeouts the interval did not write.
#[derive(Debug, Default)]
pub(super) struct TimeoutLog {
    logged_at: Option<Instant>,
    suppressed: u32,
}

/// Why the apply-time judge refused a landing (logged; the client hears s2c 0x20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LandingRefusal {
    /// The caster died earlier in the same apply pass (re-review n-1).
    Dead,
    /// A stun or a freeze landed on the caster earlier in the same apply pass (K177, final review
    /// A I-1; gate 3 again), or during the cast (gate 2 again, patch 17.0.0).
    CannotAct,
    /// The open cast the landing was judged with is gone: a landing of the same tick took it
    /// (Task 25b review I-1: a second landing request of one cast).
    OpenCast,
    /// The caster did not come to rest, or left its place (gate 2 again: a movement state of the
    /// same tick may have told it; [`crate::magic::rest`]).
    Interrupted,
    /// An arrow release within the archery release floor of a release of the same tick.
    ReleaseFloor,
    /// The dead caster of a self revive lives again by now (Task 31).
    Alive,
    /// A landing of the same tick stamped the cooldown first (the skill's own, or for a potion
    /// its potion lock, K164).
    Cooldown,
    /// The entry that would take the cooldown off this cast (`Fresh Mind`) is gone: a landing of the same
    /// tick spent it (review of batch 4-C, I-1).
    Spent,
    /// The MP was spent by a landing of the same tick.
    Mana,
    /// The item cannot be consumed now (a same-tick sale, destroy or move, or a landing of the same
    /// tick used the last piece).
    Item,
    /// The single target holds a buff of the landing's kind by now (Task 28: a landing of the same
    /// tick made it active; gate 8 again, before any charge).
    BuffActive,
    /// A consumable's heal over time while one runs on its target by now (K168: a landing of the
    /// same tick armed it; gate 8b again, before any charge).
    HealOverTime,
    /// Nothing the target wears misses durability by now, or an exchange holds one of the items (Phase 4
    /// Task 37: a landing of the same tick repaired it).
    NothingToRepair,
    /// A unit the landing places (a swap's target) holds `TP Block` by now: a landing of the same tick
    /// blocked it (gate 10c again, P9-308).
    TeleportBlocked,
    /// The warp to the resurrection point (`Escape`) meets the town return's reason 2 by now: damage
    /// taken or a town return earlier in the same pass (gate 9c again, P9-309; damage dealt refuses
    /// nothing, P9-150); the town return's own apply would refuse it after the charge.
    TownWindow,
    /// The caster holds its most placed actors by now: a placement of the same pass took the last place
    /// (gate 9b again, P9-309).
    LiveCap,
}

/// Whether `effects` spend an entry of `caster` that it no longer holds: the cast was planned without its
/// cooldown on the strength of that entry, so it may not land without it.
fn spends_a_gone_entry(unit: &Unit, caster: UnitRef, effects: &[crate::effect::Effect]) -> bool {
    effects.iter().any(|effect| match *effect {
        crate::effect::Effect::RemoveBuff {
            unit: holder,
            kind,
            magic,
            reason: BuffEnd::Spent,
        } if holder == caster => unit.buffs.get(kind).is_none_or(|held| held.magic != magic),
        _ => false,
    })
}

impl Instance {
    /// Apply of [`crate::effect::Effect::CastLanding`], the judge of the costs
    /// (`crate::magic::landing`, review I-1): the open cast the landing was planned with, taken here
    /// (Task 25b review I-1), the caster's life (re-review n-1), a stun or freeze of the caster
    /// (gate 3 again, K177), the caster's place (gate 2 again), the archery release floor of a release, the cooldown,
    /// the entry that takes it off (`Fresh Mind`), the MP, a single target's active buff of the landing's kind
    /// (gate 8, Task 28), a consumable's heal over time while one runs (gate 8b, K168, K170), a placed unit
    /// under `TP Block` (gate 10c, P9-308), a town return's reason 2 and the placed actors' live cap
    /// (gates 9c and 9b, P9-309) and the item are checked against the state now; one that fails
    /// answers s2c 0x20 and changes nothing. Else the item's Consume starts first (a start that fails
    /// is the same refusal), the MP is charged and the effects apply in order, the Consume's records at
    /// their place among them.
    pub(super) fn apply_landing(&mut self, landing: Landing) {
        let Landing {
            caster,
            magic,
            at,
            mana_cost,
            item,
            buff_gate,
            revives_caster,
            mut effects,
            open_cast,
            release,
        } = landing;
        // The open cast first (Task 25b review I-1): a landing takes the cast it was judged with,
        // landed or refused below, as its request closed it before; without it, nothing changes.
        if let Some(opened_at) = open_cast {
            let tolerance = self.cast_tolerance_cm();
            let Some(u) = self.unit_mut(caster) else {
                return;
            };
            let taken = u
                .combat
                .open_cast
                .take_if(|c| c.magic == magic && c.opened_at == opened_at);
            let refusal = match taken {
                None => Some(LandingRefusal::OpenCast),
                Some(cast) if cast.locked => Some(LandingRefusal::CannotAct),
                Some(cast) if cast.rest.left(u.position, tolerance) => {
                    tracing::debug!(
                        ?caster,
                        magic_id = magic.0,
                        way_cm = cast.rest.way_cm(u.position),
                        moving = u.motion.is_moving(),
                        "the caster is not at rest where it opened its cast"
                    );
                    Some(LandingRefusal::Interrupted)
                }
                Some(_) => None,
            };
            if let Some(refusal) = refusal {
                self.refuse_landing(caster, magic, refusal);
                return;
            }
        }
        let Some(unit) = self.unit(caster) else {
            return;
        };
        // A self revive (Task 31) wants its caster dead; every other landing a living one.
        let refusal = if self.alive(caster) == revives_caster {
            Some(if revives_caster {
                LandingRefusal::Alive
            } else {
                LandingRefusal::Dead
            })
        } else if unit.is_frozen(at) {
            Some(LandingRefusal::CannotAct)
        } else if self.session.content.magic.get(magic).is_some_and(|def| {
            crate::magic::gates::debuffed(unit, def, &self.session.content.magic, at).is_err()
        }) {
            // A silence, a teleport block, a blind or `Meditate` landed earlier in the same apply pass (gate 3
            // again).
            Some(LandingRefusal::CannotAct)
        } else if release && unit.combat.arrows.within_floor(at) {
            Some(LandingRefusal::ReleaseFloor)
        } else if self.session.content.magic.get(magic).map_or_else(
            || unit.combat.cooldowns.until(magic, at).is_some(),
            |def| {
                crate::magic::potion::on_cooldown(
                    &unit.combat.cooldowns,
                    def,
                    &self.session.content.magic,
                    at,
                )
            },
        ) {
            Some(LandingRefusal::Cooldown)
        } else if spends_a_gone_entry(unit, caster, &effects) {
            Some(LandingRefusal::Spent)
        } else if unit.mana < mana_cost {
            Some(LandingRefusal::Mana)
        } else if buff_gate.is_some_and(|gate| {
            self.unit(gate.target)
                .is_some_and(|u| u.buffs.refuses(gate.kind, gate.debuff))
        }) {
            Some(LandingRefusal::BuffActive)
        } else if self.heal_over_time_refused(caster, magic, &effects) {
            Some(LandingRefusal::HealOverTime)
        } else if self.repair_refused(&effects) {
            Some(LandingRefusal::NothingToRepair)
        } else if self.teleport_blocked(magic, &effects, at) {
            Some(LandingRefusal::TeleportBlocked)
        } else if self.town_return_refused(&effects, at) {
            Some(LandingRefusal::TownWindow)
        } else if self.live_cap_refused(&effects) {
            Some(LandingRefusal::LiveCap)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            self.refuse_landing(caster, magic, refusal);
            return;
        }
        // The Quiver of Eternity: the arrows were judged as ever, and stay.
        let consume = match item.filter(|item| !self.keeps_item(item)) {
            Some(item) => match self.plan_landing_item(&item) {
                Some(txn) => Some((item, txn)),
                None => {
                    self.refuse_landing(caster, magic, LandingRefusal::Item);
                    return;
                }
            },
            None => None,
        };
        // The item is taken before anything else changes, in memory only (K173 (1): no job per
        // use; the player's next item transaction on the stack or its next save writes it): a
        // refused take leaves the landing whole and unapplied.
        let started = match consume {
            Some((item, txn)) => match self.begin_kept_consume(item.player, txn, TxnNotice::Rob) {
                Some(started) => Some((item.records_at, started)),
                None => {
                    self.refuse_landing(caster, magic, LandingRefusal::Item);
                    return;
                }
            },
            None => None,
        };
        if let Some(u) = self.unit_mut(caster) {
            if mana_cost != 0 {
                u.mana = u.mana.saturating_sub(mana_cost).max(0);
            }
            if release {
                u.combat.arrows.stamp_floor(at);
            }
        }
        // Task 31: a landed cast of type 1, 2, 3 or 7 ends the caster's stealth of state 1 or 2,
        // any cast its curtain; before the effects, so that a type-9 second effect hides it again.
        self.stealth_on_cast(caster, magic);
        let rest = match &started {
            Some((records_at, _)) => effects.split_off((*records_at).min(effects.len())),
            None => Vec::new(),
        };
        for effect in effects {
            self.apply_effect(effect);
        }
        if let Some((_, started)) = started {
            self.finish_noticed_txn(started);
        }
        for effect in rest {
            self.apply_effect(effect);
        }
    }

    /// Whether the player of `item` keeps it now ([`crate::item::quiver`]).
    fn keeps_item(&self, item: &LandingItem) -> bool {
        let Ok(now) = Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return false;
        };
        self.players
            .get(item.player)
            .is_some_and(|placed| crate::item::quiver::keeps(&placed.player, item.item, now))
    }

    /// The Consume of a landing's item planned against the inventory as it is now; `None` when it
    /// cannot be paid (logged with the reason).
    fn plan_landing_item(&self, item: &LandingItem) -> Option<crate::item::ItemTxn> {
        let placed = self.players.get(item.player)?;
        let now = Timestamp::from_millisecond(self.clock.unix_millis()).ok()?;
        match cast_item(
            &placed.player,
            item.item,
            item.count,
            item.slot,
            &self.session.content.items,
            now,
        ) {
            Ok(txn) => Some(txn),
            Err(error) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    item_id = item.item.0,
                    %error,
                    "the cast's item cannot be consumed now"
                );
                None
            }
        }
    }

    /// Gate 8b at apply (K168, K170): the landing of a consumable's heal over time (the same
    /// predicate as the gate, [`crate::magic::potion::is_consumable_heal_over_time`]) whose target
    /// holds a running one by now. The target is that of its own slot, the landing's
    /// [`crate::effect::Effect::ApplyDot`], or the caster for a row too short to open one (every
    /// such row is a self cast).
    fn heal_over_time_refused(
        &self,
        caster: UnitRef,
        magic: MagicId,
        effects: &[crate::effect::Effect],
    ) -> bool {
        let content = &self.session.content.magic;
        if !content
            .get(magic)
            .is_some_and(crate::magic::potion::is_consumable_heal_over_time)
        {
            return false;
        }
        let target = effects
            .iter()
            .find_map(|effect| match effect {
                crate::effect::Effect::ApplyDot { to, slot } if slot.magic == magic => Some(*to),
                _ => None,
            })
            .unwrap_or(caster);
        self.unit(target).is_some_and(|u| {
            crate::magic::potion::heal_over_time_active(&u.combat.over_time, content)
        })
    }

    /// Whether `effects` of `magic` place a unit that holds `TP Block` at `at` (P9-308: a server teleport of a unit
    /// under the block is refused before anything is charged), or a player under a teleport punishment (kind
    /// 9, Phase 8 Task 19). A Summoning Scroll asks [`super::Instance::forbids_party_summon`] for each player it
    /// brings (Titan's Arena allows it, F20957 rule 9).
    fn teleport_blocked(
        &self,
        magic: MagicId,
        effects: &[crate::effect::Effect],
        at: Instant,
    ) -> bool {
        let is_party_summon = self
            .session
            .content
            .magic
            .get(magic)
            .is_some_and(crate::magic::type8::is_party_summon);
        let blocked = |unit: UnitRef| {
            let punished = match unit {
                UnitRef::Player(id) if is_party_summon => self.forbids_party_summon(id),
                UnitRef::Player(id) => {
                    self.forbids_action(id, crate::punished_action::PunishedAction::Teleport)
                }
                _ => false,
            };
            punished
                || self
                    .unit(unit)
                    .is_some_and(|u| u.holds_buff(BuffType::NO_TELEPORT, at))
        };
        effects.iter().any(|effect| match *effect {
            crate::effect::Effect::PlacePlayer { player, .. } => blocked(UnitRef::Player(player)),
            crate::effect::Effect::PlaceNpc { npc, .. } => blocked(UnitRef::Npc(npc)),
            _ => false,
        })
    }

    /// Whether `effects` hold a town return (`Escape`, [`crate::effect::Effect::TownReturn`]) that the town
    /// return's reason 2 refuses at `at` (damage taken or a return; damage dealt refuses nothing, P9-150):
    /// the check its apply makes (`tick::movement`), made here before anything is charged (P9-309). A
    /// stun, a freeze and `TP Block` of this pass are gate 3's.
    fn town_return_refused(&self, effects: &[crate::effect::Effect], at: Instant) -> bool {
        let window = crate::teleport::town::combat_window(&self.session.content);
        effects.iter().any(|effect| match *effect {
            crate::effect::Effect::TownReturn {
                unit: UnitRef::Player(id),
                ..
            } => self.players.get(id).is_some_and(|placed| {
                crate::teleport::town::reason_two_left(placed, window, at).is_some()
            }),
            _ => false,
        })
    }

    /// Whether `effects` place an actor of an owner at its live cap by now (P9-309: a placement of the
    /// same pass took the last place; [`crate::magic::type18::PLACED_ACTOR_MAX_LIVE_PER_CASTER`]).
    fn live_cap_refused(&self, effects: &[crate::effect::Effect]) -> bool {
        effects.iter().any(|effect| match *effect {
            crate::effect::Effect::PlaceSkillActor { owner, .. } => {
                !self.skill_actors.has_room(owner)
            }
            _ => false,
        })
    }

    /// Whether `effects` hold a repair of worn items that would change nothing now.
    fn repair_refused(&self, effects: &[crate::effect::Effect]) -> bool {
        effects.iter().any(|effect| match *effect {
            crate::effect::Effect::RepairWorn { player, percent } => {
                self.plan_worn_repair(player, percent).is_none()
            }
            _ => false,
        })
    }

    /// The apply-time judge refused a landing: s2c 0x20 to a player caster; nothing changed.
    fn refuse_landing(&mut self, caster: UnitRef, magic: MagicId, refusal: LandingRefusal) {
        tracing::debug!(
            ?caster,
            magic_id = magic.0,
            ?refusal,
            "cast landing refused at apply; nothing changed"
        );
        if let UnitRef::Player(id) = caster {
            let line = self
                .players
                .get(id)
                .filter(|_| matches!(refusal, LandingRefusal::BuffActive))
                .map(|placed| placed.player.buff_active_line());
            if let Some(line) = line {
                self.queue_tcp(id, ro_protocol::TcpMessage::WriteLogFromServer(line));
            }
            self.queue_tcp(
                id,
                records::cast_result(magic, Some(SkillFailedType::UnknowFailed)),
            );
        }
    }

    /// Apply of [`Effect::EchoSkillLockRemoval`](crate::effect::Effect::EchoSkillLockRemoval): s2c
    /// 0x16 of the player to itself and every player that sees it.
    pub(super) fn echo_skill_lock_removal(&mut self, id: PlayerId, skill_id: u32) {
        let Some(actor) = self.players.get(id).map(|p| p.player.actor_id) else {
            return;
        };
        let now = self.tick_at;
        let released = i32::try_from(skill_id).ok().map(MagicId);
        let open = self
            .players
            .get_mut(id)
            .and_then(|p| p.player.unit.combat.open_cast.as_mut());
        // A release of a skill is told once, and only while its cast is open (judged again here: a
        // second release or the landing of the same tick may have come first; review M-7).
        match open {
            Some(cast) if released == Some(cast.magic) && cast.released_at.is_none() => {
                cast.released_at = Some(now);
            }
            _ if skill_id == 0 => {}
            _ => return,
        }
        let msg = records::skill_lock_removed(actor, skill_id);
        self.queue_tcp(id, msg.clone());
        // A release that names no skill says nothing new to the players around: a limited pace.
        if skill_id == 0
            && !self
                .players
                .get_mut(id)
                .is_some_and(|placed| placed.repeated_flags.admit(now))
        {
            return;
        }
        for viewer in self.observers_of(UnitRef::Player(id)) {
            self.queue_tcp(viewer, msg.clone());
        }
    }

    /// `CastAnchorToleranceCm`.
    pub(super) fn cast_tolerance_cm(&self) -> f32 {
        MagicSettings::from_mechanics(&self.session.content.mechanics).anchor_tolerance_cm
    }

    /// Writes the open-cast timeout at `info`, at most once per [`CAST_TIMEOUT_LOG_INTERVAL`] (the
    /// line carries the timeouts the interval skipped). At `debug` where the client is known to send
    /// no landing: it gave the cast up (c2s 0x16), or the shot never left the bow (the target died).
    pub(super) fn log_cast_timeout(&mut self, unit: UnitRef, cast: &OpenCast) {
        let now = self.tick_at;
        let magic = cast.magic;
        let arrow = self
            .session
            .content
            .magic
            .get(magic)
            .is_some_and(|def| def.base.first_effect_type == TYPE_ARROW);
        let given_up = cast.released_at.is_some();
        if given_up || arrow {
            tracing::debug!(
                ?unit,
                magic_id = magic.0,
                given_up,
                arrow,
                "open cast closed without a landing"
            );
            return;
        }
        let log = &mut self.cast_timeout_log;
        if log
            .logged_at
            .is_some_and(|last| now.saturating_duration_since(last) < CAST_TIMEOUT_LOG_INTERVAL)
        {
            log.suppressed = log.suppressed.saturating_add(1);
            return;
        }
        log.logged_at = Some(now);
        let suppressed = std::mem::take(&mut log.suppressed);
        let cast_time = self
            .session
            .content
            .magic
            .get(magic)
            .map(|def| def.base.cast_time.0);
        tracing::info!(
            ?unit,
            magic_id = magic.0,
            cast_time,
            suppressed,
            "open cast timed out: its landing request never came (a cast bar the client may not \
             run: CastBarFromCastTime)"
        );
    }
}
