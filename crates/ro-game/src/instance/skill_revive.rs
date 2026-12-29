//! The apply side of the skill revive (plan Phase 3 Task 31 fix round 2, [`crate::death::skill_revive`]):
//! the offer of a landed kind-3 skill, the dead player's answer, and the revive in place. Apply phase
//! only (R-ARCH-2).

use jiff::Timestamp;
use ro_content::MagicId;
use ro_protocol::TcpMessage;
use ro_protocol::enums::PlayerResHpType;
use ro_util::{Exp, ItemId};

use super::Instance;
use crate::combat::records::{self, HpSubject};
use crate::death::DeathCall;
use crate::death::skill_revive::{ReviveOffer, recovered};
use crate::effect::Effect;
use crate::item::{TxnNotice, cast_item};
use crate::magic::type5;
use crate::unit::{Life, PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

impl Instance {
    /// Apply of [`Effect::OfferRevive`]: the dead player `id` holds the offer of the caster `by`
    /// (replacing a pending one) and its client gets `ClinetRegenePlayerWait`. A player that lives by
    /// now, or a caster that is no player here, offers nothing; neither does a level whose `IsAlwaysSpawnTown` is
    /// true, where the dead revive in town only (K404 (3), guessed).
    pub(super) fn offer_revive(
        &mut self,
        by: UnitRef,
        id: PlayerId,
        magic: MagicId,
        recovery_percent: i32,
        stones: Option<(ItemId, u32)>,
    ) {
        let UnitRef::Player(caster) = by else {
            return;
        };
        let Some(call) = self
            .players
            .get(caster)
            .map(|p| p.player.revive_offer_call(magic))
        else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if !placed.player.is_dead() {
            tracing::debug!(
                character_id = placed.player.character.0,
                magic_id = magic.0,
                "revive offer to a living player: nothing"
            );
            return;
        }
        let character = placed.player.character;
        if self
            .player_level()
            .is_some_and(|level| self.session.content.level_rules.revives_in_town_only(level))
        {
            tracing::debug!(
                character_id = character.0,
                magic_id = magic.0,
                "revive offer in a level of town revives only: nothing"
            );
            return;
        }
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let replaced = placed.revive_offer.replace(ReviveOffer {
            caster,
            magic,
            recovery_percent,
            stones,
        });
        tracing::info!(
            character_id = placed.player.character.0,
            magic_id = magic.0,
            replaced = replaced.is_some(),
            "revive offered"
        );
        self.queue_death_call(id, DeathCall::ReviveOffer(call));
    }

    /// The dead player's answer `accept` (`ServerRegeneSkillIsOkey`) to its pending offer
    /// ([`crate::death::skill_revive`]): an accept whose stones the player holds revives it in place,
    /// also long after the offer (no timeout, K164) and after its caster left; a decline drops the
    /// offer.
    pub(super) fn answer_revive(&mut self, id: PlayerId, accept: bool) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if !placed.player.is_dead() {
            self.revive_violation(id, "skill revive answer of a living player");
            return;
        }
        let Some(offer) = placed.revive_offer else {
            self.revive_violation(id, "skill revive answer without an offer");
            return;
        };
        if !accept {
            self.clear_revive_offer(id);
            tracing::debug!(character_id = character.0, "revive offer declined");
            return;
        }
        // The stones from the dead player's bag (RE follow-up 1), consumed with the revive.
        let started = match offer.stones {
            Some((item, count)) => {
                let Some(txn) = self.plan_stones(id, item, count) else {
                    tracing::debug!(
                        character_id = character.0,
                        item_id = item.0,
                        count,
                        "revive accept without its stones: refused, the offer stays"
                    );
                    return;
                };
                match self.begin_noticed_txn(id, txn, TxnNotice::Rob) {
                    Some(started) => Some(started),
                    None => return,
                }
            }
            None => None,
        };
        if let Some(started) = started {
            self.finish_noticed_txn(started);
        }
        self.revive_in_place(
            UnitRef::Player(offer.caster),
            id,
            offer.magic,
            offer.recovery_percent,
        );
    }

    /// The Consume of `count` pieces of `item` from player `id`'s bag, planned now.
    fn plan_stones(&self, id: PlayerId, item: ItemId, count: u32) -> Option<crate::item::ItemTxn> {
        let placed = self.players.get(id)?;
        let now = Timestamp::from_millisecond(self.clock.unix_millis()).ok()?;
        cast_item(
            &placed.player,
            item,
            count,
            None,
            &self.session.content.items,
            now,
        )
        .ok()
    }

    /// Drops the pending offer of player `id`.
    pub(super) fn clear_revive_offer(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get_mut(id) {
            placed.revive_offer = None;
        }
    }

    /// A Low `UnexpectedMessage` of player `id`'s revive answer.
    fn revive_violation(&mut self, id: PlayerId, detail: &'static str) {
        let character = self.players.get(id).map(|p| p.player.character);
        tracing::debug!(
            character_id = character.map(|c| c.0),
            detail,
            "revive answer refused"
        );
        self.record_client_violation(id, ViolationKind::UnexpectedMessage, Severity::Low, detail);
    }

    /// The revive in place of the dead player `id` by `by` with skill `magic` and `percent`
    /// (Task 26's in-place path; [`crate::death::skill_revive`]): `RespawnClient`, HP and MP at the
    /// percent, posture standing, the death record and the offer cleared, the own HP and MP records,
    /// the HP record to every observer, and the refund of a monster's kill. A living player is
    /// skipped (a second accept of one tick).
    pub(super) fn revive_in_place(
        &mut self,
        by: UnitRef,
        id: PlayerId,
        magic: MagicId,
        percent: i32,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if !placed.player.is_dead() {
            tracing::debug!(
                character_id = placed.player.character.0,
                magic_id = magic.0,
                "skill revive of a living player: nothing"
            );
            return;
        }
        let refund = placed
            .death
            .map_or(Exp(0), |d| type5::refund(d.lost_exp, percent, d.killer));
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.unit.life = Life::Alive;
        player.unit.health = recovered(player.unit.max_health, percent, true);
        player.unit.mana = recovered(player.unit.max_mana, percent, false);
        crate::posture::write(player, PlayerResHpType::PlayerUserStanding);
        placed.death = None;
        placed.revive_offer = None;
        let character = player.character;
        let health = player.unit.health;
        let hp = player.health_update();
        tracing::info!(
            character_id = character.0,
            ?by,
            magic_id = magic.0,
            refund = refund.0,
            "player revived in place by a skill"
        );
        self.queue_death_call(id, DeathCall::Respawn);
        match hp {
            Ok(update) => self.queue_tcp(id, TcpMessage::PartyMemberHpUpdate(update)),
            Err(error) => tracing::error!(%error, "own hp record could not be written"),
        }
        self.apply_effect(Effect::SendOwnMana { player: id });
        let unit = UnitRef::Player(id);
        if let Some((actor, _)) = self.actor_of(unit) {
            let name = self.name_of(unit).unwrap_or_default();
            let msg = records::hp_record(HpSubject::Player(actor), &name, health, health);
            for viewer in self.observers_of(unit) {
                if viewer != id {
                    self.queue_tcp(viewer, msg.clone());
                }
            }
        }
        if refund.0 > 0 {
            self.refund_exp(id, refund);
        }
    }
}
