//! The sweep of the items whose time has passed (K191, [`crate::item::expiry`]) and of the runes that
//! ended (Phase 4 Task 27, [`crate::item::rune_expiry`]); the bindings that ended (K249,
//! [`crate::item::bound`]).

use std::time::{Duration, Instant};

use jiff::Timestamp;

use ro_util::ItemSerial;

use super::{Instance, InstancePlayer};
use crate::effect::Effect;
use crate::item::expiry::expired_items;
use crate::item::{ItemOp, ItemTxn, ItemTxnFailure, TxnNotice};

/// The sweep runs at most this often: an expiry is a whole second on the wire (Unix seconds), and a
/// removal the database refused is not asked for again every tick.
const SWEEP_INTERVAL: Duration = Duration::from_secs(1);

/// Whether a removal could be told to the player now: not while it leaves, and for a connected player
/// not before its UDP join is written. Until then its pawn does not exist on the client and every
/// record of a removal would be lost, while the client keeps the items of its login records.
pub(super) fn can_be_told(placed: &InstancePlayer) -> bool {
    !placed.is_leaving()
        && placed
            .conn
            .as_ref()
            .is_none_or(|conn| conn.udp.as_ref().is_some_and(|udp| udp.is_joined()))
}

impl Instance {
    fn expiry_sweep_is_due(&self, now: Instant) -> bool {
        self.expiry_sweep_at
            .is_none_or(|last| now.saturating_duration_since(last) >= SWEEP_INTERVAL)
    }

    /// Compute: the removals of the items whose time has passed, one transaction per player, or one per
    /// item once a removal of the player was refused ([`InstancePlayer::expire_apart`]). It reads
    /// memory only (K171). Nothing starts while the database is unreachable (an Exchange would be
    /// refused): the items are found again later, at the latest after the next entry. Meanwhile an
    /// expired worn item gives nothing ([`crate::player::Player::gear_expired`]).
    pub(super) fn compute_item_expiry(&self, now: Instant, out: &mut Vec<Effect>) {
        if !self.expiry_sweep_is_due(now) {
            return;
        }
        // The runes that ended change memory only (Phase 4 Task 27), so they do not wait for the
        // database.
        let now_unix_s = self.unix_s();
        for (id, placed) in &self.players {
            if placed.player.runes_ended(now_unix_s) {
                out.push(Effect::RunesEnded { player: id });
            }
            if placed.player.inventory.binding_ended(now_unix_s) {
                out.push(Effect::BindingEnded { player: id });
            }
        }
        // The registered mounts and pets end in memory (Phase 4 Task 13, `crate::animal`).
        self.compute_animal_expiry(out);
        if self.persist.is_degraded() {
            return;
        }
        let Ok(at) = Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        for (id, placed) in &self.players {
            if !can_be_told(placed) {
                continue;
            }
            if let Some(limits) = self.txn_limits(id) {
                let items = &self.session.content.items;
                let (apart, refused) = (placed.expire_apart, &placed.expire_refused);
                out.extend(expired_items(
                    &placed.player,
                    id,
                    items,
                    &limits,
                    at,
                    apart,
                    refused,
                ));
            }
        }
    }

    /// After the apply phase: the sweep of this tick is done (a deadline, as the saves keep theirs).
    pub(super) fn finish_expiry_sweep(&mut self, now: Instant) {
        if self.expiry_sweep_is_due(now) {
            self.expiry_sweep_at = Some(now);
        }
    }
}

impl Instance {
    /// Apply phase: the database refused the removal `txn` of expired items (`notice`) with `failure`. A
    /// conflict over a removal of one item names the item the database holds otherwise than memory: it is
    /// not asked for again until the next entry (P9-325; K171: no write a second for the whole session).
    /// A removal of several items names none, and another failure may pass: those are asked for again,
    /// one by one ([`InstancePlayer::expire_apart`]).
    pub(super) fn note_refused_expiry(
        &mut self,
        player: crate::unit::PlayerId,
        txn: &ItemTxn,
        notice: &TxnNotice,
        failure: ItemTxnFailure,
    ) {
        if !matches!(notice, TxnNotice::Expired { .. }) || failure != ItemTxnFailure::Conflict {
            return;
        }
        let removed: Vec<ItemSerial> = txn
            .ops()
            .iter()
            .filter_map(|op| match op {
                ItemOp::Delete { serial, .. } => Some(*serial),
                _ => None,
            })
            .collect();
        let ([serial], Some(placed)) = (removed.as_slice(), self.players.get_mut(player)) else {
            return;
        };
        tracing::warn!(
            character_id = placed.player.character.0,
            item_serial = serial.0,
            "the database refuses the removal of this expired item; it stays until the next entry"
        );
        placed.expire_refused.insert(*serial);
    }
}

impl Instance {
    /// Apply of [`Effect::BindingEnded`]: the pieces whose binding is over are free
    /// ([`crate::item::bound`]).
    pub(super) fn end_bindings(&mut self, player: crate::unit::PlayerId) {
        let now_unix_s = self.unix_s();
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        let freed = placed.player.inventory.free_ended_bindings(now_unix_s);
        if freed > 0 {
            tracing::debug!(
                character_id = placed.player.character.0,
                items = freed,
                "bindings of web shop pieces ended"
            );
        }
    }

    /// Apply of [`Effect::RunesEnded`]: the timed runes of the player that ended are refreshed to the
    /// record of their item's place (judged again at the apply's second); the next save writes them.
    /// Nothing is sent (module documentation of [`crate::item::rune_expiry`]); the recalc left them out
    /// already.
    pub(super) fn end_runes(&mut self, player: crate::unit::PlayerId) {
        let now_unix_s = self.unix_s();
        let content = &self.session.content;
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        let changed = placed.player.end_runes(now_unix_s, content);
        if changed > 0 {
            tracing::debug!(
                character_id = placed.player.character.0,
                items = changed,
                "timed runes ended"
            );
        }
    }
}
