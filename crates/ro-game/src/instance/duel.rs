//! Duels in the instance (Phase 7 Task 19, [`crate::duel`]): the requests of the inbound seam, what a tick
//! finds due, and the ends a hit, a death or a leave decides. Everything here runs in the apply phase
//! (R-ARCH-2).
//!
//! **One end per duel.** Every end goes through [`Instance::end_duel`] with what the book gave out, and the
//! book gives an end out once: of two hits that land in one tick the first in the apply order decides, and
//! the second finds the two apart.

use ro_protocol::enums::DualWinnerMode;
use ro_protocol::ue::ObjectRef;

use super::{Instance, InstancePlayer};
use crate::buff::BuffEnd;
use crate::duel::wire::{DuelCall, WindowState};
use crate::duel::{
    Asked, DuelDue, DuelPhase, DuelRefusal, DuelRpc, DuelRules, DuelTie, Duellist, Ended,
    NO_STAKE_SLOT, Place, Relation, check, relation, zone_refuses,
};
use crate::effect::Effect;
use crate::item::ItemCall;
use crate::magic::OverTimeKind;
use crate::unit::{PlayerId, UnitRef};

/// Whether something else holds `placed`: dead, a trade, a stall, gathering, a transfer, its own leave.
fn taken(placed: &InstancePlayer) -> bool {
    let player = &placed.player;
    player.is_dead()
        || player.trading()
        || player.is_occupied()
        || placed.transfer_pending()
        || placed.is_leaving()
        || placed.is_registered
        || placed.is_in_pool
}

impl Instance {
    /// The numbers of a duel.
    fn duel_rules(&self) -> DuelRules {
        DuelRules::of(&self.session.content.event_settings)
    }

    /// Apply phase: one duel request of the player `id` (the inbound seam).
    pub(super) fn on_duel_rpc(&mut self, id: PlayerId, rpc: DuelRpc) {
        match rpc {
            DuelRpc::Ask { target } => {
                let asked = target.as_ref().and_then(|pawn| self.player_of_pawn(pawn));
                self.duel_ask(id, asked);
            }
            DuelRpc::Accept { asker } => {
                let asker = asker.as_ref().and_then(|pawn| self.player_of_pawn(pawn));
                self.duel_accept(id, asker);
            }
            DuelRpc::Stake { slot, gold } => self.duel_stake(id, slot, gold),
            DuelRpc::Ready => self.duel_ready(id),
            DuelRpc::Cancel => {
                if let Some(sides) = self.duels.close_window(id) {
                    self.duel_window_closed(sides);
                }
            }
        }
    }

