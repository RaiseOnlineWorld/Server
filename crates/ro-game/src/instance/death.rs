//! The apply side of death and revive (plan Phase 3 Task 26, [`crate::death`]): written in the apply
//! phase only (R-ARCH-2).
//!
//! - [`Instance::kill_player`]: the player's death (the latch, the state, the pawn's `DeathNotify`,
//!   the experience loss of K142, the PvP reward).
//! - [`Instance::npc_death_notify`]: `NPC_C.DeathNotify` on every connection that holds the dead
//!   monster's channel.
//! - [`Instance::kill_credit`]: the reward funnel of a monster's body life, once.
//! - [`Instance::revive_in_town`] and the revive RPCs ([`Instance::on_revive_rpc`]).

use std::time::Instant;

use ro_content::{CountKey, Nation};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EExpChangeProcessTye, PlayerResHpType};
use ro_util::{Exp, NpcId};

use super::Instance;
use crate::death::pvp::{KillStreak, PvpLoyalty, party_share};
use crate::death::revive::{ReviveRpc, town_spot};
use crate::death::{Credited, DeathCall, DeathRecord, exp_loss};
use crate::effect::Effect;
use crate::event::module::Fallen;
use crate::npc::NpcKey;
use crate::player::Player;
use crate::punished_action::PunishedAction;
use crate::teleport::{TeleportKind, teleport_within_zone, town};
use crate::unit::{Life, PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

impl Instance {
    /// Apply of [`Effect::Kill`] for a player: the death of a living player (a second kill of a dead
    /// one does nothing).
    pub(super) fn kill_player(&mut self, id: PlayerId, killer: Option<UnitRef>) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if matches!(placed.player.unit.life, Life::Dead { .. }) {
            tracing::debug!(
                character_id = placed.player.character.0,
                "kill of a dead player: nothing"
            );
            return;
        }
        // Task 28: a death ends every skill's buff and debuff and the freeze (observed: the dead Priest's
        // five buffs ended in its death frame, each with s2c 0x13/0x02 and 0x11;
        // `official-session-mining.md` §9); the buffs of consumed items run on (K323, guessed; settled by
        // K352 (2)).
        self.buffs_on_death(UnitRef::Player(id));
        // Phase 4 Task 13: a death ends the mount (guessed); the pet stays (observed).
        self.mount_down(id);
        // Phase 7 Task 19: a death in the middle of a duel loses it, or closes its stake window.
        self.duel_on_death(id);
        let killer = killer.filter(|k| *k != UnitRef::Player(id));
        let killed_by_player = matches!(killer, Some(UnitRef::Player(_)));
        // What a death costs in the room of an event (K229 (2), plan decision D8).
        let cost = self.event_rules().death;
        // K354 (2): a death inside a dungeon's run loses no experience, whatever opened the room.
        let lost_exp = if cost.takes_experience && !self.in_dungeon_run() {
            self.death_loss(id, killed_by_player)
        } else {
            Exp(0)
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.unit.life = Life::Dead { since: now };
        player.unit.health = 0;
        // A stamp ends with the life it was made in (register row).
        player.unit.combat.low_hp.end_life();
        player.unit.reset_motion();
        let stance = player.activity.posture;
        crate::posture::write(player, PlayerResHpType::PlayerUserDead);
        placed.death = Some(DeathRecord {
            since: now,
            killer,
            lost_exp,
        });
        // An offer of an earlier death never answers this one (Task 31 fix round 2).
        placed.revive_offer = None;
        let character = player.character;
        let notify = player.death_notify();
        tracing::info!(
            character_id = character.0,
            ?killer,
            lost_exp = lost_exp.0,
            "player died"
        );
        self.stance_changed(id, stance);
        // `DeathNotify` is a NetMulticast: the owner's connection and every connection that holds
        // the pawn's channel.
        self.queue_death_call(id, DeathCall::OwnDeath(notify.clone()));
        let others: Vec<PlayerId> = self.players.keys().filter(|p| *p != id).collect();
        for other in others {
            self.queue_death_call(other, DeathCall::RemoteDeath(id, notify.clone()));
        }
        if lost_exp.0 > 0 {
            // The reason labels Task 27's log only: the records carry the amounts (guessed).
            let reason = match killer {
                Some(UnitRef::Npc(_)) => EExpChangeProcessTye::Monster,
                _ => EExpChangeProcessTye::None,
            };
            self.apply_effect(Effect::LoseExp {
                player: id,
                amount: lost_exp,
                reason,
            });
        }
        if let Some(UnitRef::Player(attacker)) = killer {
            self.kill_passive(UnitRef::Player(attacker));
            self.death_notices(attacker, id);
            if cost.pays_battle_points && self.pvp_reward(attacker, id) {
                self.quest_credit_of_player(attacker, id);
            }
            self.anger_rises(id);
        }
        let by = match killer {
            Some(UnitRef::Player(attacker)) => self.players.get(attacker).map(|p| p.character()),
            _ => None,
        };
        self.events.note_death(Fallen::Player(character), by);
        // A death on the Titan's Arena map costs a death right (K394, the official rules).
        self.five_clan_player_died(character);
    }

    /// The anger gauge of `victim`, killed by a player (Phase 7 Task 20, [`crate::combat::anger`]).
    fn anger_rises(&mut self, victim: PlayerId) {
        let feeds = self
            .session
            .content
            .zones
            .definition(self.def.zone)
            .is_some_and(crate::combat::anger::feeds);
        if !feeds {
            return;
        }
        let Some(placed) = self.players.get_mut(victim) else {
            return;
        };
        let gauge = &mut placed.player.unit.combat.anger;
        if gauge.rise() {
            let call = DeathCall::AngerGauge(gauge.record());
            self.queue_death_call(victim, call);
        }
    }

    /// The `ClinetNativeDeatNotice` of `victim`'s death by `attacker` to every player of the
    /// instance, each on its own pawn (the 14 notices of D6A-V reached a player who was neither
    /// side; that every player of the instance gets one is guessed, registered).
    fn death_notices(&mut self, attacker: PlayerId, victim: PlayerId) {
        let (Some(dead), Some(killer)) = (self.players.get(victim), self.players.get(attacker))
        else {
            return;
        };
        let notice = dead.player.death_notice(&killer.player);
        let everyone: Vec<PlayerId> = self.players.keys().collect();
        for player in everyone {
            self.queue_death_call(player, DeathCall::Notice(Box::new(notice.clone())));
        }
    }

    /// The experience the death of player `id` takes (K142, [`exp_loss`]), bounded by what it holds.
    fn death_loss(&self, id: PlayerId, killed_by_player: bool) -> Exp {
        let Some(placed) = self.players.get(id) else {
            return Exp(0);
        };
        let player = &placed.player;
        let mechanics = &self.session.content.mechanics;
        let cap = mechanics.count(CountKey::LevelCap);
        let Some(maximum) =
            self.session
                .content
                .levels
                .maximum_experience(player.level, player.awake_level, cap)
        else {
            tracing::warn!(
                character_id = player.character.0,
                level = player.level,
                awake_level = player.awake_level,
                "no level maximum for the death loss: nothing lost"
            );
            return Exp(0);
        };
        let level = u8::try_from(player.level.max(0)).unwrap_or(u8::MAX);
        let loss = exp_loss::loss(
            level,
            maximum,
            player
                .premiums
                .modifiers(&self.session.content.premiums)
                .experience_restore_percent(),
            killed_by_player,
            mechanics,
        );
        exp_loss::bounded(loss, player.exp)
    }

    /// Who shares the PvP kill of `attacker` (WP-5.5, K413 (6): the whole party, whatever the distance): the killer
    /// first, then the living members of its party in this instance, as KO pays every live member. A member in
    /// another instance or zone is not paid from here (ours, guessed).
    fn kill_sharers(&self, attacker: PlayerId) -> Vec<PlayerId> {
        let Some(killer) = self.players.get(attacker) else {
            return Vec::new();
        };
        let mut sharers = vec![attacker];
        for id in self.party_members_here(killer.player.character) {
            if id != attacker
                && self
                    .players
                    .get(id)
                    .is_some_and(|member| !member.player.is_dead())
            {
                sharers.push(id);
            }
        }
        sharers
    }

    /// The PvP reward of `attacker`'s kill of `victim` ([`crate::death::pvp`]): the streak, the
    /// limit, then the zone's loyalty to both sides with `SendClinetLoyaltyChange`. `false` when the
    /// limit refused the kill: then it counts for nothing (Phase 5 Task 10: for no quest either).
    fn pvp_reward(&mut self, attacker: PlayerId, victim: PlayerId) -> bool {
        let limit = self
            .session
            .content
            .mechanics
            .count(CountKey::SameVictimKillLimit);
        let loyalty = self
            .session
            .content
            .zones
            .definition(self.def.zone)
            .map(PvpLoyalty::of);
        let Some(victim_character) = self.players.get(victim).map(|p| p.player.character) else {
            return false;
        };
        // Phase 8 Task 19: a punishment of battle points (kind 19, or 24) gives the killer none; the victim's
        // loss stands (guessed). A gain is no request, so no line is told.
        let earns_no_points = self.forbids_action(attacker, PunishedAction::EarnBattlePoints);
        let Some(placed) = self.players.get_mut(attacker) else {
            return false;
        };
        let streak = KillStreak::after(placed.kill_streak, victim_character);
        placed.kill_streak = Some(streak);
        if !streak.rewarded(limit) {
            // The body's text goes to the attacker; its carrier is not known (R-PROTO-1, G-P3-93).
            tracing::info!(
                character_id = placed.player.character.0,
                victim = victim_character.0,
                kills = streak.count,
                limit,
                "no kill reward: the limit of killing the same enemy"
            );
            return false;
        }
        let Some(loyalty) = loyalty else {
            // The Kill Coin of the lucky draw (PN 10.0.6): a rewarded kill of the other nation in Death Valley.
            self.kill_coin(attacker, victim);
            return true;
        };
        // WP-5.5, K413 (6): the killer's whole party shares the kill; alone, the killer has it all.
        let sharers = self.kill_sharers(attacker);
        let zone_points = if sharers.len() > 1 {
            party_share(loyalty.killer, sharers.len())
        } else {
            loyalty.killer
        };
        let mut changes = Vec::with_capacity(sharers.len().saturating_add(1));
        let mut gained = 0;
        for id in sharers {
            // Each one's own bonuses, on a kill the zone rewards ([`crate::gain`]).
            let earns = if id == attacker {
                !earns_no_points
            } else {
                !self.forbids_action(id, PunishedAction::EarnBattlePoints)
            };
            let points = match self.players.get(id) {
                Some(placed) if earns => placed
                    .player
                    .kill_battle_points(zone_points, &self.session.content),
                _ => 0,
            };
            if id == attacker {
                gained = points;
            }
            changes.push((id, points));
        }
        changes.push((victim, loyalty.victim));
        for (id, delta) in changes {
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            if placed.player.change_loyalty(delta, loyalty.monthly) {
                let call = DeathCall::LoyaltyChange(placed.player.loyalty_change());
                self.queue_death_call(id, call);
            }
        }
        self.rank_kill(attacker, victim, gained);
        if loyalty.killer > 0
            && let Some(at) = self.players.get(victim).map(|p| p.player.unit.position)
        {
            self.action_points_of_player(attacker, at);
        }
        // The Kill Coin of the lucky draw (PN 10.0.6): a rewarded kill of the other nation in Death Valley.
        self.kill_coin(attacker, victim);
        true
    }

    /// `NPC_C.DeathNotify` of the monster `key` on every connection that holds its channel (the
    /// multicast; a connection without the channel writes nothing).
    pub(super) fn npc_death_notify(&mut self, key: NpcKey) {
        let Some(notify) = self.npcs.get(key).map(crate::npc::Npc::death_notify) else {
            return;
        };
        let players: Vec<PlayerId> = self.players.keys().collect();
        for player in players {
            self.queue_death_call(player, DeathCall::NpcDeath(key, notify.clone()));
        }
    }

    /// Apply of [`Effect::KillCredit`]: the reward funnel of the dead monster `key`, once per body
    /// life ([`Credited`]), in the order experience (Task 27), loyalty, loot (Task 30), quests, the
    /// `on_unit_killed` hook (spec §8; `guessed (HDKO)` `CombatReward.cpp:100-110`). The damage
    /// ledger stays until the respawn, so every stage can read it.
    pub(super) fn kill_credit(&mut self, key: NpcKey, template: NpcId, owner: Option<PlayerId>) {
        let at = self.tick_at;
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if npc.is_alive() || npc.credited.is_some() {
            tracing::debug!(npc = ?key, "kill credit of a living or credited body: nothing");
            return;
        }
        npc.credited = Some(Credited { owner, at });
        tracing::debug!(
            npc = ?key,
            npc_id = template.0,
            ?owner,
            "kill credit"
        );
        // Experience (Task 27, [`crate::progression::exp`]): one `GainExp` per eligible damager.
        self.kill_credit_experience(key, template);
        // A monster's loyalty: no record shows a kill giving it (G-P3-106).
        tracing::debug!(npc = ?key, "unwired: the loyalty of the kill credit (G-P3-106)");
        // Loot (Task 30, [`crate::loot`]): the loot of the body life, rolled once at the death,
        // after the experience.
        self.drop_loot(key, template, owner);
        // The point of a dungeon's monster, or the end of its run (Phase 7 Task 11a).
        self.dungeon_kill(key);
        // The action points of a listed boss (Phase 6 Task 18, K324); an ordinary monster gives none.
        self.action_points_of_monster(key, template, owner);
        // The quests (Phase 5 Task 10, `quest_kill.rs`): the owner's or every damager's, and their parties'.
        self.quest_credit_of_monster(key, template, owner);
        // The general hook of spec 8 belongs to Phase 7's EventModule (Task 6); the quest kills above are
        // credited already.
        tracing::debug!(
            npc = ?key,
            "the quest kills are credited; the general on_unit_killed hook (spec 8) is Phase 7's EventModule"
        );
    }

    /// Apply phase: a revive RPC of player `id` ([`ReviveRpc`]).
    pub(super) fn on_revive_rpc(&mut self, id: PlayerId, rpc: ReviveRpc, now: Instant) {
        let character = self.players.get(id).map(|p| p.player.character.0);
        match rpc {
            ReviveRpc::Regene => self.apply_effect(Effect::Revive {
                player: id,
                at: now,
            }),
            // Observed: the client's signal after `RespawnClient`, answered with nothing.
            ReviveRpc::ReviveReady => tracing::debug!(
                character_id = character,
                "the client is ready after the revive (no answer)"
            ),
            // The click-to-move of a player that sits or fishes (Phase 4 Task 23, G-P3-92): its server Blueprint
            // sets the stance to standing and sends no state flag.
            ReviveRpc::QuickStand => {
                let stood = self.stand_up(id);
                tracing::debug!(character_id = character, stood, "quick stand up");
            }
            // The accept of a revive offer (Task 31 fix round 2, `crate::death::skill_revive`).
            ReviveRpc::SkillReviveAnswer { accept } => self.answer_revive(id, accept),
        }
    }

    /// Apply of [`Effect::Revive`]: the town revive of a dead player ([`crate::death::revive`]).
    pub(super) fn revive_in_town(&mut self, id: PlayerId, at: Instant) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if !placed.player.is_dead() {
            tracing::debug!(
                character_id = character.0,
                "revive request of a living player"
            );
            self.record_client_violation(
                id,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "revive request of a living player",
            );
            return;
        }
        // In a room with two teams the team's side, where the room placed it, not the player's nation: teams
        // mix nations outside the nation wars (P9-482).
        let side = revive_side(&placed.player);
        // In Titan's Arena a fighter falls back to its own clan's base (the official rules); in Inferno Temple a member
        // comes back past its team's last clear room (F 18698).
        let points = self
            .five_clan_revive_points(&placed.player)
            .or_else(|| self.temple_revive_points(&placed.player))
            .unwrap_or_else(|| town::points_of_side(self, &placed.player, side));
        let blink = self
            .session
            .content
            .zones
            .definition(self.def.zone)
            .is_some_and(|zone| zone.is_blink_enabled);
        let content = std::sync::Arc::clone(&self.session.content);
        let level = self.player_level().map(str::to_owned);
        let spot = town_spot(
            &points,
            &content.ground,
            level.as_deref(),
            self.nav.as_ref(),
            &mut self.rng,
        );
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.unit.life = Life::Alive;
        player.unit.health = player.unit.max_health;
        crate::posture::write(player, PlayerResHpType::PlayerUserStanding);
        placed.death = None;
        // A pending skill revive offer goes with the town revive (Task 31 fix round 2).
        placed.revive_offer = None;
        let hp = player.health_update();
        let blinked = player.restart_spawn_protection(blink, at);
        tracing::info!(character_id = character.0, "player revived in town");
        self.queue_death_call(id, DeathCall::Respawn);
        match hp {
            Ok(update) => self.queue_tcp(id, TcpMessage::PartyMemberHpUpdate(update)),
            Err(error) => tracing::error!(%error, "own hp record could not be written"),
        }
        if let Some(delta) = blinked {
            self.queue_tcp(id, TcpMessage::ActorStateDelta(delta.clone()));
            for viewer in self.observers_of(UnitRef::Player(id)) {
                self.queue_tcp(viewer, TcpMessage::ActorStateDelta(delta.clone()));
            }
        }
        let Some(spot) = spot else {
            tracing::warn!(
                character_id = character.0,
                "no town point of the player's side: revived where it lies"
            );
            return;
        };
        let unit = UnitRef::Player(id);
        for effect in teleport_within_zone(unit, spot, TeleportKind::Town, at) {
            self.apply_effect(effect);
        }
    }

    /// Queues `call` on player `id`'s UDP connection (apply phase); nothing without a session.
    pub(super) fn queue_death_call(&mut self, id: PlayerId, call: DeathCall) {
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_death_call(call);
        }
    }
}

/// The nation whose town points a town revive of `player` uses: its team's side in a room with two teams
/// ([`crate::world::RoomSeat::side`]), else its own nation (P9-482).
pub(crate) fn revive_side(player: &Player) -> Nation {
    player
        .room
        .as_ref()
        .and_then(crate::world::RoomSeat::side)
        .unwrap_or(player.nation)
}
