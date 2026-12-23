//! The serials of a trade's Exchange (Phase 4 Task 10, Task 9's registry): the new items of both sides
//! draw their serials, again when a drawn serial is held by a player of the instance (as
//! `Instance::assign_serials` does for every other transaction); an item that changes hands keeps its serial
//! and is refused, reported, when anybody but the partner who gives it away holds it.

use crate::instance::Instance;
use crate::item::registry::HeldElsewhere;
use crate::item::{ItemOp, ItemTxn, ItemTxnFailure};
use crate::unit::PlayerId;
use ro_util::CharacterId;

/// How often a new serial a player holds is drawn again before the trade is refused.
const REDRAWS: usize = 2;

impl Instance {
    /// Draws the new serials of both sides (module documentation).
    pub(super) fn draw_trade_serials(
        &mut self,
        sides: [PlayerId; 2],
        txns: &mut [ItemTxn; 2],
    ) -> Result<(), ItemTxnFailure> {
        for _ in 0..=REDRAWS {
            for txn in txns.iter_mut() {
                if txn.creates() {
                    let source = self.item_deps.serials.as_deref_mut();
                    txn.redraw_serials(source.ok_or(ItemTxnFailure::Unavailable)?);
                }
            }
            let held = [0, 1]
                .into_iter()
                .find_map(|own| self.trade_holder(sides, txns, own).map(|held| (own, held)));
            let Some((own, held)) = held else {
                return Ok(());
            };
            if txns[own].reinserts(held.serial) {
                return Err(self.trade_second_holder(sides[own], held));
            }
        }
        tracing::error!("the serial source draws serials that are held; the trade is refused");
        Err(ItemTxnFailure::Unavailable)
    }

    /// The first item side `own` receives that a player holds, the partner who gives it away in the same
    /// trade aside.
    fn trade_holder(
        &self,
        sides: [PlayerId; 2],
        txns: &[ItemTxn; 2],
        own: usize,
    ) -> Option<HeldElsewhere> {
        let (player, partner) = (sides[own], sides[own ^ 1]);
        let given_by_partner = |serial| {
            txns[own ^ 1]
                .ops()
                .iter()
                .any(|op| matches!(op, ItemOp::Delete { serial: s, .. } if *s == serial))
        };
        txns[own]
            .ops()
            .iter()
            .filter_map(|op| match op {
                ItemOp::Create { instance, .. } | ItemOp::Reinsert { instance, .. } => {
                    Some(instance.serial)
                }
                _ => None,
            })
            .find_map(|serial| {
                let holder = self.serials.holder(serial)?;
                let elsewhere =
                    holder != player && !(holder == partner && given_by_partner(serial));
                elsewhere.then_some(HeldElsewhere { serial, holder })
            })
    }

    fn trade_second_holder(&mut self, player: PlayerId, held: HeldElsewhere) -> ItemTxnFailure {
        let character = self
            .players
            .get(player)
            .map_or(CharacterId(0), |p| p.player.character);
        self.report_second_holder(character, held);
        ItemTxnFailure::SerialTaken(held.serial)
    }
}
