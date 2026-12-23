//! Equipment in the instance (plan Phase 3 Task 22): the stat recalc after every change of the worn
//! items, and the answer of an equip or unequip in the official order.
//!
//! **The recalc** runs in the apply pass that carries a transaction out, before its records are
//! written ([`Instance::refresh_stats_after`]), after every transaction that touches the
//! equipment: an equip, an unequip, every wear and a repair, and when a worn item or rune expires
//! ([`Instance::gear_expired`], Phase 4 Task 12). A lowered maximum clamps the current
//! HP or MP first (Review Focus 5); 0x08/0x00, 0x08/0x01, 0x13/0x02 and 0x12 follow in the same
//! tick (K99), but only when a derived value moved (a wear above 0 moves none).
//!
//! **The answer order** (official session 2026-12-12, frames 16035, 16722, 16887, 17028; D4-D
//! frames 5107, 5399, 5609, 5776):
//!
//! | Request | Records, in order |
//! |---|---|
//! | equip | 0x12, 0x29/0x02 (owner and observers), 0x29/0x01, 0x08/0x00 if the maximum HP moved, 0x08/0x01 if the maximum MP moved, 0x13/0x02 |
//! | equip that takes the other hand's item off (E2E-A, `guessed` order) | 0x12, then per item taken off 0x29/0x01 (its bag slot and the freed hand, E2E-A m-1) and the visual of its emptied slot, then as an equip from the visual on |
//! | unequip | 0x12, 0x29/0x03, 0x29/0x02, 0x08/0x00, 0x08/0x01, 0x13/0x02 (the same conditions) |
//!
//! **The 0x12 of an equip or unequip** is the official one (K33,
//! [`crate::player::Player::equipment_weight_update`]): an equip counts the equipped item twice
//! (frames 16722, 17028, 17452, 17660: the carried 3160 plus the item's 39, 113, 20, 18; D4-D
//! frame 5601: 1778 plus 113), an unequip once (16035, 16887, 17375, 17535: 3160), and both carry
//! the maximum weight before the recalc (17375 and 17535: 19350 while the 0x13/0x02 of the frame
//! has 18900; 17452 and 17660 the reverse). Official behaviour copied, possibly an official double
//! count (register row).

use super::Instance;
use crate::effect::Effect;
use crate::equipment::equipment_slot;
use crate::item::weight::weight_of;
use crate::item::{Container, Outgoing, SlotChange, TxnNotice};
use crate::player::StatsChange;
use crate::unit::PlayerId;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EquipmentType;

