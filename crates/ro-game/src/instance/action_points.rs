//! Action points in the world (Phase 6 Task 18): what a kill gives, and the first moment of a new month.
//!
//! | What | Points | Who | Source |
//! |---|---|---|---|
//! | a player killed where the zone rewards kills, unless the same-victim limit refuses it | [`PLAYER_KILL`] | the killer's party, evenly | PN 11.0.3, PN 12.0.0 |
//! | an ordinary monster | none, whatever its `npc_stat.action_point` says | - | K324: the official list names no ordinary monster (F 31048) |
//! | a listed boss | [`crate::progression::action_points::award`] | the party of the one its box belongs to, evenly; Thalgor's every living player within 50 m, whole | F 31048, PN 14.0.0, K324 |
//!
//! Who shares is who shares gold: alive and within 50 m of the victim (`guessed` for these points; PN 12.0.0
//! says "within close range" without a number). The division is rounded down and what it leaves is dropped.
//!
//! A month ends once ([`crate::player::points`]): the players online are looked at once a second, the others
//! when they enter.

use glam::Vec3;
use ro_protocol::enums::EPointResetType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::NpcId;

use super::Instance;
use crate::combat::validate::distance_m;
use crate::item::wire::ItemCall;
use crate::loot::gold::PARTY_RANGE_M;
use crate::npc::NpcKey;
use crate::progression::action_points::{Award, ListedBoss, Sharing, award};
use crate::unit::PlayerId;

/// The action points of a killed player (PN 11.0.3).
const PLAYER_KILL: i32 = 8;

/// The part of each of `sharers` in `points`.
fn part(points: i32, sharers: usize) -> i32 {
    i32::try_from(sharers)
        .ok()
        .and_then(|sharers| points.checked_div(sharers))
        .unwrap_or(0)
}

impl Instance {
    /// The kill of a player at `at` by `killer`, whose reward was not refused.
    pub(super) fn action_points_of_player(&mut self, killer: PlayerId, at: Vec3) {
        self.share_action_points(killer, at, PLAYER_KILL);
    }

    /// The kill of the monster `key` of `template`, whose box belongs to `owner`: the points of a listed boss
    /// (K324), nothing for an ordinary monster.
    pub(super) fn action_points_of_monster(
        &mut self,
        key: NpcKey,
        template: NpcId,
        owner: Option<PlayerId>,
    ) {
        let Some(npc) = self.npcs.get(key) else {
            return;
        };
        let at = npc.unit.position;
        let Some(Award { points, sharing }) = award(ListedBoss::of(template, npc.listed_boss))
        else {
            return;
        };
        match (sharing, owner) {
            (Sharing::Party, Some(owner)) => self.share_action_points(owner, at, points),
            (Sharing::Party, None) => {}
            (Sharing::EachInRange, _) => self.give_action_points_in_range(at, points),
        }
    }

    /// Gives `points` whole to every living player within [`PARTY_RANGE_M`] of `at` (PN 14.0.0, Thalgor).
    fn give_action_points_in_range(&mut self, at: Vec3, points: i32) {
        if points <= 0 {
            return;
        }
        let takers: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|(_, placed)| {
                let player = &placed.player;
                !player.is_dead() && distance_m(player.unit.position, at) <= PARTY_RANGE_M
            })
            .map(|(id, _)| id)
            .collect();
        for id in takers {
            if let Some(placed) = self.players.get_mut(id) {
                placed.player.earn_action_points(points);
                self.show_points(id, false, true);
            }
        }
    }

    /// Gives `points` for a death at `at` to `earner`, or to its party.
    pub(super) fn share_action_points(&mut self, earner: PlayerId, at: Vec3, points: i32) {
        let Some(character) = self.players.get(earner).map(|p| p.player.character) else {
            return;
        };
        if points <= 0 {
            return;
        }
        let mut sharers = self.party_members_here(character);
        sharers.retain(|id| {
            self.players.get(*id).is_some_and(|mate| {
                let player = &mate.player;
                !player.is_dead() && distance_m(player.unit.position, at) <= PARTY_RANGE_M
            })
        });
        // Whoever earned it has its part from wherever it shot.
        if !sharers.contains(&earner) {
            sharers.push(earner);
        }
        let part = part(points, sharers.len());
        if part == 0 {
            return;
        }
        for id in sharers {
            if let Some(placed) = self.players.get_mut(id) {
                placed.player.earn_action_points(part);
                self.show_points(id, false, true);
            }
        }
    }

    /// Lets the action points of player `id` end with their month, and tells its client.
    pub(super) fn action_point_month(&mut self, id: PlayerId) {
        let Some(period) = self.point_period() else {
            return;
        };
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id).filter(|p| !p.is_leaving()) else {
            return;
        };
        if !placed.player.enter_point_month(period) {
            return;
        }
        // The database follows with the next save, which is due at once.
        if let Some(conn) = placed.conn.as_mut() {
            conn.next_save_at = now;
        }
        let params = pawn::ClientResetPointCallbackParams {
            e_point_type: Some(EPointResetType::ActionPoint),
        };
        self.queue_item_call(id, ItemCall::PointReset(params));
        self.show_points(id, false, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_party_divides_the_points() {
        let parts = [1, 2, 3, 8, 9, 0].map(|sharers| part(PLAYER_KILL, sharers));
        assert_eq!(parts, [8, 4, 2, 1, 0, 0]);
    }
}