    /// A duel request of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn duel_rpc(&mut self, id: PlayerId, rpc: DuelRpc) {
        self.on_duel_rpc(id, rpc);
    }

    /// What the duels say about harm between `a` and `b` ([`relation`]).
    pub(super) fn duel_relation(&self, a: UnitRef, b: UnitRef) -> Relation {
        match (self.unit(a), self.unit(b)) {
            (Some(ua), Some(ub)) => relation((a, ua), (b, ub)),
            _ => Relation::Unbound,
        }
    }

    /// `player` as the checks read it.
    fn duellist(&self, id: PlayerId, rules: &DuelRules) -> Option<Duellist> {
        let placed = self.players.get(id)?;
        let player = &placed.player;
        let combat = &player.unit.combat;
        let fought = [combat.last_damage_taken_at, combat.last_damage_dealt_at]
            .into_iter()
            .flatten()
            .any(|at| self.tick_at.saturating_duration_since(at) < rules.calm);
        Some(Duellist {
            position: player.unit.position,
            health: player.unit.health,
            taken: taken(placed),
            duelling: self.duels.is_busy(id),
            fighting: fought || !player.can_be_attacked(),
        })
    }

    /// Whether `id` and `other` may duel here now; `window`: they stand in their stake window, so being
    /// in one is no refusal.
    fn duel_check(&self, id: PlayerId, other: PlayerId, window: bool) -> Result<(), DuelRefusal> {
        let rules = self.duel_rules();
        let zone = self.session.content.zones.definition(self.def.zone);
        // A zone without a row refuses, as its unknown rules would.
        match zone.map(zone_refuses) {
            Some(None) => {}
            Some(Some(why)) => return Err(why),
            None => return Err(DuelRefusal::PvpDualDisabledZone),
        }
        let (Some(a), Some(b)) = (self.duellist(id, &rules), self.duellist(other, &rules)) else {
            return Err(DuelRefusal::PvpDualShopOrDeadError);
        };
        let seen = |d: Duellist| Duellist {
            duelling: d.duelling && !window,
            ..d
        };
        check(&seen(a), &seen(b), &rules)
    }

    /// `ServerCommandModeIsAgree`: `id` asks `asked`.
    fn duel_ask(&mut self, id: PlayerId, asked: Option<PlayerId>) {
        // A hidden player is not there for the asker, as in a trade request.
        let asked = asked.filter(|asked| *asked != id).filter(|asked| {
            match (self.players.get(id), self.players.get(*asked)) {
                (Some(a), Some(b)) => !b.player.unit.hidden_from(&a.player.unit),
                _ => false,
            }
        });
        let Some(asked) = asked else {
            self.duel_refuse(id, DuelRefusal::PvpDualShopOrDeadError);
            return;
        };
        let (Some(own), Some(_)) = (self.pawn_ref(id), self.pawn_ref(asked)) else {
            self.duel_refuse(id, DuelRefusal::PvpDualStateError);
            return;
        };
        let now = self.tick_at;
        let rules = self.duel_rules();
        let outcome = self
            .duel_check(id, asked, false)
            .and_then(|()| self.duels.ask(id, asked, now, &rules));
        match outcome {
            Err(why) => self.duel_refuse(id, why),
            Ok(Asked::Answer) => self.duel_accept(id, Some(asked)),
            Ok(Asked::Question) => {
                if let Some(placed) = self.players.get(id) {
                    let call = placed.player.duel_question(own);
                    self.duel_call(asked, call);
                }
            }
        }
    }

    /// `ServerCommandModeAccept`: `id` accepts the question of `asker`; both stake windows open.
    fn duel_accept(&mut self, id: PlayerId, asker: Option<PlayerId>) {
        // An answer to a question that ended: "Please start duel mode again."
        let Some(asker) = asker.filter(|asker| self.duels.has_asked(*asker, id)) else {
            self.duel_refuse(id, DuelRefusal::PvpDualStateError);
            return;
        };
        if let Err(why) = self.duel_check(asker, id, false) {
            self.duel_refuse(id, why);
            return;
        }
        let (Some(own), Some(other)) = (self.pawn_ref(id), self.pawn_ref(asker)) else {
            self.duel_refuse(id, DuelRefusal::PvpDualStateError);
            return;
        };
        if !self.duels.accept(id, asker) {
            return;
        }
        self.duel_call(id, DuelCall::window(other));
        self.duel_call(asker, DuelCall::window(own));
    }

    /// `ServerCommandModePvpTradeOkey`: `id` confirms its stake. Only the empty one is taken until the
    /// stake is built (question U5).
    fn duel_stake(&mut self, id: PlayerId, slot: i32, gold: i64) {
        if gold != 0 {
            self.duel_refuse(id, DuelRefusal::PvpDualGoldError);
            return;
        }
        if slot != NO_STAKE_SLOT {
            self.duel_refuse(id, DuelRefusal::PvpDualItemError);
            return;
        }
        let Some(step) = self.duels.place(id) else {
            tracing::debug!(?id, "duel stake out of place: ignored");
            return;
        };
        self.duel_call(id, DuelCall::state(WindowState::OwnStake));
        // The stake as the partner's window shows it, before its step (the order is `guessed`, P9 G11,
        // `docs/phase-8/guessed-values.md`). Only the empty stake is taken yet, so it carries no item.
        self.duel_call(step.partner, DuelCall::partner_stake(None, gold));
        self.duel_call(step.partner, DuelCall::state(WindowState::PartnerStake));
        if step.both {
            for player in [id, step.partner] {
                self.duel_call(player, DuelCall::state(WindowState::ReadyStep));
            }
        }
    }

    /// `ServerCommandModePvpTradeReady`: `id` is ready; with both, the duel starts if the two still may.
    fn duel_ready(&mut self, id: PlayerId) {
        let Some(step) = self.duels.ready(id) else {
            tracing::debug!(?id, "duel ready out of place: ignored");
            return;
        };
        self.duel_call(id, DuelCall::state(WindowState::OwnReady));
        self.duel_call(step.partner, DuelCall::state(WindowState::PartnerReady));
        if step.both {
            self.duel_start(id, step.partner);
        }
    }

    /// The duel of `a` and `b`, both ready, starts: the windows close, the ring is drawn between them.
    fn duel_start(&mut self, a: PlayerId, b: PlayerId) {
        let places = (self.players.get(a), self.players.get(b));
        let pawns = (self.pawn_ref(a), self.pawn_ref(b));
        let ((Some(pa), Some(pb)), (Some(pawn_a), Some(pawn_b))) = (places, pawns) else {
            return;
        };
        let centre = pa.player.unit.position.midpoint(pb.player.unit.position);
        let refused = self.duel_check(a, b, true);
        if let Err(why) = refused {
            for player in [a, b] {
                self.duel_refuse(player, why);
            }
            if let Some(sides) = self.duels.close_window(a) {
                self.duel_window_closed(sides);
            }
            return;
        }
        if self.duels.start(a, centre, self.tick_at).is_none() {
            return;
        }
        tracing::info!(?a, ?b, "duel started");
        for (player, opponent, pawn) in [(a, b, pawn_b), (b, a, pawn_a)] {
            // A duel is fought on foot (guessed).
            self.apply_effect(Effect::SetMount {
                player,
                mount: None,
            });
            self.tie(player, opponent, DuelPhase::Countdown);
            // The start does not close the window of the client.
            self.duel_call(player, DuelCall::WindowClosed);
            self.duel_call(player, DuelCall::started(pawn, centre));
        }
    }

    /// Apply phase, once a tick: what of the duels is due.
    pub(super) fn duel_pass(&mut self) {
        let rules = self.duel_rules();
        let players = &self.players;
        let due = self.duels.sweep(self.tick_at, &rules, |id| {
            players.get(id).map(|placed| Place {
                position: placed.player.unit.position,
                able: !taken(placed),
            })
        });
        for due in due {
            match due {
                DuelDue::WindowClosed(sides) => self.duel_window_closed(sides),
                DuelDue::Fight([a, b]) => {
                    self.tie(a, b, DuelPhase::Fight);
                    self.tie(b, a, DuelPhase::Fight);
                }
                DuelDue::Over(ended) => self.end_duel(&ended, None),
                DuelDue::TruceOver(player) => {
                    if let Some(placed) = self.players.get_mut(player) {
                        placed.player.unit.combat.duel = None;
                    }
                }
            }
        }
    }

    /// `loser` lost its running duel, if it has one.
    pub(super) fn duel_lost(&mut self, loser: PlayerId, mode: DualWinnerMode) {
        if let Some(ended) = self.duels.lose(loser, mode, self.tick_at) {
            self.end_duel(&ended, None);
        }
    }

    /// `id` dies, of something else than its opponent: a running duel is lost, a stake window closes.
    pub(super) fn duel_on_death(&mut self, id: PlayerId) {
        self.duel_lost(id, DualWinnerMode::Hp);
        if let Some(sides) = self.duels.close_window(id) {
            self.duel_window_closed(sides);
        }
    }

    /// `id` leaves the instance (a logout, a lost connection, another zone or channel): a running duel is
    /// lost. Called while it is still here.
    pub(super) fn duel_left(&mut self, id: PlayerId) {
        if let Some(ended) = self.duels.lose(id, DualWinnerMode::Logout, self.tick_at) {
            self.end_duel(&ended, Some(id));
        }
        if let Some(sides) = self.duels.forget(id) {
            self.duel_window_closed(sides);
        }
    }

    /// The end of a running duel: the two are kept apart for the truce, what each still has on the other
    /// goes, and both and everybody who sees the winner are told. `left`: the player that leaves now.
    fn end_duel(&mut self, ended: &Ended, left: Option<PlayerId>) {
        tracing::info!(
            result = ?ended.result,
            mode = ?ended.mode,
            sides = ?ended.sides,
            "duel ended"
        );
        let [a, b] = ended.sides;
        for (player, opponent) in [(a, b), (b, a)] {
            self.tie(player, opponent, DuelPhase::Truce);
            self.drop_harm_of(player, UnitRef::Player(opponent));
            self.duel_call(player, DuelCall::Stopped);
        }
        let (Some((winner, loser)), Some(mode)) = (ended.result, ended.mode) else {
            return;
        };
        let Some(won) = self.pawn_ref(winner) else {
            return;
        };
        let lost: Option<ObjectRef> = if left == Some(loser) {
            None
        } else {
            self.pawn_ref(loser)
        };
        self.duel_call(
            winner,
            DuelCall::result(None, won.clone(), lost.clone(), mode),
        );
        for viewer in self.observers_of(UnitRef::Player(winner)) {
            if viewer != winner {
                self.duel_call(
                    viewer,
                    DuelCall::result(Some(winner), won.clone(), lost.clone(), mode),
                );
            }
        }
    }

    /// Takes the damage over time and the debuffs of `by` off `player`: they were part of the duel, and
    /// the loser at 1 HP would die of them after the truce.
    fn drop_harm_of(&mut self, player: PlayerId, by: UnitRef) {
        let unit = UnitRef::Player(player);
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        u.combat
            .over_time
            .retain(|slot| !(slot.owner == by && slot.kind == OverTimeKind::Damage));
        let debuffs: Vec<_> = u
            .buffs
            .iter()
            .filter(|buff| buff.debuff && buff.caster == by)
            .map(|buff| (buff.kind, buff.magic))
            .collect();
        for (kind, magic) in debuffs {
            self.remove_buff(unit, kind, magic, BuffEnd::Cured);
        }
    }

    /// Writes the tie of `player` to `opponent`.
    fn tie(&mut self, player: PlayerId, opponent: PlayerId, phase: DuelPhase) {
        if let Some(placed) = self.players.get_mut(player) {
            placed.player.unit.combat.duel = Some(DuelTie { opponent, phase });
        }
    }

    /// The stake windows of `sides` close.
    fn duel_window_closed(&mut self, sides: [PlayerId; 2]) {
        for player in sides {
            self.duel_call(player, DuelCall::WindowClosed);
        }
    }

    /// Tells `player` why its request was refused.
    fn duel_refuse(&mut self, player: PlayerId, why: DuelRefusal) {
        tracing::debug!(?player, ?why, "duel request refused");
        self.duel_call(player, DuelCall::refused(why));
    }

    /// Queues a duel record for `player`.
    fn duel_call(&mut self, player: PlayerId, call: DuelCall) {
        self.queue_item_call(player, ItemCall::Duel(Box::new(call)));
    }
}