impl Instance {
    /// Apply phase: refreshes the stats of `player` when `changes` touch its equipment; `None`
    /// when they do not, or the player is gone. A recalc that fails is a server fault: logged, the
    /// old values stay.
    pub(super) fn refresh_stats_after(
        &mut self,
        player: PlayerId,
        changes: &[SlotChange],
    ) -> Option<StatsChange> {
        if !changes
            .iter()
            .any(|change| change.at.container() == Container::Equipment)
        {
            return None;
        }
        let content = std::sync::Arc::clone(&self.session.content);
        let now_unix_s = self.unix_s();
        let placed = self.players.get_mut(player)?;
        match placed.player.refresh_stats(&content, now_unix_s) {
            Ok(change) => Some(change),
            Err(error) => {
                tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "stat recalc failed; the old values stay"
                );
                None
            }
        }
    }

    /// Apply of [`Effect::GearExpired`]: the recalc without the expired gear, then 0x12 and the stat
    /// pushes when a value moved. Judged again: a recalc of the same tick may have dropped it already.
    pub(super) fn gear_expired(&mut self, player: PlayerId) {
        let now_unix_s = self.unix_s();
        if !self
            .players
            .get(player)
            .is_some_and(|placed| placed.player.gear_expired(now_unix_s))
        {
            return;
        }
        if let Some(change) = self.refresh_player_stats(player)
            && change.any
        {
            self.push_weight(player);
            self.push_stats(player, change);
        }
    }

    /// Queues the s2c 0x12 of `player`.
    pub(super) fn push_weight(&mut self, player: PlayerId) {
        let Some(placed) = self.players.get(player) else {
            return;
        };
        match placed.player.weight_update() {
            Ok(update) => self.queue_tcp(player, TcpMessage::ItemWeightUpdate(update)),
            Err(error) => tracing::error!(
                character_id = placed.player.character.0,
                %error,
                "weight push not written"
            ),
        }
    }

    /// Queues the official s2c 0x12 of an equip (`equipped`: the slot the item went to, whose
    /// weight counts again) or an unequip (`None`), with the maximum weight before the recalc
    /// (module documentation).
    fn push_equipment_weight(
        &mut self,
        player: PlayerId,
        equipped: Option<EquipmentType>,
        stats: Option<StatsChange>,
    ) {
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let p = &placed.player;
        let counted_again = equipped
            .and_then(equipment_slot)
            .and_then(|at| p.inventory.get(at))
            .and_then(|item| {
                let def = self.session.content.items.get(item.item)?;
                weight_of(def, item.amount)
            })
            .unwrap_or(0);
        let maximum_before = stats.map_or(p.weight.maximum, |s| s.previous_max_weight);
        match p.equipment_weight_update(counted_again, maximum_before) {
            Ok(update) => self.queue_tcp(player, TcpMessage::ItemWeightUpdate(update)),
            Err(error) => tracing::error!(
                character_id = p.character.0,
                %error,
                "weight push not written"
            ),
        }
    }

    /// Queues the pushes of a stat refresh: 0x08/0x00 when the maximum HP moved, 0x08/0x01 when the
    /// maximum MP moved, then 0x13/0x02.
    pub(super) fn push_stats(&mut self, player: PlayerId, change: StatsChange) {
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let p = &placed.player;
        let mut out = Vec::new();
        if change.max_health {
            out.push(p.health_update().map(TcpMessage::PartyMemberHpUpdate));
        }
        if change.max_mana {
            out.push(p.mana_update().map(TcpMessage::PartyMemberMpUpdate));
        }
        out.push(p.ability_values().map(TcpMessage::CharStateAttrDelta));
        let character = p.character;
        for msg in out {
            match msg {
                Ok(msg) => self.queue_tcp(player, msg),
                Err(error) => tracing::error!(
                    character_id = character.0,
                    %error,
                    "stat push not written"
                ),
            }
        }
    }

    /// Apply phase: delivers the records of a carried-out transaction with the stat refresh `stats`
    /// (module documentation): an equip or unequip in the official order; any other notice first,
    /// then 0x12 and the stat pushes when a derived value moved. An operation that always tells the
    /// weight ([`TxnNotice::always_tells_weight`]) gets its 0x12 here when nothing else sent one
    /// (`weight_told`: the change of the items did). Returns the records that are not zone TCP (the
    /// caller delivers them).
    pub(super) fn deliver_with_stats(
        &mut self,
        player: PlayerId,
        notice: &TxnNotice,
        out: Outgoing,
        stats: Option<StatsChange>,
        weight_told: bool,
    ) -> Outgoing {
        let Outgoing { tcp, calls } = out;
        let rest = Outgoing {
            tcp: Vec::new(),
            calls,
        };
        match notice {
            TxnNotice::Equip {
                slot, taken_off, ..
            } => {
                self.push_equipment_weight(player, Some(*slot), stats);
                // The notice writes one 0x29/0x01 per taken-off item first (the bag slot and the
                // freed hand), then the equip's own 0x29/0x01.
                let mut tcp = tcp.into_iter();
                for (emptied, _) in taken_off {
                    if let Some(msg) = tcp.next() {
                        self.queue_tcp(player, msg);
                    }
                    self.apply_effect(Effect::EquipmentChanged {
                        player,
                        slot: *emptied,
                    });
                }
                self.apply_effect(Effect::EquipmentChanged {
                    player,
                    slot: *slot,
                });
                for msg in tcp {
                    self.queue_tcp(player, msg);
                }
                self.push_stats(player, stats.unwrap_or_default());
            }
            TxnNotice::Unequip { slot, .. } => {
                self.push_equipment_weight(player, None, stats);
                for msg in tcp {
                    self.queue_tcp(player, msg);
                }
                self.apply_effect(Effect::EquipmentChanged {
                    player,
                    slot: *slot,
                });
                self.push_stats(player, stats.unwrap_or_default());
            }
            _ => {
                for msg in tcp {
                    self.queue_tcp(player, msg);
                }
                // K191: the slots expired items left look empty to the owner and the observers.
                if let TxnNotice::Expired { worn } = notice {
                    for slot in worn {
                        self.apply_effect(Effect::EquipmentChanged {
                            player,
                            slot: *slot,
                        });
                    }
                }
                if let Some(change) = stats.filter(|change| change.any) {
                    self.push_weight(player);
                    self.push_stats(player, change);
                } else if notice.always_tells_weight() && !weight_told {
                    self.push_weight(player);
                }
            }
        }
        rest
    }
}
