//! The instance side of the rare-drop announcement ([`crate::loot::announce`], K308 (5), K309 (5)):
//! after the commit of a pick-up, a unique item (or one of a higher quality) it put into the inventory
//! goes to every clan socket as the top banner, through the GM notices' queue to the side services
//! ([`Instance::set_gm_notices`]), without waiting (R-ARCH-1). The upgrade's announcement is in
//! `instance/upgrade.rs`.

use super::super::Instance;
use crate::item::{Container, SlotChange};
use crate::unit::PlayerId;

impl Instance {
    /// Whether the pick-up of a unique item (or one of a higher quality) and an upgrade to +9 or
    /// higher are announced to everybody (`[items] announce_rare_drops`, K308 (5), K309 (5);
    /// [`crate::upgrade::announce`]). The banner needs the GM notices' queue as well
    /// ([`Self::set_gm_notices`]). Before the instance runs.
    pub fn set_rare_drop_announcements(&mut self, on: bool) {
        self.announce_rare_drops = on;
    }

    /// Apply phase: the pick-up of `player` was committed as `changes`. The first item it put into
    /// the inventory whose drop is announced ([`crate::loot::announce::drop_notice`]) is handed to
    /// the side services for every clan socket; nothing while the switch is off. A pick-up takes one
    /// entry, so it is one banner at most.
    pub(in crate::instance) fn announce_pick_up(&self, player: PlayerId, changes: &[SlotChange]) {
        if !self.announce_rare_drops {
            return;
        }
        let Some(placed) = self.players.get(player) else {
            return;
        };
        let items = &self.session.content.items;
        let found = changes
            .iter()
            .filter(|change| change.at.container() == Container::Inventory)
            .filter_map(|change| change.item.as_ref())
            .find_map(|held| {
                let def = items.get(held.item)?;
                crate::loot::announce::drop_notice(&placed.player.name, def)
                    .map(|notice| (held.item, notice))
            });
        if let Some((item, notice)) = found {
            tracing::info!(
                character_id = placed.player.character.0,
                item_id = item.0,
                "rare drop announced"
            );
            self.gm_notice_out(notice);
        }
    }
}
